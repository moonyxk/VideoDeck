use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use elgato_streamdeck::info::Kind;
use elgato_streamdeck::{list_devices, refresh_device_list, StreamDeck, StreamDeckInput};
use hidapi::HidApi;
use image::{DynamicImage, Rgba, RgbaImage};
use std::time::{Duration, Instant};
use thiserror::Error;
use vd_core::{InputId, Mixer, TransitionKind};

const REFRESH_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeckAction {
    SelectPreview(InputId),
    Cut,
    Auto,
    SetTransition(TransitionKind),
}

#[derive(Debug, Error)]
pub enum DeckError {
    #[error("Stream Deck HID discovery failed: {0}")]
    Hid(#[from] hidapi::HidError),
    #[error("Stream Deck operation failed: {0}")]
    Hardware(#[from] elgato_streamdeck::StreamDeckError),
    #[error("Stream Deck key {key} is outside {count} keys")]
    InvalidKey { key: u8, count: u8 },
    #[error("Stream Deck image is {actual:?}, but the device expects {expected:?}")]
    InvalidImageSize {
        expected: (u32, u32),
        actual: (u32, u32),
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckStatus {
    pub serial: String,
    pub name: String,
    pub key_count: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Feedback {
    program: InputId,
    preview: InputId,
    transition: TransitionKind,
}

impl From<&Mixer> for Feedback {
    fn from(mixer: &Mixer) -> Self {
        Self {
            program: mixer.program(),
            preview: mixer.preview(),
            transition: mixer.transition_kind(),
        }
    }
}

struct PhysicalDeck {
    serial: String,
    name: String,
    kind: Kind,
    key_count: u8,
    device: StreamDeck,
    button_states: Vec<bool>,
}

impl PhysicalDeck {
    fn connect(hid: &HidApi, kind: Kind, serial: String) -> Result<Self, DeckError> {
        let device = StreamDeck::connect(hid, kind, &serial)?;
        let name = device.product()?;
        Ok(Self {
            serial,
            name,
            kind,
            key_count: kind.key_count(),
            device,
            button_states: Vec::new(),
        })
    }
}

pub struct DeckManager {
    hid: Option<HidApi>,
    physical: Option<PhysicalDeck>,
    last_refresh: Instant,
    feedback: Option<Feedback>,
    last_error: Option<String>,
}

impl DeckManager {
    pub fn new() -> Self {
        let (hid, last_error) = match HidApi::new() {
            Ok(hid) => (Some(hid), None),
            Err(error) => (None, Some(error.to_string())),
        };
        Self {
            hid,
            physical: None,
            last_refresh: Instant::now() - REFRESH_INTERVAL,
            feedback: None,
            last_error,
        }
    }

    pub fn status(&self) -> Option<DeckStatus> {
        self.physical.as_ref().map(|deck| DeckStatus {
            serial: deck.serial.clone(),
            name: deck.name.clone(),
            key_count: deck.key_count,
        })
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn poll(&mut self, mixer: &Mixer) -> Vec<DeckAction> {
        if self.last_refresh.elapsed() >= REFRESH_INTERVAL {
            self.refresh();
        }
        self.sync_feedback(mixer);

        let Some(deck) = self.physical.as_mut() else {
            return Vec::new();
        };
        let input = match deck.device.read_input(Some(Duration::ZERO)) {
            Ok(input) => input,
            Err(error) => {
                self.last_error = Some(error.to_string());
                self.physical = None;
                self.feedback = None;
                return Vec::new();
            }
        };
        match input {
            StreamDeckInput::ButtonStateChange(states) => {
                let mut actions = Vec::new();
                for (index, pressed) in states.iter().copied().enumerate() {
                    let key = u8::try_from(index).unwrap_or(u8::MAX);
                    let was_pressed = deck.button_states.get(index).copied().unwrap_or(false);
                    if pressed && !was_pressed {
                        if let Some(action) =
                            action_for_key(key, deck.key_count, mixer.input_count())
                        {
                            actions.push(action);
                        }
                    }
                }
                deck.button_states = states;
                actions
            }
            _ => Vec::new(),
        }
    }

    fn refresh(&mut self) {
        self.last_refresh = Instant::now();
        let Some(hid) = self.hid.as_mut() else {
            return;
        };
        if let Err(error) = refresh_device_list(hid) {
            self.last_error = Some(error.to_string());
            return;
        }
        let discovered = list_devices(hid);
        if let Some(deck) = &self.physical {
            if discovered.iter().any(|(_, serial)| serial == &deck.serial) {
                return;
            }
            self.physical = None;
            self.feedback = None;
        }
        for (kind, serial) in discovered {
            if !is_supported_kind(kind) {
                continue;
            }
            match PhysicalDeck::connect(hid, kind, serial) {
                Ok(deck) => {
                    self.last_error = None;
                    self.physical = Some(deck);
                    break;
                }
                Err(error) => self.last_error = Some(error.to_string()),
            }
        }
    }

    fn sync_feedback(&mut self, mixer: &Mixer) {
        let feedback = Feedback::from(mixer);
        if self.feedback == Some(feedback) {
            return;
        }
        let Some(deck) = self.physical.as_mut() else {
            return;
        };
        let size = deck.kind.key_image_format().size;
        let dimensions = (
            u32::try_from(size.0).expect("device dimensions fit in u32"),
            u32::try_from(size.1).expect("device dimensions fit in u32"),
        );
        let mut had_error = false;
        for key in 0..deck.key_count {
            let Some(action) = action_for_key(key, deck.key_count, mixer.input_count()) else {
                if let Err(error) = deck.device.clear_button_image(key) {
                    self.last_error = Some(error.to_string());
                    had_error = true;
                }
                continue;
            };
            let image = render_key(dimensions, &action, feedback);
            if let Err(error) = deck
                .device
                .set_button_image(key, DynamicImage::ImageRgba8(image))
            {
                self.last_error = Some(error.to_string());
                had_error = true;
            }
        }
        if let Err(error) = deck.device.flush() {
            self.last_error = Some(error.to_string());
            had_error = true;
        }
        if !had_error {
            self.last_error = None;
            self.feedback = Some(feedback);
        }
    }
}

impl Default for DeckManager {
    fn default() -> Self {
        Self::new()
    }
}

fn is_supported_kind(kind: Kind) -> bool {
    !matches!(kind, Kind::Pedal | Kind::PlusXl)
}

pub fn action_for_key(key: u8, key_count: u8, input_count: u8) -> Option<DeckAction> {
    if key >= key_count {
        return None;
    }
    let inputs_on_deck = input_count.min(4);
    if key < inputs_on_deck {
        return Some(DeckAction::SelectPreview(key + 1));
    }
    match key - inputs_on_deck {
        0 => Some(DeckAction::Cut),
        1 => Some(DeckAction::Auto),
        2 => Some(DeckAction::SetTransition(TransitionKind::Mix)),
        3 => Some(DeckAction::SetTransition(TransitionKind::Dip)),
        4 => Some(DeckAction::SetTransition(TransitionKind::Wipe(
            vd_core::WipeDirection::LeftToRight,
        ))),
        _ => None,
    }
}

fn render_key(dimensions: (u32, u32), action: &DeckAction, feedback: Feedback) -> RgbaImage {
    let (background, border, label) = match *action {
        DeckAction::SelectPreview(input) if input == feedback.program => {
            ([130, 24, 30, 255], [240, 78, 78, 255], input.to_string())
        }
        DeckAction::SelectPreview(input) if input == feedback.preview => {
            ([24, 105, 56, 255], [84, 218, 132, 255], input.to_string())
        }
        DeckAction::SelectPreview(input) => {
            ([28, 34, 42, 255], [65, 73, 84, 255], input.to_string())
        }
        DeckAction::Cut => ([130, 24, 30, 255], [240, 78, 78, 255], "CUT".into()),
        DeckAction::Auto => ([142, 94, 20, 255], [244, 190, 60, 255], "AUTO".into()),
        DeckAction::SetTransition(kind) => {
            let color = if kind == feedback.transition {
                [39, 105, 74, 255]
            } else {
                [35, 42, 50, 255]
            };
            let label = match kind {
                TransitionKind::Mix => "MIX",
                TransitionKind::Dip => "DIP",
                TransitionKind::Wipe(_) => "WIPE",
            };
            (color, [88, 103, 120, 255], label.into())
        }
    };
    let mut image = RgbaImage::from_pixel(dimensions.0, dimensions.1, Rgba(background));
    for x in 0..dimensions.0 {
        image.put_pixel(x, 0, Rgba(border));
        image.put_pixel(x, dimensions.1 - 1, Rgba(border));
    }
    for y in 0..dimensions.1 {
        image.put_pixel(0, y, Rgba(border));
        image.put_pixel(dimensions.0 - 1, y, Rgba(border));
    }
    draw_label(&mut image, &label, [255, 255, 255, 255]);
    image
}

fn draw_label(image: &mut RgbaImage, text: &str, color: [u8; 4]) {
    let font = FontRef::try_from_slice(fastframe_fonts::INTER).expect("bundled Inter is valid");
    let scale = PxScale::from((image.height() as f32 * 0.27).max(10.0));
    let scaled = font.as_scaled(scale);
    let glyphs = text
        .chars()
        .scan(0.0, |x, character| {
            let mut glyph = scaled.scaled_glyph(character);
            glyph.position = ab_glyph::point(*x, 0.0);
            *x += scaled.h_advance(glyph.id);
            Some(glyph)
        })
        .collect::<Vec<_>>();
    let width = glyphs
        .last()
        .map_or(0.0, |glyph| glyph.position.x + scaled.h_advance(glyph.id));
    let start_x = (image.width() as f32 - width) / 2.0;
    let baseline = (image.height() as f32 + scaled.ascent() - scaled.descent()) / 2.0;
    for mut glyph in glyphs {
        glyph.position.x += start_x;
        glyph.position.y = baseline;
        if let Some(outline) = font.outline_glyph(glyph) {
            outline.draw(|x, y, coverage| {
                let x = outline.px_bounds().min.x as i32 + x as i32;
                let y = outline.px_bounds().min.y as i32 + y as i32;
                if x < 0 || y < 0 || x >= image.width() as i32 || y >= image.height() as i32 {
                    return;
                }
                let alpha = (f32::from(color[3]) * coverage).round() as u8;
                image.put_pixel(
                    x as u32,
                    y as u32,
                    Rgba([color[0], color[1], color[2], alpha]),
                );
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_layout_maps_inputs_and_actions() {
        assert_eq!(action_for_key(0, 15, 4), Some(DeckAction::SelectPreview(1)));
        assert_eq!(action_for_key(4, 15, 4), Some(DeckAction::Cut));
        assert_eq!(action_for_key(5, 15, 4), Some(DeckAction::Auto));
        assert_eq!(action_for_key(15, 15, 4), None);
    }

    #[test]
    fn mini_layout_preserves_core_controls() {
        assert_eq!(action_for_key(4, 6, 4), Some(DeckAction::Cut));
        assert_eq!(action_for_key(5, 6, 4), Some(DeckAction::Auto));
        assert!(action_for_key(5, 5, 4).is_none());
    }

    #[test]
    fn feedback_image_has_device_size_and_visible_label() {
        let image = render_key(
            (72, 72),
            &DeckAction::Cut,
            Feedback {
                program: 1,
                preview: 2,
                transition: TransitionKind::Mix,
            },
        );
        assert_eq!(image.dimensions(), (72, 72));
        assert!(image.pixels().any(|pixel| pixel.0 == [255, 255, 255, 255]));
    }
}
