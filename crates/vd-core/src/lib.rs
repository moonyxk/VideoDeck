//! Hardware-independent mixer state, transition control and macros.

use serde::{Deserialize, Serialize};
use std::time::Duration;
use thiserror::Error;

mod frame;
pub use frame::{Frame, FrameError, PixelFormat, VideoFormat};

pub type InputId = u8;

#[derive(Debug, Error, PartialEq)]
pub enum MixerError {
    #[error("the mixer needs at least one input")]
    NoInputs,
    #[error("input {0} does not exist")]
    UnknownInput(InputId),
    #[error("transition duration must be greater than zero")]
    InvalidDuration,
    #[error("transition position must be a finite value between 0 and 1")]
    InvalidTransitionPosition,
    #[error("cannot change preview while a transition is running")]
    TransitionInProgress,
    #[error("macro step {step} is after macro step {previous}")]
    NonMonotonicMacro { step: u64, previous: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TransitionKind {
    #[default]
    Mix,
    Dip,
    Wipe(WipeDirection),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WipeDirection {
    #[default]
    LeftToRight,
    RightToLeft,
    TopToBottom,
    BottomToTop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionControl {
    Automatic,
    TBar,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Composition {
    pub source: InputId,
    pub target: InputId,
    pub progress: f32,
    pub kind: TransitionKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionEvent {
    Completed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct TransitionState {
    source: InputId,
    target: InputId,
    progress: f32,
    control: TransitionControl,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mixer {
    inputs: u8,
    program: InputId,
    preview: InputId,
    transition_kind: TransitionKind,
    transition_duration_ms: u32,
    transition: Option<TransitionState>,
}

impl Mixer {
    pub fn new(inputs: u8) -> Result<Self, MixerError> {
        if inputs == 0 {
            return Err(MixerError::NoInputs);
        }
        Ok(Self {
            inputs,
            program: 1,
            preview: if inputs > 1 { 2 } else { 1 },
            transition_kind: TransitionKind::Mix,
            transition_duration_ms: 700,
            transition: None,
        })
    }

    pub const fn input_count(&self) -> u8 {
        self.inputs
    }

    pub const fn program(&self) -> InputId {
        self.program
    }

    pub const fn preview(&self) -> InputId {
        self.preview
    }

    pub const fn transition_kind(&self) -> TransitionKind {
        self.transition_kind
    }

    pub const fn transition_duration_ms(&self) -> u32 {
        self.transition_duration_ms
    }

    pub const fn transition_progress(&self) -> Option<f32> {
        match self.transition {
            Some(state) => Some(state.progress),
            None => None,
        }
    }

    pub fn transition_is_running(&self) -> bool {
        self.transition.is_some()
    }

    pub fn set_preview(&mut self, input: InputId) -> Result<(), MixerError> {
        self.validate_input(input)?;
        if self.transition.is_some() {
            return Err(MixerError::TransitionInProgress);
        }
        self.preview = input;
        Ok(())
    }

    pub fn set_transition_kind(&mut self, kind: TransitionKind) -> Result<(), MixerError> {
        if self.transition.is_some() {
            return Err(MixerError::TransitionInProgress);
        }
        self.transition_kind = kind;
        Ok(())
    }

    pub fn set_transition_duration_ms(&mut self, duration_ms: u32) -> Result<(), MixerError> {
        if duration_ms == 0 {
            return Err(MixerError::InvalidDuration);
        }
        if self.transition.is_some() {
            return Err(MixerError::TransitionInProgress);
        }
        self.transition_duration_ms = duration_ms;
        Ok(())
    }

    /// Hard cut. Any in-flight transition is discarded.
    pub fn cut(&mut self) -> Option<TransitionEvent> {
        let event = self.transition.take().map(|_| TransitionEvent::Cancelled);
        std::mem::swap(&mut self.program, &mut self.preview);
        event
    }

    /// Starts an automatic transition at the currently configured duration.
    pub fn auto(&mut self) -> Result<(), MixerError> {
        self.begin_transition(TransitionControl::Automatic);
        Ok(())
    }

    /// Sets the physical/software T-bar position. A position of zero cancels.
    pub fn set_t_bar(&mut self, progress: f32) -> Result<Option<TransitionEvent>, MixerError> {
        if !progress.is_finite() || !(0.0..=1.0).contains(&progress) {
            return Err(MixerError::InvalidTransitionPosition);
        }

        if progress == 0.0 {
            return Ok(self.transition.take().map(|_| TransitionEvent::Cancelled));
        }

        if self.transition.is_none() {
            self.begin_transition(TransitionControl::TBar);
        }
        let state = self
            .transition
            .as_mut()
            .expect("begin_transition installs transition state");
        state.control = TransitionControl::TBar;
        state.progress = progress;
        if state.progress >= 1.0 {
            return Ok(Some(self.complete_transition()));
        }
        Ok(None)
    }

    /// Advances an automatic transition. Manual T-bar transitions are unchanged.
    pub fn advance(&mut self, elapsed: Duration) -> Option<TransitionEvent> {
        let state = self.transition.as_mut()?;
        if state.control != TransitionControl::Automatic {
            return None;
        }
        state.progress += elapsed.as_secs_f32() / (self.transition_duration_ms as f32 / 1000.0);
        if state.progress >= 1.0 {
            return Some(self.complete_transition());
        }
        None
    }

    pub fn cancel_transition(&mut self) -> Option<TransitionEvent> {
        self.transition.take().map(|_| TransitionEvent::Cancelled)
    }

    pub fn composition(&self) -> Composition {
        match self.transition {
            Some(state) => Composition {
                source: state.source,
                target: state.target,
                progress: state.progress,
                kind: self.transition_kind,
            },
            None => Composition {
                source: self.program,
                target: self.preview,
                progress: 0.0,
                kind: self.transition_kind,
            },
        }
    }

    pub fn apply(&mut self, command: &MixerCommand) -> Result<Option<TransitionEvent>, MixerError> {
        match *command {
            MixerCommand::SelectPreview(input) => {
                self.set_preview(input)?;
                Ok(None)
            }
            MixerCommand::SetTransitionKind(kind) => {
                self.set_transition_kind(kind)?;
                Ok(None)
            }
            MixerCommand::SetTransitionDurationMs(duration) => {
                self.set_transition_duration_ms(duration)?;
                Ok(None)
            }
            MixerCommand::Cut => Ok(self.cut()),
            MixerCommand::Auto => {
                self.auto()?;
                Ok(None)
            }
            MixerCommand::SetTBar(progress) => self.set_t_bar(progress),
            MixerCommand::CancelTransition => Ok(self.cancel_transition()),
        }
    }

    fn validate_input(&self, input: InputId) -> Result<(), MixerError> {
        if input == 0 || input > self.inputs {
            return Err(MixerError::UnknownInput(input));
        }
        Ok(())
    }

    fn begin_transition(&mut self, control: TransitionControl) {
        self.transition.get_or_insert(TransitionState {
            source: self.program,
            target: self.preview,
            progress: 0.0,
            control,
        });
    }

    fn complete_transition(&mut self) -> TransitionEvent {
        let _ = self.transition.take();
        std::mem::swap(&mut self.program, &mut self.preview);
        TransitionEvent::Completed
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MixerCommand {
    SelectPreview(InputId),
    SetTransitionKind(TransitionKind),
    SetTransitionDurationMs(u32),
    Cut,
    Auto,
    SetTBar(f32),
    CancelTransition,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroStep {
    pub at_ms: u64,
    pub command: MixerCommand,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Macro {
    pub name: String,
    pub steps: Vec<MacroStep>,
}

impl Macro {
    pub fn validate(&self) -> Result<(), MixerError> {
        let mut previous = 0;
        for step in &self.steps {
            if step.at_ms < previous {
                return Err(MixerError::NonMonotonicMacro {
                    step: step.at_ms,
                    previous,
                });
            }
            previous = step.at_ms;
        }
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(json: &str) -> Result<Self, MacroLoadError> {
        let macro_definition: Self = serde_json::from_str(json)?;
        macro_definition.validate()?;
        Ok(macro_definition)
    }
}

#[derive(Debug, Error)]
pub enum MacroLoadError {
    #[error("invalid macro JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid macro: {0}")]
    Invalid(#[from] MixerError),
}

#[derive(Debug, Clone)]
pub struct MacroRecorder {
    name: String,
    steps: Vec<MacroStep>,
}

impl MacroRecorder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            steps: Vec::new(),
        }
    }

    pub fn record(&mut self, at: Duration, command: MixerCommand) -> Result<(), MixerError> {
        let at_ms = at.as_millis().try_into().unwrap_or(u64::MAX);
        let previous = self.steps.last().map_or(0, |step| step.at_ms);
        if at_ms < previous {
            return Err(MixerError::NonMonotonicMacro {
                step: at_ms,
                previous,
            });
        }
        self.steps.push(MacroStep { at_ms, command });
        Ok(())
    }

    pub fn finish(self) -> Macro {
        Macro {
            name: self.name,
            steps: self.steps,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MacroPlayer<'a> {
    macro_definition: &'a Macro,
    next_step: usize,
    elapsed_ms: u64,
}

impl<'a> MacroPlayer<'a> {
    pub fn new(macro_definition: &'a Macro) -> Result<Self, MixerError> {
        macro_definition.validate()?;
        Ok(Self {
            macro_definition,
            next_step: 0,
            elapsed_ms: 0,
        })
    }

    /// Advances playback and runs all steps due before the new point in time.
    pub fn advance(&mut self, elapsed: Duration, mixer: &mut Mixer) -> Result<usize, MixerError> {
        let elapsed_ms = elapsed.as_millis().try_into().unwrap_or(u64::MAX);
        self.elapsed_ms = self.elapsed_ms.saturating_add(elapsed_ms);
        let mut applied = 0;
        while let Some(step) = self.macro_definition.steps.get(self.next_step) {
            if step.at_ms > self.elapsed_ms {
                break;
            }
            mixer.apply(&step.command)?;
            self.next_step += 1;
            applied += 1;
        }
        Ok(applied)
    }

    pub fn is_finished(&self) -> bool {
        self.next_step == self.macro_definition.steps.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_swaps_program_and_preview() -> Result<(), MixerError> {
        let mut mixer = Mixer::new(4)?;
        mixer.set_preview(3)?;
        mixer.cut();
        assert_eq!((mixer.program(), mixer.preview()), (3, 1));
        Ok(())
    }

    #[test]
    fn rejects_invalid_configuration() {
        assert_eq!(Mixer::new(0), Err(MixerError::NoInputs));
        let mut mixer = Mixer::new(4).expect("valid mixer");
        assert_eq!(mixer.set_preview(0), Err(MixerError::UnknownInput(0)));
        assert_eq!(mixer.set_preview(5), Err(MixerError::UnknownInput(5)));
        assert_eq!(
            mixer.set_transition_duration_ms(0),
            Err(MixerError::InvalidDuration)
        );
        assert_eq!(
            mixer.set_t_bar(f32::NAN),
            Err(MixerError::InvalidTransitionPosition)
        );
        assert_eq!(mixer.preview(), 2);
    }

    #[test]
    fn automatic_mix_completes_and_swaps() -> Result<(), MixerError> {
        let mut mixer = Mixer::new(4)?;
        mixer.set_transition_duration_ms(1_000)?;
        mixer.set_preview(3)?;
        mixer.auto()?;
        assert_eq!(mixer.transition_progress(), Some(0.0));
        assert!(mixer.advance(Duration::from_millis(500)).is_none());
        assert_eq!(mixer.transition_progress(), Some(0.5));
        assert_eq!(
            mixer.advance(Duration::from_millis(500)),
            Some(TransitionEvent::Completed)
        );
        assert_eq!((mixer.program(), mixer.preview()), (3, 1));
        Ok(())
    }

    #[test]
    fn t_bar_commits_at_one_and_cancels_at_zero() -> Result<(), MixerError> {
        let mut mixer = Mixer::new(2)?;
        mixer.set_t_bar(0.75)?;
        assert_eq!(mixer.composition().progress, 0.75);
        assert_eq!(mixer.set_t_bar(0.0), Ok(Some(TransitionEvent::Cancelled)));
        mixer.set_t_bar(0.5)?;
        assert_eq!(mixer.set_t_bar(1.0), Ok(Some(TransitionEvent::Completed)));
        assert_eq!((mixer.program(), mixer.preview()), (2, 1));
        Ok(())
    }

    #[test]
    fn preview_is_locked_during_transition() -> Result<(), MixerError> {
        let mut mixer = Mixer::new(4)?;
        mixer.auto()?;
        assert_eq!(mixer.set_preview(4), Err(MixerError::TransitionInProgress));
        Ok(())
    }

    #[test]
    fn macro_round_trip_and_playback() -> Result<(), Box<dyn std::error::Error>> {
        let mut recorder = MacroRecorder::new("Abspann");
        recorder.record(Duration::ZERO, MixerCommand::SelectPreview(3))?;
        recorder.record(Duration::from_millis(50), MixerCommand::Auto)?;
        let macro_definition = recorder.finish();
        let json = macro_definition.to_json()?;
        let loaded = Macro::from_json(&json)?;
        assert_eq!(loaded, macro_definition);

        let mut mixer = Mixer::new(4)?;
        let mut player = MacroPlayer::new(&loaded)?;
        assert_eq!(player.advance(Duration::from_millis(49), &mut mixer)?, 1);
        assert_eq!(mixer.preview(), 3);
        assert!(!player.is_finished());
        assert_eq!(player.advance(Duration::from_millis(1), &mut mixer)?, 1);
        assert!(player.is_finished());
        assert!(mixer.transition_is_running());
        Ok(())
    }
}
