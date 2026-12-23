use eframe::egui::{self, Color32, Margin, Rounding, Stroke, Visuals};

// Neutral graphite-gray ramp + single authoritative steel-blue accent
// inspired by classic desktop archive managers with modern optical precision.
pub const ACCENT: Color32 = Color32::from_rgb(0, 108, 196);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(0, 82, 152);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(228, 240, 250);
pub const ACCENT_PRESSED: Color32 = Color32::from_rgb(202, 224, 244);

pub const HAIRLINE_LIGHT: Color32 = Color32::from_rgb(218, 222, 228);
pub const HEADER_LIGHT: Color32 = Color32::from_rgb(244, 245, 247);
pub const SURFACE_LIGHT: Color32 = Color32::from_rgb(248, 249, 250);
pub const ZEBRA_LIGHT: Color32 = Color32::from_rgb(247, 249, 251);

pub const TEXT_PRIMARY_LIGHT: Color32 = Color32::from_rgb(24, 26, 30);

pub const HEADER_DARK: Color32 = Color32::from_rgb(40, 43, 49);
pub const HAIRLINE_DARK: Color32 = Color32::from_rgb(56, 60, 68);

pub fn apply_classic_light(ctx: &egui::Context) {
    let mut visuals = Visuals::light();

    visuals.panel_fill = SURFACE_LIGHT;
    visuals.window_fill = Color32::from_rgb(243, 244, 246);
    visuals.extreme_bg_color = Color32::WHITE;
    visuals.faint_bg_color = ZEBRA_LIGHT;

    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.window_stroke = Stroke::new(1.0_f32, HAIRLINE_LIGHT);
    visuals.window_rounding = Rounding::same(4.0);
    visuals.menu_rounding = Rounding::same(4.0);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 2.0),
        blur: 8.0,
        spread: 0.0,
        color: Color32::from_rgba_unmultiplied(16, 20, 28, 28),
    };

    visuals.widgets.noninteractive.bg_fill = SURFACE_LIGHT;
    visuals.widgets.noninteractive.weak_bg_fill = SURFACE_LIGHT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, HAIRLINE_LIGHT);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY_LIGHT);
    visuals.widgets.noninteractive.rounding = Rounding::same(2.0);

    visuals.widgets.inactive.bg_fill = Color32::WHITE;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, HAIRLINE_LIGHT);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY_LIGHT);
    visuals.widgets.inactive.rounding = Rounding::same(3.0);

    visuals.widgets.hovered.bg_fill = ACCENT_SOFT;
    visuals.widgets.hovered.weak_bg_fill = ACCENT_SOFT;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY_LIGHT);
    visuals.widgets.hovered.rounding = Rounding::same(3.0);

    visuals.widgets.active.bg_fill = ACCENT_PRESSED;
    visuals.widgets.active.weak_bg_fill = ACCENT_PRESSED;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_DARK);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY_LIGHT);
    visuals.widgets.active.rounding = Rounding::same(3.0);

    ctx.set_visuals(visuals);
    apply_shared_spacing(ctx);
}

pub fn apply_modern_dark(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();

    visuals.panel_fill = Color32::from_rgb(31, 33, 38);
    visuals.window_fill = Color32::from_rgb(36, 39, 45);
    visuals.extreme_bg_color = Color32::from_rgb(24, 26, 30);
    visuals.faint_bg_color = Color32::from_rgb(29, 31, 36);
    visuals.selection.bg_fill = Color32::from_rgb(14, 114, 198);
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.window_stroke = Stroke::new(1.0_f32, HAIRLINE_DARK);
    visuals.window_rounding = Rounding::same(4.0);
    visuals.menu_rounding = Rounding::same(4.0);

    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, HAIRLINE_DARK);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, HAIRLINE_DARK);
    visuals.widgets.inactive.rounding = Rounding::same(3.0);
    visuals.widgets.hovered.rounding = Rounding::same(3.0);
    visuals.widgets.active.rounding = Rounding::same(3.0);

    ctx.set_visuals(visuals);
    apply_shared_spacing(ctx);
}

fn apply_shared_spacing(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    // 4px grid rhythm
    style.spacing.item_spacing = egui::vec2(4.0, 4.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.menu_margin = Margin::same(4.0);
    style.spacing.window_margin = Margin::same(12.0);
    style.spacing.indent = 16.0;
    style.spacing.interact_size.y = 24.0;

    style.text_styles.insert(
        egui::TextStyle::Heading,
        egui::FontId::new(16.0, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::new(13.0, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::new(12.5, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::new(11.5, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::new(12.0, egui::FontFamily::Monospace),
    );
    ctx.set_style(style);
}
