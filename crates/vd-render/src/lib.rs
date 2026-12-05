use rayon::prelude::*;
use thiserror::Error;
use vd_core::{Composition, Frame, FrameError, TransitionKind, WipeDirection};

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("transition sources must use the same video format")]
    FormatMismatch,
    #[error("invalid composition progress")]
    InvalidProgress,
    #[error("invalid frame: {0}")]
    Frame(#[from] FrameError),
}

/// Deterministic CPU compositor used as reference implementation and fallback.
pub struct SoftwareCompositor;

impl SoftwareCompositor {
    pub fn render(
        source: &Frame,
        target: &Frame,
        composition: Composition,
    ) -> Result<Frame, RenderError> {
        if source.format() != target.format() {
            return Err(RenderError::FormatMismatch);
        }
        if !composition.progress.is_finite() || !(0.0..=1.0).contains(&composition.progress) {
            return Err(RenderError::InvalidProgress);
        }
        if composition.progress == 0.0 {
            return Ok(source.clone());
        }
        if composition.progress == 1.0 {
            return Ok(target.clone());
        }

        let format = source.format();
        let mut pixels = Vec::with_capacity(format.expected_rgba_bytes()?);
        match composition.kind {
            TransitionKind::Mix => {
                blend_pixels(
                    &mut pixels,
                    source.pixels(),
                    target.pixels(),
                    composition.progress,
                );
            }
            TransitionKind::Dip => {
                let black = [0, 0, 0, 255];
                if composition.progress <= 0.5 {
                    blend_pixels_with_color(
                        &mut pixels,
                        source.pixels(),
                        black,
                        composition.progress * 2.0,
                    );
                } else {
                    blend_color_with_pixels(
                        &mut pixels,
                        black,
                        target.pixels(),
                        (composition.progress - 0.5) * 2.0,
                    );
                }
            }
            TransitionKind::Wipe(direction) => {
                wipe_pixels(
                    &mut pixels,
                    source.pixels(),
                    target.pixels(),
                    format.width() as usize,
                    composition.progress,
                    direction,
                );
            }
        }
        Ok(Frame::new(
            format,
            source.timestamp().max(target.timestamp()),
            source.sequence().max(target.sequence()),
            pixels,
        )?)
    }
}

fn blend_pixels(output: &mut Vec<u8>, source: &[u8], target: &[u8], amount: f32) {
    output.resize(source.len(), 0);
    output
        .par_chunks_exact_mut(4)
        .zip(source.par_chunks_exact(4))
        .zip(target.par_chunks_exact(4))
        .for_each(|((output, source), target)| {
            for ((output, source), target) in output.iter_mut().zip(source).zip(target) {
                *output = blend_channel(*source, *target, amount);
            }
        });
}

fn blend_pixels_with_color(output: &mut Vec<u8>, source: &[u8], color: [u8; 4], amount: f32) {
    output.resize(source.len(), 0);
    output
        .par_chunks_exact_mut(4)
        .zip(source.par_chunks_exact(4))
        .for_each(|(output, source)| {
            for (index, (output, source)) in output.iter_mut().zip(source).enumerate() {
                *output = blend_channel(*source, color[index], amount);
            }
        });
}

fn blend_color_with_pixels(output: &mut Vec<u8>, color: [u8; 4], target: &[u8], amount: f32) {
    output.resize(target.len(), 0);
    output
        .par_chunks_exact_mut(4)
        .zip(target.par_chunks_exact(4))
        .for_each(|(output, target)| {
            for (index, (output, target)) in output.iter_mut().zip(target).enumerate() {
                *output = blend_channel(color[index], *target, amount);
            }
        });
}

fn blend_channel(source: u8, target: u8, amount: f32) -> u8 {
    (f32::from(source) + (f32::from(target) - f32::from(source)) * amount).round() as u8
}

