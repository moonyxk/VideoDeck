#[cfg(target_os = "windows")]
use crate::ffmpeg::Installer as FfmpegInstaller;
use crate::theme;
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke, Vec2};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use thiserror::Error;
use vd_core::{
    Frame as VideoFrame, InputId, Macro, MacroRecorder, Mixer, MixerCommand, MixerError,
    TransitionKind, VideoFormat, WipeDirection,
};
use vd_deck::{DeckAction, DeckManager};
use vd_inputs::{
    list_cameras, list_ndi_sources, open_file, CameraDevice, CameraSource, NdiDevice, NdiSource,
    SourceError, SourcePump, TestPattern, TestPatternSource, VideoSource,
};
#[cfg(target_os = "windows")]
use vd_inputs::{list_screens, ScreenDevice, ScreenSource};
#[cfg(target_os = "linux")]
use vd_outputs::V4l2LoopbackSink;
use vd_outputs::{FfmpegRecorder, VideoSink};
use vd_render::{RenderError, SoftwareCompositor};

const PREVIEW_FORMAT: VideoFormat = VideoFormat::PREVIEW_640X360_30;

#[derive(Debug, Clone, PartialEq, Eq)]
enum ActiveSource {
    Camera(String),
    Ndi(String),
    #[cfg(target_os = "windows")]
    Screen(String),
    File(PathBuf),
}

#[derive(Debug, Clone)]
enum SourceChoice {
    Test,
    Camera(usize),
    Ndi(usize),
    #[cfg(target_os = "windows")]
    Screen(usize),
    File(PathBuf),
}

struct MacroRecording {
    started: Instant,
    recorder: MacroRecorder,
}

struct MacroPlayback {
    index: usize,
    next_step: usize,
    started: Instant,
}

struct InputSlot {
    id: InputId,
    name: String,
    test_name: &'static str,
    pattern: TestPattern,
    active_source: Option<ActiveSource>,
    source: Box<dyn VideoSource>,
    latest: VideoFrame,
    texture: egui::TextureHandle,
}

