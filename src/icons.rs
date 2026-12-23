use eframe::egui::{self, Color32, Painter, Pos2, Rect, Response, Rounding, Sense, Stroke, Vec2};

use crate::theme;

#[derive(Clone, Copy)]
pub enum ToolbarIcon {
    Add,
    Extract,
    Test,
    Copy,
    Move,
    Delete,
    Info,
}

#[derive(Clone, Copy)]
pub enum FileIcon {
    Parent,
    Folder,
    Archive,
    Text,
    Image,
    Media,
    Exe,
    Generic,
}

#[derive(Clone, Copy)]
pub enum NavIcon {
    Up,
    Refresh,
    Star(bool),
}

pub fn toolbar_button(
    ui: &mut egui::Ui,
    icon: ToolbarIcon,
    label: &str,
    enabled: bool,
) -> Response {
    // 4px grid: 80 x 56 button housing a crisp 24x24 optical glyph + full Russian label
    let desired = Vec2::new(80.0, 56.0);
    let (rect, response) = ui.allocate_exact_size(
        desired,
        if enabled { Sense::click() } else { Sense::hover() },
    );

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = if !enabled {
            Color32::TRANSPARENT
        } else if response.is_pointer_button_down_on() {
            theme::ACCENT_PRESSED
        } else if response.hovered() {
            theme::ACCENT_SOFT
        } else {
            Color32::TRANSPARENT
        };
        let border = if enabled && (response.hovered() || response.is_pointer_button_down_on()) {
            Stroke::new(1.0_f32, theme::ACCENT)
        } else {
            Stroke::NONE
        };
        p.rect(rect, Rounding::same(3.0), bg, border);

        let icon_center = Pos2::new(rect.center().x, rect.top() + 20.0);
        let alpha = if enabled { 255 } else { 105 };
        draw_toolbar_icon(p, icon, icon_center, alpha);

        let text_color = if enabled {
            ui.visuals().text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        p.text(
            Pos2::new(rect.center().x, rect.bottom() - 10.0),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(11.5),
            text_color,
        );
    }

    response
}

pub fn nav_icon_button(ui: &mut egui::Ui, icon: NavIcon, tooltip: &str) -> Response {
    let desired = Vec2::new(26.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let (bg, border) = if response.is_pointer_button_down_on() {
            (theme::ACCENT_PRESSED, Stroke::new(1.0_f32, theme::ACCENT_DARK))
        } else if response.hovered() {
            (theme::ACCENT_SOFT, Stroke::new(1.0_f32, theme::ACCENT))
        } else {
            (Color32::TRANSPARENT, Stroke::NONE)
        };
        p.rect(rect, Rounding::same(3.0), bg, border);

        let fg = ui.visuals().text_color();
        let stroke = Stroke::new(1.6_f32, fg);
        let c = rect.center();

        match icon {
            NavIcon::Up => {
                p.line_segment([c + Vec2::new(0.0, 5.0), c + Vec2::new(0.0, -5.0)], stroke);
                p.line_segment([c + Vec2::new(-4.5, -0.5), c + Vec2::new(0.0, -5.0)], stroke);
                p.line_segment([c + Vec2::new(4.5, -0.5), c + Vec2::new(0.0, -5.0)], stroke);
            }
            NavIcon::Refresh => {
                let r = 5.0_f32;
                let mut pts = Vec::with_capacity(14);
                for i in 0..=12 {
                    let t = -0.35 + (i as f32 / 12.0) * 1.65 * std::f32::consts::PI;
                    pts.push(c + Vec2::new(t.cos() * r, t.sin() * r));
                }
                p.add(egui::Shape::line(pts, stroke));
                // Arrowhead at top-right
                p.line_segment([c + Vec2::new(1.8, -5.2), c + Vec2::new(5.2, -2.0)], stroke);
                p.line_segment([c + Vec2::new(5.2, -5.8), c + Vec2::new(5.2, -2.0)], stroke);
            }
            NavIcon::Star(active) => {
                let outer = 6.2_f32;
                let inner = 2.7_f32;
                let mut pts = Vec::with_capacity(10);
                for i in 0..10 {
                    let angle = -std::f32::consts::FRAC_PI_2
                        + (i as f32) * std::f32::consts::PI / 5.0;
                    let rad = if i % 2 == 0 { outer } else { inner };
                    pts.push(c + Vec2::new(angle.cos() * rad, angle.sin() * rad));
                }
                if active {
                    p.add(egui::Shape::convex_polygon(
                        pts.clone(),
                        Color32::from_rgb(235, 175, 32),
                        Stroke::new(1.0_f32, Color32::from_rgb(178, 122, 16)),
                    ));
                } else {
                    pts.push(pts[0]);
                    p.add(egui::Shape::line(pts, Stroke::new(1.25_f32, fg)));
                }
            }
        }
    }
    response.on_hover_text(tooltip)
}

