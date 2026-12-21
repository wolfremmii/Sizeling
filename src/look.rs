//! Colors, fonts and small drawings.

use std::fs;
use std::sync::Arc;

use eframe::egui::epaint::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{
    self, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Galley,
    Painter, Pos2, Rect, Stroke, StrokeKind, TextStyle, Theme, Visuals, pos2, vec2,
};

use crate::tree::{Entry, Kind, State};

pub const BACKGROUND: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x1e);
pub const CARD: Color32 = Color32::from_rgb(0x25, 0x25, 0x28);
pub const RAISED: Color32 = Color32::from_rgb(0x30, 0x30, 0x34);
pub const TRACK: Color32 = Color32::from_rgb(0x3b, 0x3b, 0x40);
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xea);
pub const PALE: Color32 = Color32::from_rgb(0x9b, 0x9b, 0xa2);
pub const ACCENT: Color32 = Color32::from_rgb(0x8f, 0xa3, 0xc6);
pub const WARNING: Color32 = Color32::from_rgb(0xd9, 0xb3, 0x7c);

pub const fn kind_color(kind: Kind) -> Color32 {
    match kind {
        Kind::Video => Color32::from_rgb(0x82, 0x98, 0xc4),
        Kind::Picture => Color32::from_rgb(0x8b, 0xb0, 0x93),
        Kind::Sound => Color32::from_rgb(0xb0, 0x94, 0xc2),
        Kind::Document => Color32::from_rgb(0xcb, 0xb5, 0x86),
        Kind::Archive => Color32::from_rgb(0xc9, 0x90, 0x86),
        Kind::Program => Color32::from_rgb(0x7f, 0xae, 0xb5),
        Kind::Other => Color32::from_rgb(0x85, 0x85, 0x8d),
    }
}

/// A color between two others.
pub fn mix(from: Color32, to: Color32, part: f32) -> Color32 {
    from.lerp_to_gamma(to, part)
}

fn strong() -> FontFamily {
    FontFamily::Name("strong".into())
}

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn strong_font(size: f32) -> FontId {
    FontId::new(size, strong())
}

/// Takes the font of Windows. Without it the program has its own one.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let usual = fonts.families[&FontFamily::Proportional].clone();
    let folder = std::env::var("windir").unwrap_or_else(|_| r"C:\Windows".to_owned());
    for (family, file) in [
        (FontFamily::Proportional, "segoeui.ttf"),
        (strong(), "seguisb.ttf"),
    ] {
        let mut names = usual.clone();
        if let Ok(data) = fs::read(format!(r"{folder}\Fonts\{file}")) {
            fonts
                .font_data
                .insert(file.to_owned(), Arc::new(FontData::from_owned(data)));
            names.insert(0, file.to_owned());
        }
        fonts.families.insert(family, names);
    }
    fonts
}

pub fn set_up(ctx: &Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(Theme::Dark);
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = CARD;
    visuals.window_stroke = Stroke::new(1.0, TRACK);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = mix(BACKGROUND, ACCENT, 0.45);
    visuals.selection.stroke = Stroke::new(1.0, TEXT);
    visuals.hyperlink_color = ACCENT;
    let widgets = &mut visuals.widgets;
    for (look, fill) in [
        (&mut widgets.noninteractive, CARD),
        (&mut widgets.inactive, RAISED),
        (&mut widgets.hovered, TRACK),
        (&mut widgets.active, mix(TRACK, ACCENT, 0.3)),
        (&mut widgets.open, TRACK),
    ] {
        look.bg_fill = fill;
        look.weak_bg_fill = fill;
        look.bg_stroke = Stroke::NONE;
        look.fg_stroke = Stroke::new(1.0, TEXT);
        look.corner_radius = CornerRadius::same(8);
        look.expansion = 0.0;
    }
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, RAISED);
    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        style.text_styles.insert(TextStyle::Body, font(14.0));
        style.text_styles.insert(TextStyle::Button, font(14.0));
        style.text_styles.insert(TextStyle::Small, font(12.0));
        style
            .text_styles
            .insert(TextStyle::Heading, strong_font(26.0));
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.menu_margin = egui::Margin::same(6);
        style.interaction.selectable_labels = false;
        style.interaction.tooltip_delay = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });
}

/// One line of text that ends with "…" if there is no room for it.
pub fn line(painter: &Painter, text: &str, font: FontId, color: Color32, room: f32) -> Arc<Galley> {
    painter.layout_job(LayoutJob {
        wrap: TextWrapping {
            max_width: room.max(0.0),
            max_rows: 1,
            break_anywhere: true,
            ..TextWrapping::default()
        },
        ..LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, color))
    })
}

/// Draws a line of text, with its left end and its middle at the point.
pub fn write(
    painter: &Painter,
    at: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    room: f32,
) -> f32 {
    let galley = line(painter, text, font, color, room);
    let size = galley.size();
    painter.galley(at - vec2(0.0, size.y / 2.0), galley, color);
    size.x
}

/// The same with the right end.
pub fn write_right(painter: &Painter, at: Pos2, text: &str, font: FontId, color: Color32) -> f32 {
    let galley = line(painter, text, font, color, f32::INFINITY);
    let size = galley.size();
    painter.galley(at - vec2(size.x, size.y / 2.0), galley, color);
    size.x
}

/// How full something is.
pub fn bar(painter: &Painter, area: Rect, part: f32, color: Color32) {
    let round = area.height() / 2.0;
    painter.rect_filled(area, round, TRACK);
    let width = area.width() * part.clamp(0.0, 1.0);
    if width > 0.5 {
        let filled = Rect::from_min_size(area.min, vec2(width.max(area.height()), area.height()));
        painter.rect_filled(filled, round, color);
    }
}

/// A small folder, or a square with the color of the file.
pub fn sign(painter: &Painter, middle: Pos2, entry: &Entry) {
    let color = kind_color(entry.kind);
    if entry.state == State::Rest {
        let area = Rect::from_center_size(middle, vec2(12.0, 12.0));
        painter.rect_stroke(area, 3.0, Stroke::new(1.5, PALE), StrokeKind::Inside);
    } else if entry.folder {
        let body = Rect::from_center_size(middle + vec2(0.0, 1.0), vec2(16.0, 11.0));
        let tab = Rect::from_min_size(body.min - vec2(0.0, 2.5), vec2(7.0, 6.0));
        painter.rect_filled(tab, 1.5, mix(BACKGROUND, color, 0.75));
        painter.rect_filled(body, 2.0, color);
        if entry.state == State::Locked {
            painter.circle_filled(body.center(), 2.0, BACKGROUND);
        }
    } else {
        let area = Rect::from_center_size(middle, vec2(11.0, 11.0));
        painter.rect_filled(area, 3.0, color);
    }
}

/// A disk with a slot and a lamp.
pub fn disk(painter: &Painter, middle: Pos2, color: Color32) {
    let body = Rect::from_center_size(middle, vec2(34.0, 24.0));
    painter.rect_filled(body, 5.0, mix(CARD, color, 0.35));
    let line = body.bottom() - 7.5;
    painter.line_segment(
        [
            pos2(body.left() + 6.0, line),
            pos2(body.right() - 12.0, line),
        ],
        Stroke::new(2.0, color),
    );
    painter.circle_filled(pos2(body.right() - 7.0, line), 1.8, TEXT);
}