#[derive(Debug, Error)]
pub enum AppError {
    #[error("could not create mixer: {0}")]
    Mixer(#[from] MixerError),
    #[error("could not create input: {0}")]
    Source(#[from] SourceError),
}

pub struct VideoDeckApp {
    mixer: Mixer,
    inputs: Vec<InputSlot>,
    program_texture: egui::TextureHandle,
    preview_texture: egui::TextureHandle,
    last_tick: Instant,
    last_video_tick: Instant,
    t_bar: f32,
    transition_duration_ms: u32,
    error: Option<String>,
    fullscreen_output: bool,
    output_monitor: usize,
    recorder: Option<FfmpegRecorder>,
    recording_path: Option<PathBuf>,
    ffmpeg_available: bool,
    #[cfg(target_os = "windows")]
    ffmpeg_installer: FfmpegInstaller,
    #[cfg(target_os = "windows")]
    ffmpeg_install_active: bool,
    #[cfg(target_os = "windows")]
    ffmpeg_install_message: Option<String>,
    #[cfg(target_os = "windows")]
    ffmpeg_last_poll: Instant,
    deck: DeckManager,
    cameras: Vec<CameraDevice>,
    camera_discovery_error: Option<String>,
    ndi_devices: Vec<NdiDevice>,
    ndi_discovery_error: Option<String>,
    #[cfg(target_os = "windows")]
    screens: Vec<ScreenDevice>,
    #[cfg(target_os = "windows")]
    screen_discovery_error: Option<String>,
    macro_recording: Option<MacroRecording>,
    macros: Vec<Macro>,
    macro_playback: Option<MacroPlayback>,
    #[cfg(target_os = "linux")]
    virtual_camera: Option<V4l2LoopbackSink>,
    #[cfg(target_os = "linux")]
    virtual_camera_device: String,
}

impl VideoDeckApp {
    #[cfg(test)]
    pub fn new(ctx: &egui::Context) -> Result<Self, AppError> {
        let state_directory =
            std::env::temp_dir().join(format!("videodeck-test-{}", std::process::id()));
        Self::new_with_state(ctx, state_directory)
    }

    pub fn new_with_state(
        ctx: &egui::Context,
        _state_directory: PathBuf,
    ) -> Result<Self, AppError> {
        let patterns = [
            ("Farbtafeln", TestPattern::ColorBars),
            ("Kamera 2 · Test", TestPattern::Solid([160, 30, 35, 255])),
            ("Kamera 3 · Test", TestPattern::Solid([38, 85, 170, 255])),
            ("Schwarz", TestPattern::Solid([0, 0, 0, 255])),
        ];
        let mut inputs = Vec::with_capacity(patterns.len());
        for (index, (name, pattern)) in patterns.into_iter().enumerate() {
            let id = u8::try_from(index + 1).expect("four inputs fit in an input id");
            let mut source: Box<dyn VideoSource> = Box::new(SourcePump::start(Box::new(
                TestPatternSource::new(name, PREVIEW_FORMAT, pattern)?,
            ))?);
            let latest = source
                .read_frame()?
                .expect("test pattern sources are continuous");
            let texture = ctx.load_texture(
                format!("video-deck-input-{id}"),
                color_image(&latest),
                egui::TextureOptions::LINEAR,
            );
            inputs.push(InputSlot {
                id,
                name: name.to_owned(),
                test_name: name,
                pattern,
                active_source: None,
                source,
                latest,
                texture,
            });
        }

        let mixer = Mixer::new(u8::try_from(inputs.len()).expect("four inputs fit in u8"))?;
        let (cameras, camera_discovery_error) = match list_cameras() {
            Ok(cameras) => (cameras, None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        #[cfg(target_os = "windows")]
        let (screens, screen_discovery_error) = match list_screens() {
            Ok(screens) => (screens, None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        let program = &inputs[0].latest;
        let preview = &inputs[1].latest;
        Ok(Self {
            program_texture: ctx.load_texture(
                "video-deck-program",
                color_image(program),
                egui::TextureOptions::LINEAR,
            ),
            preview_texture: ctx.load_texture(
                "video-deck-preview",
                color_image(preview),
                egui::TextureOptions::LINEAR,
            ),
            inputs,
            transition_duration_ms: mixer.transition_duration_ms(),
            mixer,
            last_tick: Instant::now(),
            last_video_tick: Instant::now(),
            t_bar: 0.0,
            error: None,
            fullscreen_output: false,
            output_monitor: 2,
            recorder: None,
            recording_path: None,
            ffmpeg_available: crate::ffmpeg::is_available(),
            #[cfg(target_os = "windows")]
            ffmpeg_installer: FfmpegInstaller::new(_state_directory),
            #[cfg(target_os = "windows")]
            ffmpeg_install_active: false,
            #[cfg(target_os = "windows")]
            ffmpeg_install_message: None,
            #[cfg(target_os = "windows")]
            ffmpeg_last_poll: Instant::now(),
            deck: DeckManager::new(),
            cameras,
            camera_discovery_error,
            ndi_devices: Vec::new(),
            ndi_discovery_error: None,
            #[cfg(target_os = "windows")]
            screens,
            #[cfg(target_os = "windows")]
            screen_discovery_error,
            macro_recording: None,
            macros: Vec::new(),
            macro_playback: None,
            #[cfg(target_os = "linux")]
            virtual_camera: None,
            #[cfg(target_os = "linux")]
            virtual_camera_device: "/dev/video10".to_owned(),
        })
    }

    fn tick(&mut self) {
        #[cfg(target_os = "windows")]
        self.poll_ffmpeg_installer();
        for action in self.deck.poll(&self.mixer) {
            let command = match action {
                DeckAction::SelectPreview(input) => MixerCommand::SelectPreview(input),
                DeckAction::Cut => MixerCommand::Cut,
                DeckAction::Auto => MixerCommand::Auto,
                DeckAction::SetTransition(kind) => MixerCommand::SetTransitionKind(kind),
            };
            self.execute_mixer_command(command, true);
        }
        self.tick_macro_playback();
        let elapsed = self.last_tick.elapsed();
        self.last_tick = Instant::now();
        if self.mixer.advance(elapsed).is_some() {
            self.t_bar = 0.0;
        }
        if self.last_video_tick.elapsed() < PREVIEW_FORMAT.frame_duration() {
            return;
        }
        self.last_video_tick = Instant::now();

        for input in &mut self.inputs {
            match input.source.read_frame() {
                Ok(Some(frame)) => {
                    input.latest = frame;
                    input
                        .texture
                        .set(color_image(&input.latest), egui::TextureOptions::LINEAR);
                }
                Ok(None) => {}
                Err(error) => self.error = Some(format!("{}: {error}", input.name)),
            }
        }

        let composition = self.mixer.composition();
        let Some(source) = self.frame_for(composition.source) else {
            self.error = Some(format!("Input {} fehlt", composition.source));
            return;
        };
        let Some(target) = self.frame_for(composition.target) else {
            self.error = Some(format!("Input {} fehlt", composition.target));
            return;
        };
        match SoftwareCompositor::render(source, target, composition) {
            Ok(program) => {
                self.program_texture
                    .set(color_image(&program), egui::TextureOptions::LINEAR);
                let recording_result = self
                    .recorder
                    .as_mut()
                    .map(|recorder| recorder.write_frame(&program));
                if let Some(Err(error)) = recording_result {
                    self.error = Some(error.to_string());
                    log::warn!("recording stopped after a write error: {error}");
                    if let Some(mut recorder) = self.recorder.take() {
                        if let Err(error) = recorder.finish() {
                            log::warn!("could not finish failed recording: {error}");
                        }
                    }
                    self.recording_path = None;
                }
                #[cfg(target_os = "linux")]
                {
                    let virtual_camera_result = self
                        .virtual_camera
                        .as_mut()
                        .map(|sink| sink.write_frame(&program));
                    if let Some(Err(error)) = virtual_camera_result {
                        self.error = Some(error.to_string());
                        if let Some(mut sink) = self.virtual_camera.take() {
                            if let Err(finish_error) = sink.finish() {
                                log::warn!(
                                    "could not finish failed virtual camera: {finish_error}"
                                );
                            }
                        }
                    }
                }
            }
            Err(error) => self.report_render_error(error),
        }
        if let Some(preview) = self.frame_for(self.mixer.preview()) {
            self.preview_texture
                .set(color_image(preview), egui::TextureOptions::LINEAR);
        }
    }

    fn frame_for(&self, id: InputId) -> Option<&VideoFrame> {
        self.inputs
            .iter()
            .find(|input| input.id == id)
            .map(|input| &input.latest)
    }

    fn report_mixer_error(&mut self, error: MixerError) {
        self.error = Some(error.to_string());
        log::warn!("mixer command failed: {error}");
    }

    fn report_render_error(&mut self, error: RenderError) {
        self.error = Some(error.to_string());
        log::warn!("render failed: {error}");
    }

    fn select_preview(&mut self, id: InputId) {
        self.execute_mixer_command(MixerCommand::SelectPreview(id), true);
    }

    fn select_transition(&mut self, kind: TransitionKind) {
        self.execute_mixer_command(MixerCommand::SetTransitionKind(kind), true);
    }

    fn execute_mixer_command(&mut self, command: MixerCommand, record: bool) -> bool {
        if let Err(error) = self.mixer.apply(&command) {
            self.report_mixer_error(error);
            return false;
        }
        if record {
            if let Some(recording) = self.macro_recording.as_mut() {
                if let Err(error) = recording
                    .recorder
                    .record(recording.started.elapsed(), command)
                {
                    self.report_mixer_error(error);
                    return false;
                }
            }
        }
        self.error = None;
        true
    }

    fn toggle_macro_recording(&mut self) {
        if let Some(recording) = self.macro_recording.take() {
            let macro_definition = recording.recorder.finish();
            if macro_definition.steps.is_empty() {
                self.error = Some("Das Makro enthält keine Aktionen".into());
                return;
            }
            self.macros.push(macro_definition);
            self.error = None;
            return;
        }
        if self.macro_playback.is_some() {
            self.error = Some("Makro-Wiedergabe vor Aufnahme stoppen".into());
            return;
        }
        let number = self.macros.len() + 1;
        self.macro_recording = Some(MacroRecording {
            started: Instant::now(),
            recorder: MacroRecorder::new(format!("Makro {number}")),
        });
        self.error = None;
    }

    fn toggle_macro_playback(&mut self) {
        if self.macro_playback.take().is_some() {
            return;
        }
        if self.macro_recording.is_some() {
            self.error = Some("Makro-Aufnahme vor Wiedergabe beenden".into());
            return;
        }
        if self.macros.is_empty() {
            self.error = Some("Zuerst ein Makro aufnehmen".into());
            return;
        }
        self.macro_playback = Some(MacroPlayback {
            index: self.macros.len() - 1,
            next_step: 0,
            started: Instant::now(),
        });
        self.error = None;
    }

    fn tick_macro_playback(&mut self) {
        let Some(playback) = self.macro_playback.as_ref() else {
            return;
        };
        let elapsed_ms = playback
            .started
            .elapsed()
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX);
        let index = playback.index;
        let next_step = playback.next_step;
        let Some(macro_definition) = self.macros.get(index) else {
            self.macro_playback = None;
            return;
        };
        let Some(step) = macro_definition.steps.get(next_step) else {
            self.macro_playback = None;
            return;
        };
        if step.at_ms > elapsed_ms {
            return;
        }
        let command = step.command.clone();
        let completed = next_step + 1 == macro_definition.steps.len();
        if let Some(playback) = self.macro_playback.as_mut() {
            playback.next_step += 1;
        }
        let succeeded = self.execute_mixer_command(command, false);
        if completed {
            self.macro_playback = None;
            if succeeded {
                self.error = None;
            }
        }
    }

    fn assign_input_source(&mut self, id: InputId, choice: SourceChoice) {
        let Some(slot_index) = self.inputs.iter().position(|input| input.id == id) else {
            self.error = Some(format!("Input {id} fehlt"));
            return;
        };
        let (source, name, active_source) = match choice {
            SourceChoice::Camera(index) => {
                let Some(device) = self.cameras.get(index).cloned() else {
                    self.error = Some("Die ausgewählte Kamera ist nicht mehr verfügbar".into());
                    return;
                };
                let camera_name = device.name.clone();
                let camera_id = device.id.clone();
                match CameraSource::open(device, PREVIEW_FORMAT) {
                    Ok(source) => (
                        Box::new(source) as Box<dyn VideoSource>,
                        camera_name,
                        Some(ActiveSource::Camera(camera_id)),
                    ),
                    Err(error) => {
                        self.error = Some(error.to_string());
                        return;
                    }
                }
            }
            SourceChoice::Ndi(index) => {
                let Some(device) = self.ndi_devices.get(index).cloned() else {
                    self.error = Some("Die ausgewählte NDI-Quelle ist nicht mehr verfügbar".into());
                    return;
                };
                let source_name = device.name.clone();
                let source_id = device.id.clone();
                match NdiSource::open(device, PREVIEW_FORMAT) {
                    Ok(source) => (
                        Box::new(source) as Box<dyn VideoSource>,
                        source_name,
                        Some(ActiveSource::Ndi(source_id)),
                    ),
                    Err(error) => {
                        self.error = Some(error.to_string());
                        return;
                    }
                }
            }
            #[cfg(target_os = "windows")]
            SourceChoice::Screen(index) => {
                let Some(device) = self.screens.get(index).cloned() else {
                    self.error = Some("Der ausgewählte Monitor ist nicht mehr verfügbar".into());
                    return;
                };
                let screen_name = device.name.clone();
                let screen_id = device.id.clone();
                match ScreenSource::open(device, PREVIEW_FORMAT) {
                    Ok(source) => (
                        Box::new(source) as Box<dyn VideoSource>,
                        screen_name,
                        Some(ActiveSource::Screen(screen_id)),
                    ),
                    Err(error) => {
                        self.error = Some(error.to_string());
                        return;
                    }
                }
            }
            SourceChoice::File(path) => {
                let name = path.display().to_string();
                match open_file(&path, PREVIEW_FORMAT) {
                    Ok(source) => (source, name, Some(ActiveSource::File(path))),
                    Err(error) => {
                        self.error = Some(error.to_string());
                        return;
                    }
                }
            }
            SourceChoice::Test => {
                let input = &self.inputs[slot_index];
                match TestPatternSource::new(input.test_name, PREVIEW_FORMAT, input.pattern) {
                    Ok(source) => (
                        Box::new(source) as Box<dyn VideoSource>,
                        input.test_name.to_owned(),
                        None,
                    ),
                    Err(error) => {
                        self.error = Some(error.to_string());
                        return;
                    }
                }
            }
        };
        let mut source: Box<dyn VideoSource> = match SourcePump::start(source) {
            Ok(source) => Box::new(source),
            Err(error) => {
                self.error = Some(error.to_string());
                return;
            }
        };
        match source.read_frame() {
            Ok(Some(frame)) => {
                let input = &mut self.inputs[slot_index];
                input
                    .texture
                    .set(color_image(&frame), egui::TextureOptions::LINEAR);
                input.source = source;
                input.latest = frame;
                input.name = name;
                input.active_source = active_source;
                self.error = None;
            }
            Ok(None) => self.error = Some("Die neue Eingabequelle lieferte kein Bild".into()),
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn discover_ndi_sources(&mut self) {
        match list_ndi_sources(Duration::from_millis(750)) {
            Ok(sources) => {
                self.ndi_devices = sources;
                self.ndi_discovery_error = None;
                self.error = None;
            }
            Err(error) => {
                self.ndi_devices.clear();
                self.ndi_discovery_error = Some(error.to_string());
            }
        }
    }

    fn toggle_fullscreen_output(&mut self) {
        self.fullscreen_output = !self.fullscreen_output;
        if self.fullscreen_output {
            log::info!(
                "fullscreen output opened on monitor {}",
                self.output_monitor
            );
        }
    }

    fn toggle_recording(&mut self) {
        if self.recorder.is_some() {
            self.finish_recording();
            return;
        }
        let directory = PathBuf::from("target").join("recordings");
        if let Err(error) = std::fs::create_dir_all(&directory) {
            self.error = Some(format!(
                "Aufnahmeordner konnte nicht erstellt werden: {error}"
            ));
            return;
        }
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let path = directory.join(format!("videodeck-{timestamp}.mkv"));
        match FfmpegRecorder::start(&path, PREVIEW_FORMAT) {
            Ok(recorder) => {
                self.error = None;
                self.recording_path = Some(path.clone());
                self.recorder = Some(recorder);
                log::info!("recording started: {}", path.display());
            }
            Err(error) => {
                self.error = Some(error.to_string());
                log::warn!("could not start recording: {error}");
            }
        }
    }

    fn finish_recording(&mut self) {
        if let Some(mut recorder) = self.recorder.take() {
            match recorder.finish() {
                Ok(()) => {
                    self.error = None;
                    if let Some(path) = &self.recording_path {
                        log::info!("recording finished: {}", path.display());
                    }
                }
                Err(error) => {
                    self.error = Some(error.to_string());
                    log::warn!("could not finish recording: {error}");
                }
            }
        }
        self.recording_path = None;
    }

    #[cfg(target_os = "windows")]
    fn install_ffmpeg(&mut self) {
        if self.ffmpeg_install_active {
            return;
        }
        match self.ffmpeg_installer.start() {
            Ok(status) => {
                self.ffmpeg_install_active = !status.is_finished();
                self.ffmpeg_install_message = Some(status.message);
                self.ffmpeg_last_poll = Instant::now();
                log::info!(
                    "FFmpeg installer started in background (PID {})",
                    status.process_id
                );
            }
            Err(error) => {
                self.error = Some(error.to_string());
                log::warn!("could not start FFmpeg installer: {error}");
            }
        }
    }

    #[cfg(target_os = "windows")]
    fn poll_ffmpeg_installer(&mut self) {
        if !self.ffmpeg_install_active
            || self.ffmpeg_last_poll.elapsed() < Duration::from_millis(750)
        {
            return;
        }
        self.ffmpeg_last_poll = Instant::now();
        match self.ffmpeg_installer.poll() {
            Ok(Some(status)) => {
                self.ffmpeg_install_message = Some(status.message.clone());
                if status.is_finished() {
                    self.ffmpeg_install_active = false;
                    if status.is_success() {
                        if self.ffmpeg_installer.activate(&status) {
                            self.ffmpeg_available = true;
                            self.error = None;
                            log::info!("FFmpeg became available: {}", status.ffmpeg_path);
                        } else {
                            self.error = Some(
                                "FFmpeg wurde installiert, ist aber nicht ausführbar. Starte VideoDeck neu."
                                    .into(),
                            );
                        }
                    } else {
                        self.error = Some(format!(
                            "{} (Log: {})",
                            status.message,
                            self.ffmpeg_installer.log_file().display()
                        ));
                    }
                }
            }
            Ok(None) => {}
            Err(error) => {
                self.ffmpeg_install_active = false;
                self.error = Some(error.to_string());
                log::warn!("could not read FFmpeg installer status: {error}");
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn toggle_virtual_camera(&mut self) {
        if let Some(mut sink) = self.virtual_camera.take() {
            if let Err(error) = sink.finish() {
                self.error = Some(error.to_string());
            } else {
                self.error = None;
            }
            return;
        }
        match V4l2LoopbackSink::start(&self.virtual_camera_device, PREVIEW_FORMAT) {
            Ok(sink) => {
                self.virtual_camera = Some(sink);
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn show_fullscreen_output(&mut self, ctx: &egui::Context) {
        if !self.fullscreen_output {
            return;
        }
        let mut close = false;
        let texture = self.program_texture.id();
        let builder = egui::ViewportBuilder::default()
            .with_title("VideoDeck Program")
            .with_decorations(false)
            .with_fullscreen(true)
            .with_monitor(self.output_monitor.saturating_sub(1));
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("video-deck-program-output"),
            builder,
            |ui, _class| {
                if ui.input(|input| {
                    input.viewport().close_requested() || input.key_pressed(egui::Key::Escape)
                }) {
                    close = true;
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(Color32::BLACK))
                    .show(ui, |ui| {
                        let available = ui.available_size();
                        let width = available.x.min(available.y * 16.0 / 9.0);
                        let height = width * 9.0 / 16.0;
                        ui.centered_and_justified(|ui| {
                            ui.add(
                                egui::Image::new((texture, Vec2::new(width, height)))
                                    .alt_text("VideoDeck Program-Ausgabe"),
                            );
                        });
                    });
            },
        );
        if close {
            self.fullscreen_output = false;
        }
    }

    fn program_preview_panels(&mut self, ui: &mut egui::Ui) {
        let max_image_height = if ui.available_height() < 650.0 {
            190.0
        } else {
            300.0
        };
        ui.columns(2, |columns| {
            monitor_panel(
                &mut columns[0],
                "PREVIEW",
                &self.preview_texture,
                self.mixer.preview(),
                theme::PREVIEW,
                max_image_height,
            );
            monitor_panel(
                &mut columns[1],
                "PROGRAM",
                &self.program_texture,
                self.mixer.program(),
                theme::PROGRAM,
                max_image_height,
            );
        });
    }

    fn transition_strip(&mut self, ui: &mut egui::Ui) {
        Frame::group(ui.style())
            .fill(theme::PANEL)
            .stroke(Stroke::new(1.0, theme::BORDER))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("TRANSITION").strong().color(theme::MUTED));
                    ui.add_space(10.0);
                    self.transition_choice(ui, "MIX", TransitionKind::Mix);
                    self.transition_choice(ui, "DIP", TransitionKind::Dip);
                    self.transition_choice(
                        ui,
                        "WIPE →",
                        TransitionKind::Wipe(WipeDirection::LeftToRight),
                    );

                    ui.separator();
                    let old_duration = self.transition_duration_ms;
                    ui.label("Dauer");
                    ui.add(
                        egui::DragValue::new(&mut self.transition_duration_ms)
                            .range(100..=5_000)
                            .speed(25.0)
                            .suffix(" ms"),
                    );
                    if old_duration != self.transition_duration_ms {
                        self.execute_mixer_command(
                            MixerCommand::SetTransitionDurationMs(self.transition_duration_ms),
                            true,
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("AUTO").strong())
                                    .fill(theme::TRANSITION),
                            )
                            .clicked()
                        {
                            self.execute_mixer_command(MixerCommand::Auto, true);
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new("CUT").strong())
                                    .fill(theme::PROGRAM),
                            )
                            .clicked()
                        {
                            self.execute_mixer_command(MixerCommand::Cut, true);
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label("T-BAR");
                    let old_t_bar = self.t_bar;
                    ui.add(
                        egui::Slider::new(&mut self.t_bar, 0.0..=1.0)
                            .show_value(true)
                            .text("")
                            .suffix(""),
                    );
                    if old_t_bar != self.t_bar {
                        self.execute_mixer_command(MixerCommand::SetTBar(self.t_bar), true);
                        if self.t_bar == 1.0 {
                            self.t_bar = 0.0;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let playback = self.macro_playback.is_some();
                        let record_label = if self.macro_recording.is_some() {
                            "MAKRO STOPPEN"
                        } else {
                            "MAKRO AUFNEHMEN"
                        };
                        if ui.button(record_label).clicked() {
                            self.toggle_macro_recording();
                        }
                        let play_label = if playback {
                            "MAKRO ABBRECHEN"
                        } else {
                            "MAKRO ABSPIELEN"
                        };
                        if ui
                            .add_enabled(
                                !self.macros.is_empty() || playback,
                                egui::Button::new(play_label),
                            )
                            .clicked()
                        {
                            self.toggle_macro_playback();
                        }
                    });
                });
            });
    }

    fn transition_choice(&mut self, ui: &mut egui::Ui, label: &str, kind: TransitionKind) {
        let selected = self.mixer.transition_kind() == kind;
        if ui
            .selectable_label(selected, RichText::new(label).strong())
            .clicked()
        {
            self.select_transition(kind);
        }
    }

    fn input_strip(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("INPUTS").strong().color(theme::MUTED));
        let max_image_height = if ui.available_height() < 190.0 {
            80.0
        } else {
            105.0
        };
        let mut selected = None;
        let mut source_change = None;
        ui.columns(self.inputs.len(), |columns| {
            for (column, input) in columns.iter_mut().zip(&self.inputs) {
                let program = self.mixer.program() == input.id;
                let preview = self.mixer.preview() == input.id;
                let stroke = if program {
                    Stroke::new(2.0, theme::PROGRAM)
                } else if preview {
                    Stroke::new(2.0, theme::PREVIEW)
                } else {
                    Stroke::new(1.0, theme::BORDER)
                };
                Frame::group(column.style())
                    .fill(theme::PANEL)
                    .stroke(stroke)
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::symmetric(6, 5))
                    .show(column, |column| {
                        let available = column.available_width();
                        let width = available.min(max_image_height * 16.0 / 9.0);
                        let height = width * 9.0 / 16.0;
                        let side = (available - width) / 2.0;
                        column.horizontal(|column| {
                            column.add_space(side);
                            let response = column.add(
                                egui::Image::new((input.texture.id(), Vec2::new(width, height)))
                                    .alt_text(format!(
                                        "Input {} {} auf Preview",
                                        input.id, input.name
                                    ))
                                    .sense(egui::Sense::click()),
                            );
                            if response.clicked() {
                                selected = Some(input.id);
                            }
                        });
                        column.horizontal(|column| {
                            column.label(
                                RichText::new(format!("{}  {}", input.id, input.name)).strong(),
                            );
                            if program {
                                column.label(RichText::new("PGM").color(theme::PROGRAM));
                            } else if preview {
                                column.label(RichText::new("PVW").color(theme::PREVIEW));
                            }
                        });
                        let (
                            selected_text,
                            selected_camera,
                            selected_ndi,
                            _selected_screen,
                            selected_test,
                        ): (
                            String,
                            Option<usize>,
                            Option<usize>,
                            Option<usize>,
                            bool,
                        ) = match &input.active_source {
                            Some(ActiveSource::Camera(id)) => self
                                .cameras
                                .iter()
                                .position(|camera| &camera.id == id)
                                .map_or(
                                    ("Kamera getrennt".to_owned(), None, None, None, false),
                                    |index| {
                                        (
                                            self.cameras[index].name.clone(),
                                            Some(index),
                                            None,
                                            None,
                                            false,
                                        )
                                    },
                                ),
                            Some(ActiveSource::Ndi(id)) => self
                                .ndi_devices
                                .iter()
                                .position(|source| &source.id == id)
                                .map_or(
                                    ("NDI getrennt".to_owned(), None, None, None, false),
                                    |index| {
                                        (
                                            format!("NDI · {}", self.ndi_devices[index].name),
                                            None,
                                            Some(index),
                                            None,
                                            false,
                                        )
                                    },
                                ),
                            #[cfg(target_os = "windows")]
                            Some(ActiveSource::Screen(id)) => self
                                .screens
                                .iter()
                                .position(|screen| &screen.id == id)
                                .map_or(
                                    ("Monitor getrennt".to_owned(), None, None, None, false),
                                    |index| {
                                        (
                                            format!("Bildschirm · {}", self.screens[index].name),
                                            None,
                                            None,
                                            Some(index),
                                            false,
                                        )
                                    },
                                ),
                            Some(ActiveSource::File(path)) => (
                                path.file_name().map_or_else(
                                    || path.display().to_string(),
                                    |name| name.to_string_lossy().into_owned(),
                                ),
                                None,
                                None,
                                None,
                                false,
                            ),
                            None => ("Testbild".to_owned(), None, None, None, true),
                        };
                        egui::ComboBox::from_id_salt(("video-input-source", input.id))
                            .width(column.available_width())
                            .selected_text(selected_text)
                            .show_ui(column, |column| {
                                if column.selectable_label(selected_test, "Testbild").clicked() {
                                    source_change = Some((input.id, SourceChoice::Test));
                                }
                                for (index, camera) in self.cameras.iter().enumerate() {
                                    if column
                                        .selectable_label(
                                            selected_camera == Some(index),
                                            &camera.name,
                                        )
                                        .clicked()
                                    {
                                        source_change =
                                            Some((input.id, SourceChoice::Camera(index)));
                                    }
                                }
                                for (index, source) in self.ndi_devices.iter().enumerate() {
                                    if column
                                        .selectable_label(
                                            selected_ndi == Some(index),
                                            format!("NDI · {}", source.name),
                                        )
                                        .clicked()
                                    {
                                        source_change = Some((input.id, SourceChoice::Ndi(index)));
                                    }
                                }
                                if column.selectable_label(false, "Datei öffnen …").clicked() {
                                    if let Some(path) = rfd::FileDialog::new()
                                        .add_filter(
                                            "Video oder Bild",
                                            &[
                                                "mp4", "mkv", "mov", "webm", "avi", "png", "jpg",
                                                "jpeg", "webp",
                                            ],
                                        )
                                        .pick_file()
                                    {
                                        source_change = Some((input.id, SourceChoice::File(path)));
                                    }
                                }
                                #[cfg(target_os = "windows")]
                                for (index, screen) in self.screens.iter().enumerate() {
                                    if column
                                        .selectable_label(
                                            _selected_screen == Some(index),
                                            format!("Bildschirm · {}", screen.name),
                                        )
                                        .clicked()
                                    {
                                        source_change =
                                            Some((input.id, SourceChoice::Screen(index)));
                                    }
                                }
                            });
                    });
            }
        });
        if let Some(id) = selected {
            self.select_preview(id);
        }
        if let Some((id, choice)) = source_change {
            self.assign_input_source(id, choice);
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let fullscreen_label = if self.fullscreen_output {
                "Vollbild schließen"
            } else {
                "Vollbild öffnen"
            };
            if ui.button(fullscreen_label).clicked() {
                self.toggle_fullscreen_output();
            }
            ui.label("Monitor");
            ui.add(
                egui::DragValue::new(&mut self.output_monitor)
                    .range(1..=8)
                    .speed(0.05),
            );
            let record_label = if self.recorder.is_some() {
                "Aufnahme stoppen"
            } else {
                "Aufnahme starten"
            };
            let recording_button = egui::Button::new(RichText::new(record_label).color(
                if self.recorder.is_some() {
                    Color32::WHITE
                } else {
                    theme::PROGRAM
                },
            ));
            if ui.add(recording_button).clicked() {
                self.toggle_recording();
            }
            #[cfg(target_os = "windows")]
            if !self.ffmpeg_available {
                if self.ffmpeg_install_active {
                    ui.add_enabled(
                        false,
                        egui::Button::new(
                            self.ffmpeg_install_message
                                .as_deref()
                                .unwrap_or("FFmpeg wird installiert …"),
                        ),
                    );
                } else if ui.button("FFmpeg installieren").clicked() {
                    self.install_ffmpeg();
                }
            }
            #[cfg(target_os = "linux")]
            {
                ui.add(
                    egui::TextEdit::singleline(&mut self.virtual_camera_device)
                        .desired_width(95.0)
                        .hint_text("/dev/videoN"),
                );
                let virtual_camera_label = if self.virtual_camera.is_some() {
                    "Virtcam stoppen"
                } else {
                    "Virtcam starten"
                };
                if ui.button(virtual_camera_label).clicked() {
                    self.toggle_virtual_camera();
                }
            }
            ui.separator();
            ui.label(RichText::new(format!("{}", PREVIEW_FORMAT)).color(theme::MUTED));
            ui.separator();
            let recording = self
                .recording_path
                .as_ref()
                .map_or_else(|| "bereit".to_owned(), |path| path.display().to_string());
            #[cfg(target_os = "linux")]
            let virtual_camera = if self.virtual_camera.is_some() {
                "aktiv"
            } else {
                "bereit"
            };
            #[cfg(target_os = "windows")]
            let virtual_camera = "S1 offen";
            ui.label(
                RichText::new(format!(
                    "Virtuelle Kamera: {virtual_camera}  ·  Aufnahme: {recording}  ·  FFmpeg: {}",
                    if self.ffmpeg_available {
                        "bereit"
                    } else {
                        "fehlt"
                    }
                ))
                .color(theme::MUTED),
            );
            if let Some(error) = self.error.clone() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button(RichText::new("Schließen").color(theme::PROGRAM))
                        .clicked()
                    {
                        self.error = None;
                    }
                    ui.colored_label(theme::PROGRAM, error);
                });
            }
        });
    }
}

impl eframe::App for VideoDeckApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.tick();
        let ctx = ui.ctx().clone();
        ctx.request_repaint();
        egui::Panel::top("video-deck-header")
            .frame(
                Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(Margin::symmetric(18, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(RichText::new("VIDEODECK").strong().size(20.0));
                    ui.label(RichText::new("PROTOTYP").strong().color(theme::TRANSITION));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let status = self.deck.status().map_or_else(
                            || "Stream Deck: nicht verbunden".to_owned(),
                            |deck| {
                                format!("Stream Deck: {} · {} Tasten", deck.name, deck.key_count)
                            },
                        );
                        ui.label(RichText::new(status).color(theme::MUTED));
                        ui.separator();
                        let camera_status = self.camera_discovery_error.as_ref().map_or_else(
                            || format!("Kameras: {}", self.cameras.len()),
                            |error| format!("Kameras: Fehler ({error})"),
                        );
                        ui.label(RichText::new(camera_status).color(theme::MUTED));
                        #[cfg(target_os = "windows")]
                        {
                            ui.separator();
                            let screen_status = self.screen_discovery_error.as_ref().map_or_else(
                                || format!("Bildschirme: {}", self.screens.len()),
                                |error| format!("Bildschirme: Fehler ({error})"),
                            );
                            ui.label(RichText::new(screen_status).color(theme::MUTED));
                        }
                        ui.separator();
                        if ui.button("NDI suchen").clicked() {
                            self.discover_ndi_sources();
                        }
                        let ndi_status = self.ndi_discovery_error.as_ref().map_or_else(
                            || {
                                if self.ndi_devices.is_empty() {
                                    "NDI: nicht gesucht".to_owned()
                                } else {
                                    format!("NDI: {}", self.ndi_devices.len())
                                }
                            },
                            |error| format!("NDI: {error}"),
                        );
                        ui.label(RichText::new(ndi_status).color(theme::MUTED));
                    });
                });
            });
        egui::Panel::bottom("video-deck-footer")
            .frame(
                Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(Margin::symmetric(18, 7)),
            )
            .show(ui, |ui| self.footer(ui));
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::BACKGROUND)
                    .inner_margin(Margin::symmetric(18, 14)),
            )
            .show(ui, |ui| {
                self.program_preview_panels(ui);
                ui.add_space(8.0);
                self.transition_strip(ui);
                ui.add_space(10.0);
                self.input_strip(ui);
            });
        self.show_fullscreen_output(ui.ctx());
    }
}

