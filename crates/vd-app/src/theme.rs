use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

pub const BACKGROUND: Color32 = Color32::from_rgb(14, 16, 19);
pub const PANEL: Color32 = Color32::from_rgb(24, 27, 31);
pub const PANEL_ALT: Color32 = Color32::from_rgb(31, 35, 40);
pub const PROGRAM: Color32 = Color32::from_rgb(232, 67, 67);
pub const PREVIEW: Color32 = Color32::from_rgb(73, 196, 121);
pub const TRANSITION: Color32 = Color32::from_rgb(232, 175, 55);
pub const TEXT: Color32 = Color32::from_rgb(237, 239, 242);
pub const MUTED: Color32 = Color32::from_rgb(144, 151, 162);
pub const BORDER: Color32 = Color32::from_rgb(64, 69, 77);

pub fn apply(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.window_fill = PANEL;
    visuals.panel_fill = BACKGROUND;
    visuals.extreme_bg_color = Color32::from_rgb(8, 10, 12);
    visuals.faint_bg_color = PANEL_ALT;
    visuals.selection.bg_fill = Color32::from_rgb(40, 74, 59);
    visuals.selection.stroke = Stroke::new(1.0, PREVIEW);
    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(4);
    visuals.widgets.inactive.bg_fill = PANEL_ALT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(4);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(43, 48, 55);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, MUTED);
    visuals.widgets.active.bg_fill = Color32::from_rgb(51, 57, 65);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, TEXT);
    ctx.set_visuals(visuals);

    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style.spacing.item_spacing = egui::vec2(8.0, 7.0);
        style.spacing.button_padding = egui::vec2(11.0, 6.0);
        style.spacing.interact_size = egui::vec2(36.0, 28.0);
    });
}
