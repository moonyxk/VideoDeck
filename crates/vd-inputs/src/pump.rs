use crate::{SourceError, VideoSource};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use vd_core::{Frame, VideoFormat};

#[derive(Default)]
struct State {
    latest: Option<Frame>,
    error: Option<String>,
    finished: bool,
}

/// Runs a blocking capture/decode source off the caller thread and retains only its newest frame.
pub struct SourcePump {
    name: String,
    format: VideoFormat,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl SourcePump {
    pub fn start(source: Box<dyn VideoSource>) -> Result<Self, SourceError> {
        let name = source.name().to_owned();
        let format = source.format();
        let state = Arc::new(Mutex::new(State::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let worker_state = Arc::clone(&state);
        let worker_stop = Arc::clone(&stop);
        let worker = std::thread::Builder::new()
            .name(format!("videodeck-source-{name}"))
            .spawn(move || worker(source, worker_state, worker_stop, ready_tx))
            .map_err(|error| {
                SourceError::Unavailable(format!("could not start source '{name}': {error}"))
            })?;
        ready_rx.recv_timeout(Duration::from_secs(5)).map_err(|_| {
            stop.store(true, Ordering::Release);
            SourceError::Unavailable(format!(
                "source '{name}' did not produce a first frame within 5 seconds"
            ))
        })?;
        let state_guard = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let error = state_guard.error.clone();
        let ended_empty = state_guard.latest.is_none() && state_guard.finished;
        drop(state_guard);
        if let Some(error) = error {
            stop.store(true, Ordering::Release);
            let _ = worker.join();
            return Err(SourceError::Unavailable(format!(
                "source '{name}': {error}"
            )));
        }
        if ended_empty {
            stop.store(true, Ordering::Release);
            let _ = worker.join();
            return Err(SourceError::Unavailable(format!(
                "source '{name}' ended before its first frame"
            )));
        }
        Ok(Self {
            name,
            format,
            state,
            stop,
            worker: Some(worker),
        })
    }
}

impl VideoSource for SourcePump {
    fn name(&self) -> &str {
        &self.name
    }

    fn format(&self) -> VideoFormat {
        self.format
    }

    fn read_frame(&mut self) -> Result<Option<Frame>, SourceError> {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(error) = &state.error {
            return Err(SourceError::Unavailable(format!(
                "source '{}': {error}",
                self.name
            )));
        }
        Ok(state.latest.clone())
    }
}

impl Drop for SourcePump {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn worker(
    mut source: Box<dyn VideoSource>,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    ready: mpsc::SyncSender<()>,
) {
    let interval = source.format().frame_duration();
    let mut next = Instant::now();
    let mut ready = Some(ready);
    loop {
        if stop.load(Ordering::Acquire) {
            return;
        }
        let result = source.read_frame();
        {
            let mut state = state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match result {
                Ok(Some(frame)) => state.latest = Some(frame),
                Ok(None) => state.finished = true,
                Err(error) => state.error = Some(error.to_string()),
            }
        }
        if ready.take().is_some_and(|sender| sender.send(()).is_ok()) {
            // Initial readiness is delivered once.
        }
        if stop.load(Ordering::Acquire) {
            return;
        }
        let state = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.error.is_some() || state.finished {
            return;
        }
        drop(state);
        next += interval;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TestPattern, TestPatternSource};

    #[test]
    fn pump_delivers_a_first_frame_off_thread() -> Result<(), SourceError> {
        let format = VideoFormat::new(2, 2, 30, 1).map_err(SourceError::Frame)?;
        let source = TestPatternSource::new("test", format, TestPattern::ColorBars)?;
        let mut pump = SourcePump::start(Box::new(source))?;
        let frame = pump
            .read_frame()?
            .ok_or_else(|| SourceError::Unavailable("no frame".into()))?;
        assert_eq!(frame.format(), format);
        assert!(frame.sequence() < 2);
        Ok(())
    }
}
