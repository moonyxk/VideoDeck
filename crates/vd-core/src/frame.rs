use std::fmt;
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    Rgba8,
}

impl PixelFormat {
    pub const fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgba8 => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoFormat {
    width: u32,
    height: u32,
    fps_numerator: u32,
    fps_denominator: u32,
}

impl VideoFormat {
    pub const HD_1080P_60: Self = Self {
        width: 1920,
        height: 1080,
        fps_numerator: 60,
        fps_denominator: 1,
    };
    pub const PREVIEW_640X360_30: Self = Self {
        width: 640,
        height: 360,
        fps_numerator: 30,
        fps_denominator: 1,
    };

    pub fn new(
        width: u32,
        height: u32,
        fps_numerator: u32,
        fps_denominator: u32,
    ) -> Result<Self, FrameError> {
        if width == 0
            || height == 0
            || fps_numerator == 0
            || fps_denominator == 0
            || width.checked_mul(height).is_none()
        {
            return Err(FrameError::InvalidFormat);
        }
        Ok(Self {
            width,
            height,
            fps_numerator,
            fps_denominator,
        })
    }

    pub fn expected_rgba_bytes(self) -> Result<usize, FrameError> {
        let pixels = usize::try_from(self.width)
            .ok()
            .and_then(|width| {
                usize::try_from(self.height)
                    .ok()
                    .and_then(|height| width.checked_mul(height))
            })
            .ok_or(FrameError::InvalidFormat)?;
        pixels
            .checked_mul(PixelFormat::Rgba8.bytes_per_pixel())
            .ok_or(FrameError::InvalidFormat)
    }

    pub const fn frame_duration(self) -> Duration {
        Duration::from_nanos(
            (self.fps_denominator as u64 * 1_000_000_000) / self.fps_numerator as u64,
        )
    }

    pub const fn width(self) -> u32 {
        self.width
    }

    pub const fn height(self) -> u32 {
        self.height
    }

    pub const fn fps_numerator(self) -> u32 {
        self.fps_numerator
    }

    pub const fn fps_denominator(self) -> u32 {
        self.fps_denominator
    }
}

impl fmt::Display for VideoFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.fps_denominator == 1 {
            write!(
                formatter,
                "{}x{}@{}",
                self.width, self.height, self.fps_numerator
            )
        } else {
            write!(
                formatter,
                "{}x{}@{}/{}",
                self.width, self.height, self.fps_numerator, self.fps_denominator
            )
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    format: VideoFormat,
    timestamp: Duration,
    sequence: u64,
    pixels: Arc<[u8]>,
}

impl Frame {
    pub fn new(
        format: VideoFormat,
        timestamp: Duration,
        sequence: u64,
        pixels: impl Into<Arc<[u8]>>,
    ) -> Result<Self, FrameError> {
        let pixels = pixels.into();
        if pixels.len() != format.expected_rgba_bytes()? {
            return Err(FrameError::PixelLength {
                expected: format.expected_rgba_bytes()?,
                actual: pixels.len(),
            });
        }
        Ok(Self {
            format,
            timestamp,
            sequence,
            pixels,
        })
    }

    pub fn solid(
        format: VideoFormat,
        timestamp: Duration,
        sequence: u64,
        rgba: [u8; 4],
    ) -> Result<Self, FrameError> {
        let mut pixels = vec![0; format.expected_rgba_bytes()?];
        for pixel in pixels.as_chunks_mut::<4>().0 {
            *pixel = rgba;
        }
        Self::new(format, timestamp, sequence, pixels)
    }

    pub const fn format(&self) -> VideoFormat {
        self.format
    }

    pub const fn timestamp(&self) -> Duration {
        self.timestamp
    }

    pub const fn sequence(&self) -> u64 {
        self.sequence
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FrameError {
    #[error("video width, height and frame rate must be non-zero and fit in memory")]
    InvalidFormat,
    #[error("frame has {actual} RGBA bytes; expected {expected}")]
    PixelLength { expected: usize, actual: usize },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_dimensions_and_pixels() {
        assert_eq!(
            VideoFormat::new(0, 1080, 60, 1),
            Err(FrameError::InvalidFormat)
        );
        let format = VideoFormat::new(2, 1, 30, 1).expect("valid format");
        assert_eq!(
            Frame::new(format, Duration::ZERO, 0, vec![0; 7]),
            Err(FrameError::PixelLength {
                expected: 8,
                actual: 7,
            })
        );
    }

    #[test]
    fn solid_frame_has_requested_color_and_timing() {
        let format = VideoFormat::new(2, 2, 30, 1).expect("valid format");
        let frame = Frame::solid(format, Duration::from_millis(50), 7, [1, 2, 3, 255])
            .expect("valid frame");
        assert_eq!(frame.sequence(), 7);
        assert_eq!(frame.timestamp(), Duration::from_millis(50));
        assert_eq!(
            frame.pixels(),
            &[1, 2, 3, 255, 1, 2, 3, 255, 1, 2, 3, 255, 1, 2, 3, 255]
        );
    }
}
