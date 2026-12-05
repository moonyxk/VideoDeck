use image::DynamicImage;
use nokhwa::pixel_format::RgbAFormat;
use nokhwa::utils::{
    ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType,
    Resolution,
};
use nokhwa::{query, Camera};
use std::ffi::OsStr;
use std::io::Read;
use std::path::Path;
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use vd_core::{Frame, FrameError, VideoFormat};

#[cfg(feature = "ndi")]
mod ndi;
#[cfg(feature = "ndi")]
pub use ndi::{list_ndi_sources, NdiDevice, NdiSource};
mod pump;
pub use pump::SourcePump;

#[cfg(all(feature = "screen", target_os = "windows"))]
mod screen_windows;
#[cfg(all(feature = "screen", target_os = "windows"))]
pub use screen_windows::{list_screens, ScreenDevice, ScreenSource};

pub trait VideoSource: Send {
    fn name(&self) -> &str;
    fn format(&self) -> VideoFormat;

    /// Returns the next frame. `None` means a finite source ended or a live source has no new frame.
    fn read_frame(&mut self) -> Result<Option<Frame>, SourceError>;
}

#[derive(Debug, Error)]
pub enum SourceError {
    #[error("input is not available: {0}")]
    Unavailable(String),
    #[error("could not decode '{path}': {message}")]
    Decode {
        path: String,
        #[source]
        message: image::ImageError,
    },
    #[error("could not read raw video: {0}")]
    Read(#[from] std::io::Error),
    #[error("invalid frame: {0}")]
    Frame(#[from] FrameError),
    #[error("ffmpeg ended without a valid frame: {0}")]
    Ffmpeg(String),
    #[error("camera capture failed: {0}")]
    Camera(String),
    #[error("NDI input failed: {0}")]
    Ndi(String),
    #[error("screen capture failed: {0}")]
    Screen(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestPattern {
    ColorBars,
    Solid([u8; 4]),
}

pub struct TestPatternSource {
    name: String,
    format: VideoFormat,
    pixels: Arc<[u8]>,
    sequence: u64,
}

impl TestPatternSource {
    pub fn new(
        name: impl Into<String>,
        format: VideoFormat,
        pattern: TestPattern,
    ) -> Result<Self, SourceError> {
        let pixel_count = format.expected_rgba_bytes()? / 4;
        let mut pixels = vec![0; format.expected_rgba_bytes()?];
        match pattern {
            TestPattern::ColorBars => paint_color_bars(&mut pixels, format.width(), pixel_count),
            TestPattern::Solid(rgba) => {
                for pixel in pixels.as_chunks_mut::<4>().0 {
                    *pixel = rgba;
                }
            }
        }
        Ok(Self {
            name: name.into(),
            format,
            pixels: pixels.into(),
            sequence: 0,
        })
    }
}

impl VideoSource for TestPatternSource {
    fn name(&self) -> &str {
        &self.name
    }

    fn format(&self) -> VideoFormat {
        self.format
    }

    fn read_frame(&mut self) -> Result<Option<Frame>, SourceError> {
        next_generated_frame(self.format, &mut self.sequence, Arc::clone(&self.pixels))
    }
}

fn next_generated_frame(
    format: VideoFormat,
    sequence: &mut u64,
    pixels: Arc<[u8]>,
) -> Result<Option<Frame>, SourceError> {
    let current = *sequence;
    *sequence = sequence.saturating_add(1);
    Ok(Some(Frame::new(
        format,
        timestamp_for(format, current),
        current,
        pixels,
    )?))
}

fn timestamp_for(format: VideoFormat, sequence: u64) -> Duration {
    sequence
        .checked_mul(format.frame_duration().as_nanos() as u64)
        .map_or(Duration::MAX, Duration::from_nanos)
}

fn paint_color_bars(pixels: &mut [u8], width: u32, pixel_count: usize) {
    const BARS: [[u8; 4]; 7] = [
        [192, 192, 192, 255],
        [192, 192, 0, 255],
        [0, 192, 192, 255],
        [0, 192, 0, 255],
        [192, 0, 192, 255],
        [192, 0, 0, 255],
        [0, 0, 192, 255],
    ];
    let width = width as usize;
    for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = index % width;
        let y = index / width;
        let split = (x * BARS.len()) / width;
        let lower = y >= pixel_count / width * 2 / 3;
        if lower {
            let luminance = u8::try_from(48 + split * 30).expect("seven bars fit in luminance");
            *pixel = [luminance, luminance, luminance, 255];
        } else {
            *pixel = BARS[split];
        }
    }
}

pub struct StillImageSource {
    name: String,
    format: VideoFormat,
    pixels: Arc<[u8]>,
    sequence: u64,
}

impl StillImageSource {
    pub fn from_path(path: impl AsRef<Path>, format: VideoFormat) -> Result<Self, SourceError> {
        let path = path.as_ref();
        let image = image::open(path).map_err(|message| SourceError::Decode {
            path: path.display().to_string(),
            message,
        })?;
        Self::from_image(path.display().to_string(), image, format)
    }

    pub fn from_image(
        name: impl Into<String>,
        image: DynamicImage,
        format: VideoFormat,
    ) -> Result<Self, SourceError> {
        let image = image
            .resize_exact(
                format.width(),
                format.height(),
                image::imageops::FilterType::Triangle,
            )
            .into_rgba8();
        let pixels: Arc<[u8]> = image.into_raw().into();
        Ok(Self {
            name: name.into(),
            format,
            pixels,
            sequence: 0,
        })
    }
}

impl VideoSource for StillImageSource {
    fn name(&self) -> &str {
        &self.name
    }

    fn format(&self) -> VideoFormat {
        self.format
    }

    fn read_frame(&mut self) -> Result<Option<Frame>, SourceError> {
        next_generated_frame(self.format, &mut self.sequence, Arc::clone(&self.pixels))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraDevice {
    pub id: String,
    pub name: String,
    index: CameraIndex,
}

pub fn list_cameras() -> Result<Vec<CameraDevice>, SourceError> {
    query(ApiBackend::Auto)
        .map(|devices| {
            devices
                .into_iter()
                .map(|device| CameraDevice {
                    id: device.index().as_string(),
                    name: device.human_name(),
                    index: device.index().clone(),
                })
                .collect()
        })
        .map_err(|error| SourceError::Camera(error.to_string()))
}

pub struct CameraSource {
    name: String,
    format: VideoFormat,
    camera: Camera,
    sequence: u64,
}

impl CameraSource {
    pub fn open(device: CameraDevice, format: VideoFormat) -> Result<Self, SourceError> {
        let fps = format
            .fps_numerator()
            .checked_div(format.fps_denominator())
            .ok_or_else(|| SourceError::Unavailable("camera frame rate is invalid".into()))?;
        if fps == 0 {
            return Err(SourceError::Unavailable(
                "camera frame rate must be at least 1".into(),
            ));
        }

        let mut last_error = None;
        let mut camera = None;
        for frame_format in [
            FrameFormat::NV12,
            FrameFormat::YUYV,
            FrameFormat::MJPEG,
            FrameFormat::RAWRGB,
            FrameFormat::RAWBGR,
        ] {
            let request = RequestedFormat::new::<RgbAFormat>(RequestedFormatType::Closest(
                CameraFormat::new(
                    Resolution::new(format.width(), format.height()),
                    frame_format,
                    fps,
                ),
            ));
            match Camera::with_backend(device.index.clone(), request, ApiBackend::Auto) {
                Ok(candidate) => {
                    camera = Some(candidate);
                    break;
                }
                Err(error) => last_error = Some(error.to_string()),
            }
        }
        let mut camera = camera.ok_or_else(|| {
            SourceError::Camera(format!(
                "{}: {}",
                device.name,
                last_error.unwrap_or_else(|| "no compatible frame format".into())
            ))
        })?;
        camera
            .open_stream()
            .map_err(|error| SourceError::Camera(error.to_string()))?;
        Ok(Self {
            name: device.name,
            format,
            camera,
            sequence: 0,
        })
    }
}

impl VideoSource for CameraSource {
    fn name(&self) -> &str {
        &self.name
    }

    fn format(&self) -> VideoFormat {
        self.format
    }

    fn read_frame(&mut self) -> Result<Option<Frame>, SourceError> {
        let buffer = self
            .camera
            .frame()
            .map_err(|error| SourceError::Camera(error.to_string()))?;
        let timestamp = buffer
            .capture_timestamp()
            .unwrap_or_else(|| timestamp_for(self.format, self.sequence));
        let image = buffer
            .decode_image::<RgbAFormat>()
            .map_err(|error| SourceError::Camera(error.to_string()))?;
        let image =
            if image.width() == self.format.width() && image.height() == self.format.height() {
                image
            } else {
                image::DynamicImage::ImageRgba8(image)
                    .resize_exact(
                        self.format.width(),
                        self.format.height(),
                        image::imageops::FilterType::Triangle,
                    )
                    .into_rgba8()
            };
        let sequence = self.sequence;
        self.sequence = self.sequence.saturating_add(1);
        Ok(Some(Frame::new(
            self.format,
            timestamp,
            sequence,
            image.into_raw(),
        )?))
    }
}

pub struct FfmpegSource {
    name: String,
    format: VideoFormat,
    child: Child,
    stdout: ChildStdout,
    stderr: ChildStderr,
    sequence: u64,
    finished: bool,
}

impl FfmpegSource {
    pub fn open(path: impl AsRef<Path>, format: VideoFormat) -> Result<Self, SourceError> {
        let executable = std::env::var_os("VIDEODECK_FFMPEG")
            .unwrap_or_else(|| std::ffi::OsString::from("ffmpeg"));
        Self::open_with_ffmpeg(executable, path, format)
    }

    pub fn open_with_ffmpeg(
        ffmpeg: impl AsRef<OsStr>,
        path: impl AsRef<Path>,
        format: VideoFormat,
    ) -> Result<Self, SourceError> {
        let path = path.as_ref();
        let fps = format!("{}/{}", format.fps_numerator(), format.fps_denominator());
        let scale = format!(
            "scale={}x{}:force_original_aspect_ratio=decrease,pad={}x{}:(ow-iw)/2:(oh-ih)/2",
            format.width(),
            format.height(),
            format.width(),
            format.height()
        );
        let mut child = Command::new(ffmpeg)
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(path)
            .args(["-an", "-vf", &scale, "-r", &fps])
            .args(["-pix_fmt", "rgba", "-f", "rawvideo", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| {
                SourceError::Unavailable(format!(
                    "ffmpeg could not be started for '{}': {error}",
                    path.display()
                ))
            })?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| SourceError::Unavailable("ffmpeg stdout is unavailable".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| SourceError::Unavailable("ffmpeg stderr is unavailable".into()))?;
        Ok(Self {
            name: path.display().to_string(),
            format,
            child,
            stdout,
            stderr,
            sequence: 0,
            finished: false,
        })
    }
}

impl VideoSource for FfmpegSource {
    fn name(&self) -> &str {
        &self.name
    }

    fn format(&self) -> VideoFormat {
        self.format
    }

    fn read_frame(&mut self) -> Result<Option<Frame>, SourceError> {
        if self.finished {
            return Ok(None);
        }
        let frame_len = self.format.expected_rgba_bytes()?;
        let mut pixels = vec![0; frame_len];
        let mut filled = 0;
        while filled < frame_len {
            match self.stdout.read(&mut pixels[filled..]) {
                Ok(0) => break,
                Ok(read) => filled += read,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(SourceError::Read(error)),
            }
        }
        if filled == 0 {
            self.finished = true;
            let status = self.child.wait()?;
            if !status.success() {
                let mut message = String::new();
                self.stderr.read_to_string(&mut message)?;
                return Err(SourceError::Ffmpeg(message.trim().to_owned()));
            }
            return Ok(None);
        }
        if filled < frame_len {
            self.finished = true;
            let status = self.child.wait()?;
            let mut message = String::new();
            self.stderr.read_to_string(&mut message)?;
            return Err(SourceError::Ffmpeg(format!(
                "{} (exit: {}, received {filled}/{frame_len} bytes)",
                message.trim(),
                status
                    .code()
                    .map_or_else(|| "signal".into(), |code| code.to_string())
            )));
        }
        let sequence = self.sequence;
        self.sequence = self.sequence.saturating_add(1);
        Ok(Some(Frame::new(
            self.format,
            timestamp_for(self.format, sequence),
            sequence,
            pixels,
        )?))
    }
}

impl Drop for FfmpegSource {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

pub fn open_file(
    path: impl AsRef<Path>,
    format: VideoFormat,
) -> Result<Box<dyn VideoSource>, SourceError> {
    let path = path.as_ref();
    match path
        .extension()
        .and_then(OsStr::to_str)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff") => {
            Ok(Box::new(StillImageSource::from_path(path, format)?))
        }
        _ => Ok(Box::new(FfmpegSource::open(path, format)?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    #[test]
    fn color_bar_source_generates_sequenced_frames() -> Result<(), SourceError> {
        let format = VideoFormat::new(70, 30, 30, 1).expect("valid format");
        let mut source = TestPatternSource::new("bars", format, TestPattern::ColorBars)?;
        let first = source.read_frame()?.expect("continuous source");
        let second = source.read_frame()?.expect("continuous source");
        assert_eq!(first.sequence(), 0);
        assert_eq!(second.sequence(), 1);
        assert_eq!(second.timestamp(), format.frame_duration());
        assert_eq!(first.pixels().len(), format.expected_rgba_bytes()?);
        assert_ne!(&first.pixels()[0..4], &first.pixels()[44..48]);
        Ok(())
    }

    #[test]
    fn still_image_repeats_decoded_pixels() -> Result<(), SourceError> {
        let image = DynamicImage::ImageRgba8(ImageBuffer::from_pixel(2, 1, Rgba([4, 8, 12, 255])));
        let format = VideoFormat::new(2, 1, 25, 1).expect("valid format");
        let mut source = StillImageSource::from_image("image", image, format)?;
        assert_eq!(
            source.read_frame()?.expect("frame").pixels()[0..4],
            [4, 8, 12, 255]
        );
        assert_eq!(source.read_frame()?.expect("frame").sequence(), 1);
        Ok(())
    }

    #[test]
    fn missing_ffmpeg_is_an_explicit_error() {
        let format = VideoFormat::new(2, 2, 1, 1).expect("valid format");
        let result =
            FfmpegSource::open_with_ffmpeg("videodeck-ffmpeg-that-does-not-exist", "x.mp4", format);
        assert!(matches!(result, Err(SourceError::Unavailable(_))));
    }

    #[test]
    #[ignore = "requires an attached UVC camera or capture card"]
    fn captures_first_camera_frame() -> Result<(), Box<dyn std::error::Error>> {
        let device = list_cameras()?
            .into_iter()
            .next()
            .ok_or_else(|| SourceError::Unavailable("no camera found".into()))?;
        let format = VideoFormat::new(320, 180, 30, 1)?;
        let mut source = CameraSource::open(device, format)?;
        let frame = source
            .read_frame()?
            .ok_or_else(|| SourceError::Unavailable("camera delivered no frame".into()))?;
        assert_eq!(frame.format(), format);
        assert_eq!(frame.pixels().len(), format.expected_rgba_bytes()?);
        Ok(())
    }
}