impl Drop for VideoDeckApp {
    fn drop(&mut self) {
        if let Some(mut recorder) = self.recorder.take() {
            if let Err(error) = recorder.finish() {
                log::warn!("could not finish recording during shutdown: {error}");
            }
        }
        #[cfg(target_os = "linux")]
        if let Some(mut sink) = self.virtual_camera.take() {
            if let Err(error) = sink.finish() {
                log::warn!("could not finish virtual camera during shutdown: {error}");
            }
        }
    }
}

fn monitor_panel(
    ui: &mut egui::Ui,
    title: &str,
    texture: &egui::TextureHandle,
    input: InputId,
    tally: Color32,
    max_image_height: f32,
) {
    Frame::group(ui.style())
        .fill(theme::PANEL)
        .stroke(Stroke::new(2.0, tally))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).strong().color(tally));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("INPUT {input}")).color(theme::MUTED));
                });
            });
            let available = ui.available_width();
            let width = available.min(max_image_height * 16.0 / 9.0);
            let height = width * 9.0 / 16.0;
            ui.horizontal(|ui| {
                ui.add_space((available - width) / 2.0);
                ui.add(
                    egui::Image::new((texture.id(), Vec2::new(width, height)))
                        .alt_text(format!("{title} Input {input}")),
                );
            });
        });
}