pub fn draw_sort_arrow(ui: &mut egui::Ui, asc: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let c = rect.center();
    let color = ui.visuals().weak_text_color();
    let pts = if asc {
        vec![
            c + Vec2::new(-3.5, 2.0),
            c + Vec2::new(3.5, 2.0),
            c + Vec2::new(0.0, -2.5),
        ]
    } else {
        vec![
            c + Vec2::new(-3.5, -2.0),
            c + Vec2::new(3.5, -2.0),
            c + Vec2::new(0.0, 2.5),
        ]
    };
    ui.painter()
        .add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

pub fn draw_lock_badge(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(12.0, 14.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    let c = rect.center();
    let shackle = Rect::from_center_size(c + Vec2::new(0.0, -2.5), Vec2::new(5.5, 5.0));
    p.rect_stroke(
        shackle,
        Rounding::same(2.5),
        Stroke::new(1.1_f32, Color32::from_rgb(130, 100, 30)),
    );
    let body = Rect::from_center_size(c + Vec2::new(0.0, 2.0), Vec2::new(8.5, 6.2));
    p.rect(
        body,
        Rounding::same(1.0),
        Color32::from_rgb(245, 208, 102),
        Stroke::new(1.0_f32, Color32::from_rgb(156, 114, 24)),
    );
}

fn ca(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn draw_toolbar_icon(p: &Painter, icon: ToolbarIcon, center: Pos2, a: u8) {
    // Unified 24x24 optical box, consistent 1.75px stroke weight across the family
    let st = 1.75_f32;
    match icon {
        ToolbarIcon::Add => {
            // Green plus action inside soft circle
            p.circle_filled(center, 10.5, ca(40, 158, 72, a));
            p.circle_stroke(center, 10.5, Stroke::new(1.2_f32, ca(26, 112, 48, a)));
            let w = Stroke::new(2.2_f32, ca(255, 255, 255, a));
            p.line_segment([center + Vec2::new(-5.0, 0.0), center + Vec2::new(5.0, 0.0)], w);
            p.line_segment([center + Vec2::new(0.0, -5.0), center + Vec2::new(0.0, 5.0)], w);
        }
        ToolbarIcon::Extract => {
            // Steel-blue tray with downward extract arrow
            let tray_stroke = Stroke::new(st, ca(0, 108, 196, a));
            p.line_segment([center + Vec2::new(-8.5, 3.0), center + Vec2::new(-8.5, 8.0)], tray_stroke);
            p.line_segment([center + Vec2::new(-8.5, 8.0), center + Vec2::new(8.5, 8.0)], tray_stroke);
            p.line_segment([center + Vec2::new(8.5, 8.0), center + Vec2::new(8.5, 3.0)], tray_stroke);
            // Arrow down
            let arr = Stroke::new(2.0_f32, ca(0, 108, 196, a));
            p.line_segment([center + Vec2::new(0.0, -9.0), center + Vec2::new(0.0, 3.5)], arr);
            p.line_segment([center + Vec2::new(-4.5, -1.0), center + Vec2::new(0.0, 3.5)], arr);
            p.line_segment([center + Vec2::new(4.5, -1.0), center + Vec2::new(0.0, 3.5)], arr);
        }
        ToolbarIcon::Test => {
            // Shield/circle with balanced checkmark
            p.circle_filled(center, 10.5, ca(24, 134, 198, a));
            p.circle_stroke(center, 10.5, Stroke::new(1.2_f32, ca(16, 94, 144, a)));
            let w = Stroke::new(2.1_f32, ca(255, 255, 255, a));
            p.line_segment([center + Vec2::new(-4.5, 0.2), center + Vec2::new(-1.2, 3.8)], w);
            p.line_segment([center + Vec2::new(-1.2, 3.8), center + Vec2::new(5.0, -3.8)], w);
        }
        ToolbarIcon::Copy => {
            // Two overlapping sheets, hairline detail
            let back = Rect::from_center_size(center + Vec2::new(-2.8, -2.2), Vec2::new(11.5, 14.0));
            let front = Rect::from_center_size(center + Vec2::new(2.8, 2.2), Vec2::new(11.5, 14.0));
            p.rect(
                back,
                Rounding::same(1.5),
                ca(236, 240, 246, a),
                Stroke::new(1.25_f32, ca(110, 122, 138, a)),
            );
            p.rect(
                front,
                Rounding::same(1.5),
                ca(255, 255, 255, a),
                Stroke::new(1.35_f32, ca(0, 108, 196, a)),
            );
            for dy in [-3.0_f32, 0.0, 3.0] {
                p.line_segment(
                    [front.center() + Vec2::new(-3.0, dy), front.center() + Vec2::new(3.0, dy)],
                    Stroke::new(1.1_f32, ca(128, 148, 174, a)),
                );
            }
        }
        ToolbarIcon::Move => {
            // Document + crisp right arrow
            let sheet = Rect::from_center_size(center + Vec2::new(-3.5, 0.0), Vec2::new(11.5, 15.0));
            p.rect(
                sheet,
                Rounding::same(1.5),
                ca(255, 246, 214, a),
                Stroke::new(1.3_f32, ca(174, 132, 42, a)),
            );
            let arr = Stroke::new(st, ca(40, 158, 72, a));
            p.line_segment([center + Vec2::new(-1.0, 0.0), center + Vec2::new(8.5, 0.0)], arr);
            p.line_segment([center + Vec2::new(4.8, -3.8), center + Vec2::new(8.5, 0.0)], arr);
            p.line_segment([center + Vec2::new(4.8, 3.8), center + Vec2::new(8.5, 0.0)], arr);
        }
        ToolbarIcon::Delete => {
            // Balanced red X
            let s = Stroke::new(2.2_f32, ca(206, 52, 48, a));
            p.line_segment([center + Vec2::new(-6.5, -6.5), center + Vec2::new(6.5, 6.5)], s);
            p.line_segment([center + Vec2::new(6.5, -6.5), center + Vec2::new(-6.5, 6.5)], s);
        }
        ToolbarIcon::Info => {
            // Steel-blue info badge
            p.circle_filled(center, 10.5, ca(0, 108, 196, a));
            p.circle_stroke(center, 10.5, Stroke::new(1.2_f32, ca(0, 82, 152, a)));
            p.circle_filled(center + Vec2::new(0.0, -4.4), 1.5, ca(255, 255, 255, a));
            p.line_segment(
                [center + Vec2::new(0.0, -1.0), center + Vec2::new(0.0, 5.2)],
                Stroke::new(2.2_f32, ca(255, 255, 255, a)),
            );
        }
    }
}

pub fn draw_file_icon(ui: &mut egui::Ui, icon: FileIcon) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(18.0, 16.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    let mid = rect.center();

    match icon {
        FileIcon::Parent => {
            let s = Stroke::new(1.5_f32, Color32::from_rgb(76, 106, 148));
            p.line_segment([mid + Vec2::new(-4.0, 4.0), mid + Vec2::new(-4.0, -2.5)], s);
            p.line_segment([mid + Vec2::new(-4.0, -2.5), mid + Vec2::new(4.5, -2.5)], s);
            p.line_segment([mid + Vec2::new(1.5, -5.2), mid + Vec2::new(4.5, -2.5)], s);
            p.line_segment([mid + Vec2::new(1.5, 0.2), mid + Vec2::new(4.5, -2.5)], s);
        }
        FileIcon::Folder => {
            let tab = Rect::from_min_size(rect.min + Vec2::new(1.0, 2.0), Vec2::new(6.5, 3.0));
            let body = Rect::from_min_size(rect.min + Vec2::new(1.0, 4.2), Vec2::new(15.0, 9.8));
            p.rect_filled(tab, Rounding::same(1.0), Color32::from_rgb(230, 180, 52));
            p.rect(
                body,
                Rounding::same(1.0),
                Color32::from_rgb(250, 212, 92),
                Stroke::new(1.0_f32, Color32::from_rgb(190, 142, 30)),
            );
        }
        FileIcon::Archive => {
            let box_r = Rect::from_min_size(rect.min + Vec2::new(2.0, 2.0), Vec2::new(13.0, 12.0));
            p.rect(
                box_r,
                Rounding::same(1.0),
                Color32::from_rgb(248, 228, 178),
                Stroke::new(1.0_f32, Color32::from_rgb(148, 102, 34)),
            );
            let stripe = Rect::from_min_size(
                Pos2::new(mid.x - 1.5, box_r.top() + 1.0),
                Vec2::new(3.0, box_r.height() - 2.0),
            );
            p.rect_filled(stripe, Rounding::ZERO, Color32::from_rgb(76, 90, 110));
            for i in 0..4 {
                let y = box_r.top() + 2.5 + i as f32 * 2.4;
                p.line_segment(
                    [Pos2::new(mid.x - 1.5, y), Pos2::new(mid.x + 1.5, y)],
                    Stroke::new(1.0_f32, Color32::WHITE),
                );
            }
        }
        FileIcon::Text => {
            let dark = ui.visuals().dark_mode;
            let fill = if dark {
                Color32::from_rgb(70, 76, 86)
            } else {
                Color32::WHITE
            };
            let stroke = if dark {
                Color32::from_rgb(112, 120, 134)
            } else {
                Color32::from_rgb(138, 146, 158)
            };
            let line = if dark {
                Color32::from_rgb(156, 168, 188)
            } else {
                Color32::from_rgb(112, 130, 156)
            };
            let r = Rect::from_min_size(rect.min + Vec2::new(3.0, 1.5), Vec2::new(11.0, 13.0));
            p.rect(r, Rounding::same(1.0), fill, Stroke::new(1.0_f32, stroke));
            for dy in [-3.0_f32, 0.0, 3.0] {
                p.line_segment(
                    [r.center() + Vec2::new(-3.0, dy), r.center() + Vec2::new(3.0, dy)],
                    Stroke::new(1.0_f32, line),
                );
            }
        }
        FileIcon::Image => {
            let r = Rect::from_min_size(rect.min + Vec2::new(2.0, 2.5), Vec2::new(13.0, 11.0));
            p.rect(
                r,
                Rounding::same(1.0),
                Color32::from_rgb(224, 242, 252),
                Stroke::new(1.0_f32, Color32::from_rgb(84, 136, 178)),
            );
            p.circle_filled(r.min + Vec2::new(3.8, 3.5), 1.6, Color32::from_rgb(238, 184, 48));
            p.line_segment(
                [r.min + Vec2::new(2.0, 9.5), r.min + Vec2::new(6.8, 5.2)],
                Stroke::new(1.3_f32, Color32::from_rgb(54, 142, 74)),
            );
            p.line_segment(
                [r.min + Vec2::new(6.8, 5.2), r.min + Vec2::new(11.0, 9.5)],
                Stroke::new(1.3_f32, Color32::from_rgb(54, 142, 74)),
            );
        }
        FileIcon::Media => {
            let r = Rect::from_min_size(rect.min + Vec2::new(2.0, 2.5), Vec2::new(13.0, 11.0));
            p.rect(
                r,
                Rounding::same(1.0),
                Color32::from_rgb(236, 228, 248),
                Stroke::new(1.0_f32, Color32::from_rgb(122, 86, 176)),
            );
            let tri = vec![
                mid + Vec2::new(-2.0, -3.0),
                mid + Vec2::new(3.2, 0.0),
                mid + Vec2::new(-2.0, 3.0),
            ];
            p.add(egui::Shape::convex_polygon(
                tri,
                Color32::from_rgb(106, 70, 162),
                Stroke::NONE,
            ));
        }
        FileIcon::Exe => {
            let r = Rect::from_min_size(rect.min + Vec2::new(2.0, 2.0), Vec2::new(13.0, 12.0));
            p.rect(
                r,
                Rounding::same(1.0),
                Color32::from_rgb(236, 240, 246),
                Stroke::new(1.0_f32, Color32::from_rgb(80, 102, 134)),
            );
            let bar = Rect::from_min_size(r.min, Vec2::new(r.width(), 3.0));
            p.rect_filled(bar, Rounding::ZERO, theme::ACCENT);
        }
        FileIcon::Generic => {
            let dark = ui.visuals().dark_mode;
            let fill = if dark {
                Color32::from_rgb(66, 72, 82)
            } else {
                Color32::from_rgb(246, 248, 250)
            };
            let stroke = if dark {
                Color32::from_rgb(110, 118, 132)
            } else {
                Color32::from_rgb(148, 154, 164)
            };
            let r = Rect::from_min_size(rect.min + Vec2::new(3.0, 1.5), Vec2::new(11.0, 13.0));
            p.rect(r, Rounding::same(1.0), fill, Stroke::new(1.0_f32, stroke));
            // Subtle folded corner cue
            let c = Pos2::new(r.right(), r.top());
            p.line_segment(
                [c + Vec2::new(-3.5, 0.0), c + Vec2::new(-3.5, 3.5)],
                Stroke::new(1.0_f32, stroke),
            );
            p.line_segment(
                [c + Vec2::new(-3.5, 3.5), c + Vec2::new(0.0, 3.5)],
                Stroke::new(1.0_f32, stroke),
            );
        }
    }
}

pub fn file_icon_for_name(name: &str, is_dir: bool) -> FileIcon {
    if is_dir {
        return FileIcon::Folder;
    }
    let lower = name.to_lowercase();
    if lower.ends_with(".7z")
        || lower.ends_with(".zip")
        || lower.ends_with(".tar")
        || lower.ends_with(".gz")
        || lower.ends_with(".tgz")
        || lower.ends_with(".bz2")
        || lower.ends_with(".tbz2")
        || lower.ends_with(".xz")
        || lower.ends_with(".txz")
        || lower.ends_with(".zst")
        || lower.ends_with(".tzst")
        || lower.ends_with(".rar")
        || lower.ends_with(".iso")
    {
        FileIcon::Archive
    } else if lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".gif")
        || lower.ends_with(".webp")
        || lower.ends_with(".bmp")
        || lower.ends_with(".svg")
        || lower.ends_with(".ico")
    {
        FileIcon::Image
    } else if lower.ends_with(".mp4")
        || lower.ends_with(".mkv")
        || lower.ends_with(".avi")
        || lower.ends_with(".mp3")
        || lower.ends_with(".wav")
        || lower.ends_with(".flac")
        || lower.ends_with(".ogg")
    {
        FileIcon::Media
    } else if lower.ends_with(".exe")
        || lower.ends_with(".dll")
        || lower.ends_with(".msi")
        || lower.ends_with(".bat")
        || lower.ends_with(".cmd")
    {
        FileIcon::Exe
    } else if lower.ends_with(".txt")
        || lower.ends_with(".md")
        || lower.ends_with(".rs")
        || lower.ends_with(".toml")
        || lower.ends_with(".json")
        || lower.ends_with(".xml")
        || lower.ends_with(".c")
        || lower.ends_with(".h")
        || lower.ends_with(".cpp")
        || lower.ends_with(".py")
        || lower.ends_with(".js")
        || lower.ends_with(".html")
        || lower.ends_with(".css")
        || lower.ends_with(".log")
        || lower.ends_with(".ini")
    {
        FileIcon::Text
    } else {
        FileIcon::Generic
    }
}
