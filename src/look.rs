// The look every LC-Racing app shares: dark grey, soft cards, one colour of your choice.
// Name and state on top, the menu on the left, one page at a time. Red is the brand's.
use crate::icons;
use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2, Rect, Response,
    RichText, Rounding, Sense, Shape, Stroke, Ui, Vec2,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x1c);
pub const DEEP: Color32 = Color32::from_rgb(0x16, 0x16, 0x16);
pub const CARD: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
pub const RAISE: Color32 = Color32::from_rgb(0x36, 0x36, 0x36);
pub const LINE: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x4a);
pub const RULE: Color32 = Color32::from_rgb(0x3d, 0x3d, 0x3d);
pub const INK: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xf2);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0xad, 0xb3, 0xbf);
pub const BRAND: Color32 = Color32::from_rgb(0xff, 0x2a, 0x33);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x0b, 0x12, 0x20);
// What the numbers in the table mean: these don't change with your colour
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(0x57, 0xc8, 0xff);
pub const ACCENT_GREEN: Color32 = Color32::from_rgb(0x4a, 0xde, 0x80);
pub const ACCENT_PURPLE: Color32 = Color32::from_rgb(0xc6, 0x8f, 0xff);
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(0xff, 0xbe, 0x3c);
pub const ACCENT_RED: Color32 = Color32::from_rgb(0xff, 0x73, 0x76);

pub const COLOURS: [(&str, &str, Color32); 5] = [
    ("red", "Red", Color32::from_rgb(0xff, 0x5a, 0x5e)),
    ("blue", "Blue", ACCENT_CYAN),
    ("yellow", "Yellow", Color32::from_rgb(0xff, 0xd4, 0x3b)),
    ("green", "Green", Color32::from_rgb(0x3d, 0xdc, 0x84)),
    ("purple", "Purple", Color32::from_rgb(0xa0, 0x8b, 0xff)),
];
pub const TEXT_SIZES: [(&str, &str, f32); 3] =
    [("small", "Small", 0.87), ("normal", "Normal", 1.0), ("large", "Large", 1.15)];

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub colour: String,
    pub text_size: String,
}

impl Default for Look {
    fn default() -> Self {
        Self { colour: "blue".into(), text_size: "normal".into() }
    }
}

impl Look {
    pub fn accent(&self) -> Color32 {
        COLOURS.iter().find(|c| c.0 == self.colour).map_or(ACCENT_CYAN, |c| c.2)
    }

    /// How much larger than normal
    pub fn scale(&self) -> f32 {
        TEXT_SIZES.iter().find(|t| t.0 == self.text_size).map_or(1.0, |t| t.2)
    }

    pub fn strong(&self, size: f32) -> FontId {
        FontId::new(size * self.scale(), FontFamily::Name("strong".into()))
    }

    pub fn brand(&self, size: f32) -> FontId {
        FontId::new(size * self.scale(), FontFamily::Name("brand".into()))
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let accent = self.accent();
        let mut v = egui::Visuals::dark();
        v.override_text_color = None;
        v.window_fill = CARD;
        v.panel_fill = BG;
        v.faint_bg_color = Color32::from_rgb(0x31, 0x31, 0x31);
        v.extreme_bg_color = DEEP;
        v.selection.bg_fill = accent;
        v.selection.stroke = Stroke::new(1.0_f32, ON_ACCENT);
        v.hyperlink_color = accent;
        v.window_stroke = Stroke::new(1.0_f32, LINE);
        v.menu_rounding = Rounding::same(6.0);
        let w = &mut v.widgets;
        for (state, fill, line) in [
            (&mut w.noninteractive, CARD, RULE),
            (&mut w.inactive, RAISE, LINE),
            (&mut w.hovered, Color32::from_rgb(0x43, 0x43, 0x43), Color32::from_rgb(0x6a, 0x6a, 0x6a)),
            (&mut w.active, DEEP, accent),
            (&mut w.open, RAISE, accent),
        ] {
            state.rounding = Rounding::same(6.0);
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0_f32, line);
            state.fg_stroke = Stroke::new(1.0_f32, INK);
            state.expansion = 0.0;
        }
        ctx.set_visuals(v);

        let k = self.scale();
        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(14.0, 6.0);
        style.spacing.interact_size.y = 32.0 * k;
        for (kind, size) in [
            (egui::TextStyle::Small, 13.5),
            (egui::TextStyle::Body, 15.0),
            (egui::TextStyle::Button, 15.0),
            (egui::TextStyle::Monospace, 15.0),
            (egui::TextStyle::Heading, 22.0),
        ] {
            style.text_styles.insert(kind, FontId::new(size * k, FontFamily::Proportional));
        }
        ctx.set_style(style);
    }
}

/// Windows' own letters, as in the other apps. Its digits are all equally wide, so times line up.
pub fn load_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let standard = fonts.families[&FontFamily::Proportional].clone();
    let folder = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    for (family, file) in [
        (FontFamily::Proportional, "segoeui.ttf"),
        (FontFamily::Monospace, "segoeui.ttf"),
        (FontFamily::Name("strong".into()), "seguisb.ttf"),
        (FontFamily::Name("brand".into()), "seguibl.ttf"),
    ] {
        let mut list = standard.clone();
        if let Ok(data) = std::fs::read(format!(r"{folder}\Fonts\{file}")) {
            fonts.font_data.insert(file.into(), Arc::new(FontData::from_owned(data)));
            list.insert(0, file.into());
        }
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
}

