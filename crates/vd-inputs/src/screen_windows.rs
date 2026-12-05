use crate::{SourceError, VideoSource};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use vd_core::{Frame, VideoFormat};
use windows_capture::dxgi_duplication_api::{
    DxgiDuplicationApi, DxgiDuplicationFormat, Error as DxgiError,
};
use windows_capture::monitor::Monitor;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenDevice {
    pub id: String,
    pub name: String,
    index: usize,
}

pub fn list_screens() -> Result<Vec<ScreenDevice>, SourceError> {
    let monitors = Monitor::enumerate().map_err(|error| SourceError::Screen(error.to_string()))?;
    monitors
        .into_iter()
        .enumerate()
        .map(|(zero_index, monitor)| {
            let index = zero_index + 1;
            let name = monitor
                .name()
                .unwrap_or_else(|_| format!("Monitor {index}"));
            Ok(ScreenDevice {
                id: format!("windows-monitor-{index}"),
                name,
                index,
            })
        })
        .collect()
}

#[derive(Default)]
struct Shared {
    latest: Option<Frame>,
    error: Option<String>,
}

pub struct ScreenSource {
    name: String,
    format: VideoFormat,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl ScreenSource {
    pub fn open(device: ScreenDevice, format: VideoFormat) -> Result<Self, SourceError> {
        let monitor = Monitor::from_index(device.index)
            .map_err(|error| SourceError::Screen(error.to_string()))?;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let worker_shared = Arc::clone(&shared);
        let worker_stop = Arc::clone(&stop);
        let worker = std::thread::Builder::new()
            .name(format!("videodeck-screen-{}", device.index))
            .spawn(move || capture_worker(monitor, format, worker_shared, worker_stop, ready_tx))
            .map_err(|error| {
                SourceError::Screen(format!("could not start capture thread: {error}"))
            })?;
        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(()) => {
                let error = shared
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .error
                    .clone();
                if let Some(error) = error {
                    stop.store(true, Ordering::Release);
                    let _ = worker.join();
                    return Err(SourceError::Screen(error));
                }
            }
            Err(error) => {
                stop.store(true, Ordering::Release);
                let _ = worker.join();
                return Err(SourceError::Screen(format!(
                    "the first screen frame did not arrive: {error}"
                )));
            }
        }
        Ok(Self {
            name: device.name,
            format,
            shared,
            stop,
            worker: Some(worker),
        })
    }
}

impl VideoSource for ScreenSource {
    fn name(&self) -> &str {
        &self.name
    }

    fn format(&self) -> VideoFormat {
        self.format
    }

    fn read_frame(&mut self) -> Result<Option<Frame>, SourceError> {
        let shared = self
            .shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(error) = &shared.error {
            return Err(SourceError::Screen(error.clone()));
        }
        Ok(shared.latest.clone())
    }
}

impl Drop for ScreenSource {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn capture_worker(
    monitor: Monitor,
    format: VideoFormat,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    ready: mpsc::SyncSender<()>,
) {
    let mut ready = Some(ready);
    let mut sequence = 0u64;
    let mut scratch = Vec::new();
    let mut duplication =
        match DxgiDuplicationApi::new_options(monitor, &[DxgiDuplicationFormat::Bgra8]) {
            Ok(duplication) => duplication,
            Err(error) => {
                set_error(&shared, error.to_string());
                notify_ready(&mut ready);
                return;
            }
        };

    while !stop.load(Ordering::Acquire) {
        let mut captured = match duplication.acquire_next_frame(33) {
            Ok(frame) => frame,
            Err(DxgiError::Timeout) => continue,
            Err(error) => {
                set_error(&shared, error.to_string());
                notify_ready(&mut ready);
                return;
            }
        };
        let buffer = match captured.buffer() {
            Ok(buffer) => buffer,
            Err(error) => {
                set_error(&shared, error.to_string());
                notify_ready(&mut ready);
                return;
            }
        };
        let width = buffer.width();
        let height = buffer.height();
        let mut pixels = buffer.as_nopadding_buffer(&mut scratch).to_vec();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        if width != format.width() || height != format.height() {
            pixels = match image::RgbaImage::from_raw(width, height, pixels) {
                Some(image) => image::DynamicImage::ImageRgba8(image)
                    .resize_exact(
                        format.width(),
                        format.height(),
                        image::imageops::FilterType::Triangle,
                    )
                    .into_rgba8()
                    .into_raw(),
                None => {
                    set_error(&shared, "screen frame dimensions do not match data".into());
                    notify_ready(&mut ready);
                    return;
                }
            };
        }
        let current = sequence;
        sequence = sequence.saturating_add(1);
        let frame = match Frame::new(
            format,
            crate::timestamp_for(format, current),
            current,
            pixels,
        ) {
            Ok(frame) => frame,
            Err(error) => {
                set_error(&shared, error.to_string());
                notify_ready(&mut ready);
                return;
            }
        };
        let mut state = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.latest = Some(frame);
        state.error = None;
        drop(state);
        notify_ready(&mut ready);
    }
}

fn set_error(shared: &Mutex<Shared>, error: String) {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .error = Some(error);
}

fn notify_ready(ready: &mut Option<mpsc::SyncSender<()>>) {
    if let Some(sender) = ready.take() {
        let _ = sender.send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires an interactive Windows desktop with DXGI duplication support"]
    fn captures_first_monitor_frame() -> Result<(), Box<dyn std::error::Error>> {
        let device = list_screens()?
            .into_iter()
            .next()
            .ok_or_else(|| SourceError::Screen("no monitor found".into()))?;
        let format = VideoFormat::new(320, 180, 30, 1)?;
        let mut source = ScreenSource::open(device, format)?;
        let frame = source
            .read_frame()?
            .ok_or_else(|| SourceError::Screen("no first frame".into()))?;
        assert_eq!(frame.format(), format);
        assert_eq!(frame.pixels().len(), format.expected_rgba_bytes()?);
        Ok(())
    }
}