fn color_image(frame: &VideoFrame) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied(
        [
            frame.format().width() as usize,
            frame.format().height() as usize,
        ],
        frame.pixels(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn creates_control_surface() -> Result<(), AppError> {
        let ctx = egui::Context::default();
        let app = VideoDeckApp::new(&ctx)?;
        assert_eq!(app.inputs.len(), 4);
        assert_eq!((app.mixer.program(), app.mixer.preview()), (1, 2));
        Ok(())
    }

    #[test]
    fn core_controls_are_keyboard_and_pointer_addressable() {
        let mut harness = egui_kittest::Harness::builder()
            .with_size(eframe::egui::vec2(1280.0, 800.0))
            .with_accessibility_check(true)
            .wgpu()
            .build_eframe(|creation| {
                fastframe_fonts::FontSetup::default().install(&creation.egui_ctx);
                crate::theme::apply(&creation.egui_ctx);
                VideoDeckApp::new(&creation.egui_ctx).expect("control surface starts")
            });
        harness.run_steps(2);
        harness
            .get_by_label("Input 3 Kamera 3 · Test auf Preview")
            .click();
        harness.run_steps(2);
        assert_eq!(harness.state().mixer.preview(), 3);

        harness.get_by_label("CUT").click();
        harness.run_steps(2);
        assert_eq!(
            (
                harness.state().mixer.program(),
                harness.state().mixer.preview()
            ),
            (3, 1)
        );

        harness.get_by_label("WIPE →").click();
        harness.run_steps(2);
        assert_eq!(
            harness.state().mixer.transition_kind(),
            TransitionKind::Wipe(WipeDirection::LeftToRight)
        );
    }

    #[test]
    fn records_and_replays_ui_actions_as_macro() {
        let mut harness = egui_kittest::Harness::builder()
            .with_size(eframe::egui::vec2(1280.0, 800.0))
            .with_accessibility_check(true)
            .wgpu()
            .build_eframe(|creation| {
                fastframe_fonts::FontSetup::default().install(&creation.egui_ctx);
                crate::theme::apply(&creation.egui_ctx);
                VideoDeckApp::new(&creation.egui_ctx).expect("control surface starts")
            });
        harness.run_steps(2);
        harness.get_by_label("MAKRO AUFNEHMEN").click();
        harness.run_steps(2);
        harness
            .get_by_label("Input 3 Kamera 3 · Test auf Preview")
            .click();
        harness.run_steps(2);
        harness.get_by_label("CUT").click();
        harness.run_steps(2);
        harness.get_by_label("MAKRO STOPPEN").click();
        harness.run_steps(2);
        assert_eq!(harness.state().macros.len(), 1);
        assert_eq!(harness.state().macros[0].steps.len(), 2);

        harness.get_by_label("MAKRO ABSPIELEN").click();
        harness.run_steps(1);
        harness
            .state_mut()
            .macro_playback
            .as_mut()
            .expect("playback started")
            .started = Instant::now() - Duration::from_secs(1);
        harness.run_steps(8);
        assert!(harness.state().macro_playback.is_none());
        assert_eq!(harness.state().mixer.program(), 3);
    }

    #[test]
    fn exposes_ffmpeg_installer_when_ffmpeg_is_missing() {
        let mut harness = egui_kittest::Harness::builder()
            .with_size(eframe::egui::vec2(1280.0, 800.0))
            .with_accessibility_check(true)
            .wgpu()
            .build_eframe(|creation| {
                fastframe_fonts::FontSetup::default().install(&creation.egui_ctx);
                crate::theme::apply(&creation.egui_ctx);
                VideoDeckApp::new(&creation.egui_ctx).expect("control surface starts")
            });
        harness.state_mut().ffmpeg_available = false;
        harness.run_steps(2);
        #[cfg(target_os = "windows")]
        harness.get_by_label("FFmpeg installieren");
    }

    #[test]
    #[ignore = "requires the attached 1080p FHD Camera and local FFmpeg"]
    fn records_full_hd_camera_pipeline() -> Result<(), Box<dyn std::error::Error>> {
        use std::collections::HashSet;
        use vd_inputs::{list_cameras, CameraSource, SourcePump};
        use vd_outputs::{FfmpegRecorder, VideoSink};

        const NAME: &str = "1080p FHD Camera";
        let device = list_cameras()?
            .into_iter()
            .find(|device| device.name.eq_ignore_ascii_case(NAME))
            .ok_or_else(|| SourceError::Unavailable(format!("{NAME} was not found")))?;
        let format = VideoFormat::new(1920, 1080, 30, 1)?;
        let mut source = SourcePump::start(Box::new(CameraSource::open(device, format)?))?;
        let output = std::env::temp_dir().join(format!(
            "videodeck-full-hd-camera-{}.mkv",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&output);
        let mut recorder = FfmpegRecorder::start(&output, format)?;
        let mut unique_sequences = HashSet::new();
        let mut next_tick = Instant::now();

        for _ in 0..90 {
            let frame = source
                .read_frame()?
                .ok_or_else(|| SourceError::Unavailable("no camera frame".into()))?;
            unique_sequences.insert(frame.sequence());
            recorder.write_frame(&frame)?;
            next_tick += format.frame_duration();
            let now = Instant::now();
            if next_tick > now {
                std::thread::sleep(next_tick - now);
            } else {
                next_tick = now;
            }
        }
        recorder.finish()?;
        drop(source);

        let probe = std::process::Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-count_frames",
                "-show_entries",
                "stream=width,height,nb_read_frames,r_frame_rate",
                "-of",
                "csv=p=0:s=x",
            ])
            .arg(&output)
            .output()?;
        assert!(probe.status.success(), "ffprobe failed");
        let dimensions = String::from_utf8(probe.stdout)?;
        let dimensions = dimensions.trim();
        assert_eq!(dimensions, "1920x1080x30/1x90");
        assert!(
            unique_sequences.len() >= 15,
            "camera supplied only {} unique frames during the recording",
            unique_sequences.len()
        );
        eprintln!(
            "{NAME}: recorded 90 Full-HD frames to {} using {} unique camera frames",
            output.display(),
            unique_sequences.len()
        );
        std::fs::remove_file(output)?;
        Ok(())
    }
}