pub fn icon(painter: &egui::Painter, name: &str, at: Rect, colour: Color32) {
    let k = at.width() / 24.0;
    for (closed, filled, points) in icons::strokes(name) {
        let p: Vec<Pos2> = points.iter().map(|&(x, y)| at.min + Vec2::new(x * k, y * k)).collect();
        let line = Stroke::new(1.8 * k, colour);
        painter.add(match (*filled, *closed) {
            (true, _) => Shape::convex_polygon(p, colour, Stroke::NONE),
            (_, true) => Shape::closed_line(p, line),
            _ => Shape::line(p, line),
        });
    }
}

/// A page in the menu. True when clicked.
pub fn nav(ui: &mut Ui, look: &Look, pic: &str, text: &str, chosen: bool) -> bool {
    let size = egui::vec2(ui.available_width(), 33.0 * look.scale());
    let (at, res) = ui.allocate_exact_size(size, Sense::click());
    let fill = if chosen {
        look.accent()
    } else if res.hovered() {
        Color32::from_rgb(0x3a, 0x3a, 0x3a)
    } else {
        CARD
    };
    let (ink, dim) = if chosen { (ON_ACCENT, ON_ACCENT) } else { (INK, TEXT_MUTED) };
    let font = if chosen { look.strong(15.0) } else { FontId::proportional(15.0 * look.scale()) };
    let side = 20.0 * look.scale();
    let p = ui.painter();
    p.rect_filled(at, Rounding::same(6.0), fill);
    let pic_at = Pos2::new(at.left() + 12.0 + side / 2.0, at.center().y);
    icon(p, pic, Rect::from_center_size(pic_at, Vec2::splat(side)), dim);
    p.text(Pos2::new(at.left() + 23.0 + side, at.center().y), egui::Align2::LEFT_CENTER, text, font, ink);
    if res.has_focus() {
        p.rect_stroke(at, Rounding::same(6.0), Stroke::new(2.0_f32, INK));
    }
    res.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

pub fn group(ui: &mut Ui, look: &Look, text: &str) {
    ui.add_space(if ui.cursor().top() > ui.max_rect().top() + 1.0 { 8.0 } else { 0.0 });
    ui.label(RichText::new(text).font(look.strong(13.0)).color(TEXT_MUTED));
}

pub fn heading(ui: &mut Ui, look: &Look, title: &str, intro: &str) {
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.label(RichText::new(title).font(look.strong(22.0)).color(INK));
    dim(ui, intro);
    ui.spacing_mut().item_spacing.y = 8.0;
    ui.add_space(4.0);
}

pub fn dim(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(TEXT_MUTED)).wrap());
}

pub fn card(ui: &mut Ui, look: &Look, title: &str, add: impl FnOnce(&mut Ui)) {
    egui::Frame::none().fill(CARD).rounding(Rounding::same(9.0)).inner_margin(Margin::symmetric(18.0, 13.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if !title.is_empty() {
            ui.label(RichText::new(title).font(look.strong(17.0)).color(INK));
        }
        add(ui);
    });
    ui.add_space(4.0);
}

pub fn main_button(ui: &mut Ui, look: &Look, text: &str) -> Response {
    let text = RichText::new(text).font(look.strong(15.0)).color(ON_ACCENT);
    ui.add(egui::Button::new(text).fill(look.accent()).stroke(Stroke::NONE).min_size(egui::vec2(0.0, 34.0)))
}

/// One of a few choices next to each other
pub fn choice(ui: &mut Ui, look: &Look, text: &str, dot: Option<Color32>, chosen: bool) -> bool {
    let ink = if chosen { ON_ACCENT } else { INK };
    let font = if chosen { look.strong(15.0) } else { FontId::proportional(15.0 * look.scale()) };
    let words = ui.painter().layout_no_wrap(text.into(), font, ink);
    let room = if dot.is_some() { 22.0 } else { 0.0 };
    let (at, res) = ui.allocate_exact_size(egui::vec2(words.size().x + 26.0 + room, 32.0 * look.scale()), Sense::click());
    let (fill, line) = match (chosen, res.hovered()) {
        (true, _) => (look.accent(), look.accent()),
        (_, true) => (Color32::from_rgb(0x43, 0x43, 0x43), Color32::from_rgb(0x6a, 0x6a, 0x6a)),
        _ => (RAISE, LINE),
    };
    let p = ui.painter();
    p.rect(at, Rounding::same(6.0), fill, Stroke::new(1.0_f32, line));
    if let Some(c) = dot {
        p.circle_filled(Pos2::new(at.left() + 19.0, at.center().y), 6.0, if chosen { ON_ACCENT } else { c });
    }
    let top = at.center().y - words.size().y / 2.0;
    p.galley(Pos2::new(at.left() + 13.0 + room, top), words, ink);
    res.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// An on/off switch. True when it was changed.
pub fn switch(ui: &mut Ui, look: &Look, on: &mut bool, text: &str) -> bool {
    let words = ui.painter().layout_no_wrap(text.into(), FontId::proportional(15.0 * look.scale()), INK);
    let (at, res) = ui.allocate_exact_size(egui::vec2(words.size().x + 56.0, 30.0 * look.scale()), Sense::click());
    if res.clicked() {
        *on = !*on;
    }
    let pill = Rect::from_center_size(Pos2::new(at.left() + 22.0, at.center().y), egui::vec2(44.0, 24.0));
    let (fill, line, knob, x) = if *on {
        (look.accent(), look.accent(), ON_ACCENT, pill.right() - 12.0)
    } else {
        (RAISE, Color32::from_rgb(0x8d, 0x92, 0x9c), INK, pill.left() + 12.0)
    };
    let p = ui.painter();
    p.rect(pill, Rounding::same(12.0), fill, Stroke::new(1.4_f32, line));
    p.circle_filled(Pos2::new(x, pill.center().y), 7.0, knob);
    p.galley(Pos2::new(at.left() + 56.0, at.center().y - words.size().y / 2.0), words, INK);
    res.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
