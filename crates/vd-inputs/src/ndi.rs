use crate::{SourceError, VideoSource};
use grafton_ndi::{
    Finder, FinderOptions, Ndi, PixelFormat, Receiver, ReceiverBandwidth, ReceiverColorFormat,
    ReceiverOptions, Source,
};
use std::time::Duration;
use vd_core::{Frame, VideoFormat};

#[derive(Clone)]
pub struct NdiDevice {
    pub id: String,
    pub name: String,
    source: Source,
}

pub fn list_ndi_sources(discovery: Duration) -> Result<Vec<NdiDevice>, SourceError> {
    let ndi = Ndi::new().map_err(|error| SourceError::Ndi(error.to_string()))?;
    let finder = Finder::new(&ndi, &FinderOptions::new())
        .map_err(|error| SourceError::Ndi(error.to_string()))?;
    finder
        .find_sources(discovery)
        .map(|sources| {
            sources
                .into_iter()
                .map(|source| NdiDevice {
                    id: source
                        .address()
                        .map(|address| address.as_str().to_owned())
                        .unwrap_or_else(|| source.name().to_owned()),
                    name: source.name().to_owned(),
                    source,
                })
                .collect()
        })
        .map_err(|error| SourceError::Ndi(error.to_string()))
}

pub struct NdiSource {
    name: String,
    format: VideoFormat,
    _ndi: Ndi,
    receiver: Receiver,
    sequence: u64,
}

impl NdiSource {
    pub fn open(device: NdiDevice, format: VideoFormat) -> Result<Self, SourceError> {
        let ndi = Ndi::new().map_err(|error| SourceError::Ndi(error.to_string()))?;
        let options = ReceiverOptions::new(device.source)
            .color_format(ReceiverColorFormat::RgbxRgba)
            .bandwidth(ReceiverBandwidth::Highest)
            .name("VideoDeck");
        let receiver =
            Receiver::new(&ndi, &options).map_err(|error| SourceError::Ndi(error.to_string()))?;
        Ok(Self {
            name: device.name,
            format,
            _ndi: ndi,
            receiver,
            sequence: 0,
        })
    }
}

impl VideoSource for NdiSource {
    fn name(&self) -> &str {
        &self.name
    }

    fn format(&self) -> VideoFormat {
        self.format
    }

    fn read_frame(&mut self) -> Result<Option<Frame>, SourceError> {
        let Some(frame) = self
            .receiver
            .capture_video_ref(Duration::from_millis(100))
            .map_err(|error| SourceError::Ndi(error.to_string()))?
        else {
            return Ok(None);
        };
        let width = frame.width();
        let height = frame.height();
        let pixel_format = frame.pixel_format();
        let mut pixels = frame.to_owned().into_data();
        match pixel_format {
            PixelFormat::Rgbx => {
                for pixel in pixels.as_chunks_mut::<4>().0 {
                    pixel[3] = 255;
                }
            }
            PixelFormat::Rgba => {}
            PixelFormat::Bgrx | PixelFormat::Bgra => {
                for pixel in pixels.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                    if pixel_format == PixelFormat::Bgrx {
                        pixel[3] = 255;
                    }
                }
            }
            other => {
                return Err(SourceError::Ndi(format!(
                    "runtime delivered unexpected pixel format {other:?}"
                )));
            }
        }
        if width != self.format.width() || height != self.format.height() {
            let image = image::RgbaImage::from_raw(width, height, pixels)
                .ok_or_else(|| SourceError::Ndi("NDI frame dimensions do not match data".into()))?;
            pixels = image::DynamicImage::ImageRgba8(image)
                .resize_exact(
                    self.format.width(),
                    self.format.height(),
                    image::imageops::FilterType::Triangle,
                )
                .into_rgba8()
                .into_raw();
        }
        let sequence = self.sequence;
        self.sequence = self.sequence.saturating_add(1);
        Ok(Some(Frame::new(
            self.format,
            crate::timestamp_for(self.format, sequence),
            sequence,
            pixels,
        )?))
    }
}
