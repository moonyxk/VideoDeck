use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStderr, ChildStdin, Command, Stdio};
use thiserror::Error;
use vd_core::{Frame, FrameError, VideoFormat};

pub trait VideoSink: Send {
    fn name(&self) -> &str;
    fn write_frame(&mut self, frame: &Frame) -> Result<(), OutputError>;
    fn finish(&mut self) -> Result<(), OutputError>;
}

#[derive(Debug, Error)]
pub enum OutputError {
    #[error("output is not available: {0}")]
    Unavailable(String),
    #[error("frame format does not match output format")]
    FormatMismatch,
    #[error("could not write video: {0}")]
    Write(#[from] std::io::Error),
    #[error("invalid frame: {0}")]
    Frame(#[from] FrameError),
    #[error("ffmpeg exited with an error: {0}")]
    Ffmpeg(String),
    #[error("output has already been closed")]
    Closed,
}

pub struct NullSink {
    name: String,
    format: VideoFormat,
    frames: u64,
}

impl NullSink {
    pub fn new(name: impl Into<String>, format: VideoFormat) -> Self {
        Self {
            name: name.into(),
            format,
            frames: 0,
        }
    }

    pub const fn frames(&self) -> u64 {
        self.frames
    }
}

impl VideoSink for NullSink {
    fn name(&self) -> &str {
        &self.name
    }

    fn write_frame(&mut self, frame: &Frame) -> Result<(), OutputError> {
        if frame.format() != self.format {
            return Err(OutputError::FormatMismatch);
        }
        self.frames = self.frames.saturating_add(1);
        Ok(())
    }

    fn finish(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

pub struct FfmpegRecorder {
    output: FfmpegPipe,
}

impl FfmpegRecorder {
    pub fn start(path: impl AsRef<Path>, format: VideoFormat) -> Result<Self, OutputError> {
        let executable = std::env::var_os("VIDEODECK_FFMPEG")
            .unwrap_or_else(|| std::ffi::OsString::from("ffmpeg"));
        Self::start_with_ffmpeg(executable, path, format)
    }

    pub fn start_with_ffmpeg(
        ffmpeg: impl AsRef<OsStr>,
        path: impl AsRef<Path>,
        format: VideoFormat,
    ) -> Result<Self, OutputError> {
        let path = path.as_ref();
        let size = format!("{}x{}", format.width(), format.height());
        let rate = format!("{}/{}", format.fps_numerator(), format.fps_denominator());
        let mut args = vec![
            "-v".to_owned(),
            "error".to_owned(),
            "-y".to_owned(),
            "-f".to_owned(),
            "rawvideo".to_owned(),
            "-pix_fmt".to_owned(),
            "rgba".to_owned(),
            "-s".to_owned(),
            size,
            "-r".to_owned(),
            rate,
            "-i".to_owned(),
            "pipe:0".to_owned(),
            "-an".to_owned(),
            "-c:v".to_owned(),
            "libx264".to_owned(),
            "-preset".to_owned(),
            "veryfast".to_owned(),
            "-pix_fmt".to_owned(),
            "yuv420p".to_owned(),
        ];
        args.push(path.as_os_str().to_string_lossy().into_owned());
        Ok(Self {
            output: FfmpegPipe::spawn(
                ffmpeg,
                &args,
                format,
                format!("recording {}", path.display()),
            )?,
        })
    }
}

impl VideoSink for FfmpegRecorder {
    fn name(&self) -> &str {
        self.output.name()
    }

    fn write_frame(&mut self, frame: &Frame) -> Result<(), OutputError> {
        self.output.write_frame(frame)
    }

    fn finish(&mut self) -> Result<(), OutputError> {
        self.output.finish()
    }
}

#[cfg(target_os = "linux")]
pub struct V4l2LoopbackSink {
    output: FfmpegPipe,
}

#[cfg(target_os = "linux")]
impl V4l2LoopbackSink {
    pub fn start(device: impl AsRef<Path>, format: VideoFormat) -> Result<Self, OutputError> {
        let executable = std::env::var_os("VIDEODECK_FFMPEG")
            .unwrap_or_else(|| std::ffi::OsString::from("ffmpeg"));
        Self::start_with_ffmpeg(executable, device, format)
    }

    pub fn start_with_ffmpeg(
        ffmpeg: impl AsRef<OsStr>,
        device: impl AsRef<Path>,
        format: VideoFormat,
    ) -> Result<Self, OutputError> {
        let device = device.as_ref();
        let size = format!("{}x{}", format.width(), format.height());
        let rate = format!("{}/{}", format.fps_numerator(), format.fps_denominator());
        let mut args = vec![
            "-v".to_owned(),
            "error".to_owned(),
            "-f".to_owned(),
            "rawvideo".to_owned(),
            "-pix_fmt".to_owned(),
            "rgba".to_owned(),
            "-s".to_owned(),
            size,
            "-r".to_owned(),
            rate,
            "-i".to_owned(),
            "pipe:0".to_owned(),
            "-an".to_owned(),
            "-vf".to_owned(),
            "format=yuyv422".to_owned(),
            "-f".to_owned(),
            "v4l2".to_owned(),
        ];
        args.push(device.as_os_str().to_string_lossy().into_owned());
        Ok(Self {
            output: FfmpegPipe::spawn(
                ffmpeg,
                &args,
                format,
                format!("v4l2loopback {}", device.display()),
            )?,
        })
    }
}

#[cfg(target_os = "linux")]
impl VideoSink for V4l2LoopbackSink {
    fn name(&self) -> &str {
        self.output.name()
    }

    fn write_frame(&mut self, frame: &Frame) -> Result<(), OutputError> {
        self.output.write_frame(frame)
    }

    fn finish(&mut self) -> Result<(), OutputError> {
        self.output.finish()
    }
}

struct FfmpegPipe {
    name: String,
    format: VideoFormat,
    child: Child,
    stdin: Option<ChildStdin>,
    stderr: ChildStderr,
    finished: bool,
}

impl FfmpegPipe {
    fn spawn(
        executable: impl AsRef<OsStr>,
        args: &[String],
        format: VideoFormat,
        name: String,
    ) -> Result<Self, OutputError> {
        let executable = executable.as_ref();
        let mut child = Command::new(executable)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| {
                OutputError::Unavailable(format!("could not start ffmpeg for {name}: {error}"))
            })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| OutputError::Unavailable("ffmpeg stdin is unavailable".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| OutputError::Unavailable("ffmpeg stderr is unavailable".into()))?;
        Ok(Self {
            name,
            format,
            child,
            stdin: Some(stdin),
            stderr,
            finished: false,
        })
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn write_frame(&mut self, frame: &Frame) -> Result<(), OutputError> {
        if frame.format() != self.format {
            return Err(OutputError::FormatMismatch);
        }
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(OutputError::Closed);
        };
        stdin.write_all(frame.pixels())?;
        Ok(())
    }

    fn finish(&mut self) -> Result<(), OutputError> {
        if self.finished {
            return Err(OutputError::Closed);
        }
        self.stdin.take();
        let status = self.child.wait()?;
        self.finished = true;
        let mut message = String::new();
        self.stderr.read_to_string(&mut message)?;
        if !status.success() {
            return Err(OutputError::Ffmpeg(message.trim().to_owned()));
        }
        Ok(())
    }
}

impl Drop for FfmpegPipe {
    fn drop(&mut self) {
        if !self.finished {
            self.stdin.take();
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_sink_counts_frames_and_validates_format() -> Result<(), OutputError> {
        let format = VideoFormat::new(2, 2, 30, 1).map_err(OutputError::Frame)?;
        let other = VideoFormat::new(1, 1, 30, 1).map_err(OutputError::Frame)?;
        let frame = Frame::solid(format, std::time::Duration::ZERO, 0, [0, 0, 0, 255])
            .map_err(OutputError::Frame)?;
        let invalid = Frame::solid(other, std::time::Duration::ZERO, 0, [0, 0, 0, 255])
            .map_err(OutputError::Frame)?;
        let mut sink = NullSink::new("test", format);
        sink.write_frame(&frame)?;
        assert_eq!(sink.frames(), 1);
        assert!(matches!(
            sink.write_frame(&invalid),
            Err(OutputError::FormatMismatch)
        ));
        Ok(())
    }

    #[test]
    fn missing_ffmpeg_is_an_explicit_error() {
        let format = VideoFormat::new(2, 2, 1, 1).expect("valid format");
        let result = FfmpegRecorder::start_with_ffmpeg(
            "videodeck-ffmpeg-that-does-not-exist",
            "out.mp4",
            format,
        );
        assert!(matches!(result, Err(OutputError::Unavailable(_))));
    }

    #[test]
    #[ignore = "requires local ffmpeg and ffprobe binaries"]
    fn ffmpeg_recording_smoke_test() -> Result<(), Box<dyn std::error::Error>> {
        let path =
            std::env::temp_dir().join(format!("videodeck-recording-{}.mkv", std::process::id()));
        let format = VideoFormat::new(16, 16, 30, 1)?;
        let mut recorder = FfmpegRecorder::start(&path, format)?;
        for sequence in 0..30 {
            let frame = Frame::solid(
                format,
                std::time::Duration::from_millis(sequence * 33),
                sequence,
                [20, 80, 160, 255],
            )?;
            recorder.write_frame(&frame)?;
        }
        recorder.finish()?;

        let probe = std::process::Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height",
                "-of",
                "csv=p=0:s=x",
            ])
            .arg(&path)
            .output()?;
        let dimensions = String::from_utf8(probe.stdout)?;
        assert!(probe.status.success(), "ffprobe failed");
        assert_eq!(dimensions.trim(), "16x16");
        std::fs::remove_file(path)?;
        Ok(())
    }
}