fn wipe_pixels(
    output: &mut Vec<u8>,
    source: &[u8],
    target: &[u8],
    width: usize,
    progress: f32,
    direction: WipeDirection,
) {
    let height = source.len() / 4 / width;
    output.resize(source.len(), 0);
    output
        .par_chunks_exact_mut(width * 4)
        .zip(source.par_chunks_exact(width * 4))
        .zip(target.par_chunks_exact(width * 4))
        .enumerate()
        .for_each(|(y, ((output, source), target))| {
            for x in 0..width {
                let in_target = match direction {
                    WipeDirection::LeftToRight => (x + 1) as f32 / width as f32 <= progress,
                    WipeDirection::RightToLeft => (width - x) as f32 / width as f32 <= progress,
                    WipeDirection::TopToBottom => (y + 1) as f32 / height as f32 <= progress,
                    WipeDirection::BottomToTop => (height - y) as f32 / height as f32 <= progress,
                };
                let offset = x * 4;
                output[offset..offset + 4].copy_from_slice(if in_target {
                    &target[offset..offset + 4]
                } else {
                    &source[offset..offset + 4]
                });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use vd_core::{VideoFormat, WipeDirection};

    fn frame(width: u32, height: u32, color: [u8; 4]) -> Frame {
        let format = VideoFormat::new(width, height, 1, 1).expect("valid format");
        Frame::solid(format, Duration::ZERO, 0, color).expect("valid frame")
    }

    fn composition(progress: f32, kind: TransitionKind) -> Composition {
        Composition {
            source: 1,
            target: 2,
            progress,
            kind,
        }
    }

    #[test]
    fn mix_blends_rgba() -> Result<(), RenderError> {
        let source = frame(1, 1, [0, 100, 200, 255]);
        let target = frame(1, 1, [200, 0, 100, 255]);
        let output =
            SoftwareCompositor::render(&source, &target, composition(0.5, TransitionKind::Mix))?;
        assert_eq!(output.pixels(), &[100, 50, 150, 255]);
        Ok(())
    }

    #[test]
    fn dip_passes_through_black() -> Result<(), RenderError> {
        let source = frame(1, 1, [200, 200, 200, 255]);
        let target = frame(1, 1, [100, 100, 100, 255]);
        let midpoint =
            SoftwareCompositor::render(&source, &target, composition(0.5, TransitionKind::Dip))?;
        assert_eq!(midpoint.pixels(), &[0, 0, 0, 255]);
        Ok(())
    }

    #[test]
    fn wipe_respects_direction() -> Result<(), RenderError> {
        let source = frame(2, 1, [10, 10, 10, 255]);
        let target = frame(2, 1, [90, 90, 90, 255]);
        let output = SoftwareCompositor::render(
            &source,
            &target,
            composition(0.5, TransitionKind::Wipe(WipeDirection::RightToLeft)),
        )?;
        assert_eq!(output.pixels(), &[10, 10, 10, 255, 90, 90, 90, 255]);
        Ok(())
    }

    #[test]
    fn rejects_mismatched_frames_and_progress() {
        let source = frame(1, 1, [0, 0, 0, 255]);
        let target = frame(2, 1, [0, 0, 0, 255]);
        assert!(matches!(
            SoftwareCompositor::render(&source, &target, composition(0.5, TransitionKind::Mix)),
            Err(RenderError::FormatMismatch)
        ));
        assert!(matches!(
            SoftwareCompositor::render(
                &source,
                &source,
                composition(f32::NAN, TransitionKind::Mix)
            ),
            Err(RenderError::InvalidProgress)
        ));
    }

    #[test]
    #[ignore = "performance probe; run with --release for meaningful numbers"]
    fn measures_full_hd_mix_throughput() -> Result<(), RenderError> {
        let format = VideoFormat::new(1920, 1080, 60, 1).map_err(RenderError::Frame)?;
        let source = Frame::solid(format, Duration::ZERO, 0, [20, 40, 80, 255])?;
        let target = Frame::solid(format, Duration::ZERO, 1, [180, 140, 40, 255])?;
        let started = std::time::Instant::now();
        for index in 0..60 {
            let progress = index as f32 / 60.0;
            let output = SoftwareCompositor::render(
                &source,
                &target,
                composition(progress, TransitionKind::Mix),
            )?;
            std::hint::black_box(output);
        }
        let elapsed = started.elapsed();
        eprintln!(
            "CPU compositor: 60 Full-HD mixes in {:.3}s ({:.1} fps)",
            elapsed.as_secs_f64(),
            60.0 / elapsed.as_secs_f64()
        );
        Ok(())
    }
}
