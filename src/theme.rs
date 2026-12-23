// The look: a soft blue / violet / amber glow, plain panels and two bold colour cards for the two AI steps.
// Fonts are part of the program, so it looks the same on every system.
// Two full palettes (dark / light). Colours are functions, not constants, so switching the theme recolours
// everything and the contrast stays right in both modes.
use egui::{
    epaint::{Mesh, RectShape, Vertex},
    pos2, vec2, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id, Margin, Painter, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind,
    TextureHandle, Ui, WidgetInfo,
};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    Arc,
};

pub use egui_phosphor::regular as icon;

static DARK: AtomicBool = AtomicBool::new(true);
const ACCENT_RGB: [u8; 3] = [0xA8, 0x55, 0xF7];

pub fn is_dark() -> bool {
    DARK.load(Relaxed)
}

// ---------- contrast ----------

fn lin(c: u8) -> f32 {
    let s = c as f32 / 255.0;
    if s <= 0.03928 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}
fn luminance(c: Color32) -> f32 {
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}
/// WCAG contrast ratio (1 = none, 21 = black on white).
fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}
pub fn lerp_c(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}
/// Darken / lighten a text colour until it has at least `min` contrast on `bg` (keeps the hue).
pub fn ensure_contrast(fg: Color32, bg: Color32, min: f32) -> Color32 {
    if contrast(fg, bg) >= min {
        return fg;
    }
    let target = if luminance(bg) > 0.4 { Color32::BLACK } else { Color32::WHITE };
    for i in 1..=24 {
        let c = lerp_c(fg, target, i as f32 / 24.0);
        if contrast(c, bg) >= min {
            return c;
        }
    }
    target
}

// ---------- palettes ----------

struct Pal {
    bg: Color32,
    card: Color32,
    card_hi: Color32,
    border: Color32,
    muted: Color32,
    good: Color32,
    bad: Color32,
    warn: Color32,
    text: Color32,
    field: Color32,
    canvas: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const DARK_PAL: Pal = Pal {
    bg: rgb(20, 15, 29),
    card: rgb(31, 24, 44),
    card_hi: rgb(46, 36, 64),
    border: rgb(56, 46, 76),
    muted: rgb(176, 165, 194),
    good: rgb(125, 240, 180),
    bad: rgb(255, 128, 138),
    warn: rgb(255, 200, 110),
    text: rgb(244, 240, 250),
    field: rgb(18, 13, 27),
    canvas: rgb(13, 10, 19),
};

const LIGHT_PAL: Pal = Pal {
    bg: rgb(240, 236, 248),
    card: rgb(255, 255, 255),
    card_hi: rgb(234, 228, 244),
    border: rgb(216, 208, 230),
    muted: rgb(92, 82, 112),
    good: rgb(16, 118, 58),
    bad: rgb(186, 28, 48),
    warn: rgb(142, 82, 0),
    text: rgb(27, 20, 38),
    field: rgb(244, 240, 250),
    canvas: rgb(222, 215, 234),
};

/// Colours of one of the two AI step cards (the same in both themes).
#[derive(Clone, Copy)]
pub struct CardCol {
    pub fill: Color32,
    pub ink: Color32,
    pub muted: Color32,
}
pub const SMOOTH: CardCol = CardCol { fill: rgb(56, 182, 245), ink: rgb(6, 20, 31), muted: rgb(10, 52, 76) };
pub const SHARP: CardCol = CardCol { fill: rgb(180, 108, 255), ink: rgb(23, 8, 42), muted: rgb(52, 22, 88) };
/// The selected part on the timeline.
pub const RANGE: Color32 = rgb(255, 184, 77);

fn pal() -> &'static Pal {
    if is_dark() {
        &DARK_PAL
    } else {
        &LIGHT_PAL
    }
}
pub fn bg() -> Color32 {
    pal().bg
}
pub fn card_c() -> Color32 {
    pal().card
}
pub fn card_hi() -> Color32 {
    pal().card_hi
}
pub fn muted_c() -> Color32 {
    pal().muted
}
pub fn text_c() -> Color32 {
    pal().text
}
pub fn good() -> Color32 {
    pal().good
}
pub fn bad() -> Color32 {
    pal().bad
}
pub fn warn() -> Color32 {
    pal().warn
}
/// Backdrop behind the picture.
pub fn canvas() -> Color32 {
    pal().canvas
}
pub fn accent() -> Color32 {
    rgb(ACCENT_RGB[0], ACCENT_RGB[1], ACCENT_RGB[2])
}
/// Accent usable as text / icon colour on a card (readable in both modes).
pub fn accent_fg() -> Color32 {
    ensure_contrast(accent(), card_c(), 4.5)
}

// ---------- fonts ----------

pub fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semi".into()))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Does this text need the Japanese / Chinese / Korean fallback fonts?
pub fn needs_cjk(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF))
}

/// Onest for everything, Phosphor for icons. `cjk` adds the system's own Japanese / Chinese / Korean fonts for
/// file names; they are big (tens of MB), so they are only loaded once such a name shows up.
pub fn setup_fonts(ctx: &egui::Context, cjk: bool) {
    let mut fonts = FontDefinitions::default();
    let faces: [(&str, &'static [u8]); 3] =
        [("onest", include_bytes!("../assets/fonts/Onest-Regular.ttf")), ("onest-semi", include_bytes!("../assets/fonts/Onest-SemiBold.ttf")), ("onest-bold", include_bytes!("../assets/fonts/Onest-Bold.ttf"))];
    for (name, data) in faces {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(data)));
    }
    // Only the font file is used, so the crate's own egui version does not matter.
    fonts.font_data.insert("phosphor".into(), Arc::new(FontData::from_static(egui_phosphor::Variant::Regular.font_bytes())));
    let mut rest = vec!["phosphor".to_string()];
    rest.extend(fonts.families[&FontFamily::Proportional].clone());
    if cjk {
        const SETS: [&[&str]; 3] = [
            &["C:\\Windows\\Fonts\\YuGothM.ttc", "C:\\Windows\\Fonts\\meiryo.ttc", "C:\\Windows\\Fonts\\msgothic.ttc", "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc"],
            &["C:\\Windows\\Fonts\\msyh.ttc", "/System/Library/Fonts/PingFang.ttc", "/System/Library/Fonts/STHeiti Light.ttc"],
            &["C:\\Windows\\Fonts\\malgun.ttf", "/System/Library/Fonts/AppleSDGothicNeo.ttc"],
        ];
        for (i, set) in SETS.iter().enumerate() {
            if let Some(data) = set.iter().find_map(|p| std::fs::read(p).ok()) {
                let name = format!("cjk{i}");
                fonts.font_data.insert(name.clone(), Arc::new(FontData::from_owned(data)));
                rest.push(name);
            }
        }
    }
    let family = |first: &str| std::iter::once(first.to_string()).chain(rest.iter().cloned()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, family("onest"));
    fonts.families.insert(FontFamily::Name("semi".into()), family("onest-semi"));
    fonts.families.insert(FontFamily::Name("bold".into()), family("onest-bold"));
    ctx.set_fonts(fonts);
}

// ---------- egui style ----------

fn visuals(dark: bool) -> egui::Visuals {
    let p = if dark { &DARK_PAL } else { &LIGHT_PAL };
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let a = accent();
    let hover = lerp_c(p.card_hi, p.text, 0.10);
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = p.card;
    v.extreme_bg_color = p.field;
    v.faint_bg_color = p.field;
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.window_corner_radius = CornerRadius::same(18);
    v.menu_corner_radius = CornerRadius::same(12);
    v.window_shadow = egui::epaint::Shadow { offset: [0, 10], blur: 36, spread: 0, color: Color32::from_black_alpha(if dark { 130 } else { 50 }) };
    v.popup_shadow = v.window_shadow;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.slider_trailing_fill = true;
    let w = &mut v.widgets;
    for (x, fill, fg) in [
        (&mut w.noninteractive, p.card, p.text),
        (&mut w.inactive, p.card_hi, p.text),
        (&mut w.hovered, hover, p.text),
        (&mut w.active, lerp_c(p.card_hi, p.text, 0.18), p.text),
        (&mut w.open, hover, p.text),
    ] {
        x.bg_fill = fill;
        x.weak_bg_fill = fill;
        x.bg_stroke = Stroke::NONE;
        x.fg_stroke = Stroke::new(1.4_f32, fg);
        x.corner_radius = CornerRadius::same(10);
        x.expansion = 0.0;
    }
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.selection.bg_fill = lerp_c(p.card_hi, a, if dark { 0.75 } else { 0.35 });
    v.selection.stroke = Stroke::new(1.0_f32, p.text);
    v.hyperlink_color = ensure_contrast(a, p.card, 4.5);
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.bad;
    v
}

/// Set both visual sets and switch to the chosen one (setting only the current one left the other at egui's
/// defaults after a few switches - bad contrast).
pub fn apply(ctx: &egui::Context, dark: bool) {
    DARK.store(dark, Relaxed);
    ctx.set_visuals_of(egui::Theme::Dark, visuals(true));
    ctx.set_visuals_of(egui::Theme::Light, visuals(false));
    ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.slider_width = 190.0;
        s.spacing.slider_rail_height = 6.0;
        s.spacing.combo_height = 480.0;
        s.spacing.icon_width = 18.0;
        s.spacing.menu_margin = Margin::same(8);
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        s.interaction.tooltip_delay = 0.35;
        s.interaction.selectable_labels = false;
        s.animation_time = 0.14;
        s.text_styles.insert(egui::TextStyle::Body, regular(14.0));
        s.text_styles.insert(egui::TextStyle::Button, semi(13.5));
        s.text_styles.insert(egui::TextStyle::Small, regular(12.0));
        s.text_styles.insert(egui::TextStyle::Heading, bold(20.0));
    });
}

// ---------- background and gradient ----------

/// Three soft glows on the plain background, plus thin diagonal lines.
pub fn paint_background(ctx: &egui::Context) {
    let rect = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::background());
    let dark = is_dark();
    // centre (share of the window), radii in points, colour, strength
    let k = if dark { 1.0 } else { 0.30 };
    let glows = [
        (0.04, -0.12, 900.0, 620.0, rgb(29, 74, 134), rgb(120, 190, 255), 0.80 * k),
        (0.52, -0.18, 1000.0, 700.0, rgb(91, 42, 146), rgb(196, 150, 255), 0.80 * k),
        (1.04, 1.12, 800.0, 560.0, rgb(122, 83, 16), rgb(255, 205, 120), 0.69 * k),
    ];
    let zoom = (rect.width() / 1480.0).max(rect.height() / 900.0).max(0.8);
    let (nx, ny) = (56usize, 36usize);
    let mut m = Mesh::default();
    for y in 0..=ny {
        for x in 0..=nx {
            let p = pos2(rect.left() + rect.width() * x as f32 / nx as f32, rect.top() + rect.height() * y as f32 / ny as f32);
            let mut acc = [bg().r() as f32, bg().g() as f32, bg().b() as f32];
            for (cx, cy, rx, ry, dc, lc, s) in glows {
                let col = if dark { dc } else { lc };
                let d = vec2((p.x - rect.left() - rect.width() * cx) / (rx * zoom), (p.y - rect.top() - rect.height() * cy) / (ry * zoom)).length();
                let t = (1.0 - d / 0.71).clamp(0.0, 1.0) * s;
                for (a, b) in acc.iter_mut().zip([col.r(), col.g(), col.b()]) {
                    *a += (b as f32 - *a) * t;
                }
            }
            m.vertices.push(Vertex { pos: p, uv: egui::epaint::WHITE_UV, color: rgb(acc[0].round() as u8, acc[1].round() as u8, acc[2].round() as u8) });
        }
    }
    let row = nx as u32 + 1;
    for y in 0..ny as u32 {
        for x in 0..nx as u32 {
            let i = y * row + x;
            m.indices.extend([i, i + 1, i + row, i + 1, i + row + 1, i + row]);
        }
    }
    painter.add(m);
    let line = Stroke::new(1.0_f32, if dark { Color32::from_white_alpha(6) } else { Color32::from_black_alpha(5) });
    let step = 55.0;
    let mut x = rect.left() + step;
    while x < rect.right() + rect.height() {
        painter.line_segment([pos2(x, rect.top()), pos2(x - rect.height(), rect.bottom())], line);
        x += step;
    }
}

/// The blue - violet - amber gradient as a texture (a textured rectangle keeps smooth rounded corners).
pub fn gradient(ctx: &egui::Context) -> TextureHandle {
    let id = Id::unique("brand-gradient");
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return t;
    }
    let stops = [(0.0, rgb(30, 160, 238)), (0.55, rgb(168, 85, 247)), (1.0, rgb(240, 166, 58))];
    let px: Vec<Color32> = (0..256)
        .map(|i| {
            let t = i as f32 / 255.0;
            let k = if t < stops[1].0 { 0 } else { 1 };
            let x: f32 = (t - stops[k].0) / (stops[k + 1].0 - stops[k].0);
            // Half linear, half eased: no visible edge where the two halves meet.
            lerp_c(stops[k].1, stops[k + 1].1, 0.4 * x + 0.6 * x * x * (3.0 - 2.0 * x))
        })
        .collect();
    let t = ctx.load_texture("brand-gradient", egui::ColorImage::new([256, 1], px), egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// Rounded rectangle filled with the brand gradient.
pub fn gradient_rect(ctx: &egui::Context, painter: &Painter, rect: Rect, radius: u8, tint: Color32) {
    let uv = Rect::from_min_max(pos2(0.002, 0.5), pos2(0.998, 0.5));
    painter.add(RectShape::filled(rect, CornerRadius::same(radius), tint).with_texture(gradient(ctx).id(), uv));
}

// ---------- text helpers ----------

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(muted_c())
}
pub fn small(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(muted_c()).small()
}
pub fn head(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).font(semi(14.0))
}

/// Text cut with an ellipsis to fit `width`.
pub fn fit_text(painter: &Painter, text: &str, font: FontId, color: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(8.0));
    painter.layout_job(job)
}

// ---------- icons drawn as shapes ----------

pub fn play_icon(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let h = size * 0.5;
    let pts = vec![pos2(c.x - h * 0.62, c.y - h * 0.86), pos2(c.x + h * 0.86, c.y), pos2(c.x - h * 0.62, c.y + h * 0.86)];
    p.add(Shape::convex_polygon(pts.clone(), color, Stroke::NONE));
    // A thick outline with round ends softens the corners.
    let w = size * 0.16;
    p.add(Shape::closed_line(pts.clone(), Stroke::new(w, color)));
    for q in pts {
        p.circle_filled(q, w * 0.5, color);
    }
}
pub fn pause_icon(p: &Painter, c: Pos2, size: f32, color: Color32) {
    for x in [-0.26, 0.26] {
        p.rect_filled(Rect::from_center_size(c + vec2(size * x, 0.0), vec2(size * 0.28, size * 0.86)), size * 0.09, color);
    }
}
pub fn stop_icon(p: &Painter, c: Pos2, size: f32, color: Color32) {
    p.rect_filled(Rect::from_center_size(c, vec2(size, size) * 0.76), size * 0.14, color);
}

// ---------- controls ----------

fn focus_ring(ui: &Ui, resp: &Response, rect: Rect, radius: u8, color: Color32) {
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::same(radius + 2), Stroke::new(2.0_f32, color), StrokeKind::Outside);
    }
}

/// Main action of a dialog: the strongest plain button.
pub fn primary_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).font(semi(14.0)).color(bg())).fill(text_c()).corner_radius(CornerRadius::same(10)).min_size(vec2(0.0, 34.0))
}

/// Big button in the brand gradient.
pub fn gradient_button(ui: &mut Ui, text: &str, size: egui::Vec2) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(egui::accesskit::Role::Button, ui.is_enabled(), text));
    let r = press_rect(ui, &resp, rect);
    gradient_rect(ui.ctx(), ui.painter(), r, 12, hover_tint(ui, &resp));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, bold(15.0), Color32::WHITE);
    focus_ring(ui, &resp, rect, 12, text_c());
    resp
}

/// Slightly smaller while pressed.
pub fn press_rect(ui: &Ui, resp: &Response, rect: Rect) -> Rect {
    let t = ui.ctx().animate_bool_with_time(resp.id.with("press"), resp.is_pointer_button_down_on(), 0.08);
    rect.shrink2(rect.size() * 0.5 * (0.03 * t).min(4.0 / rect.width().max(1.0)))
}
/// Texture tint: a bit darker at rest, full brightness on hover.
pub fn hover_tint(ui: &Ui, resp: &Response) -> Color32 {
    let t = ui.ctx().animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);
    Color32::from_gray((238.0 + 17.0 * t) as u8)
}

/// On/off switch. `track` is its colour when on.
pub fn switch(ui: &mut Ui, on: &mut bool, track: Color32, label: &str) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| WidgetInfo::selected(egui::accesskit::Role::Switch, ui.is_enabled(), *on, label));
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.14);
    ui.painter().rect_filled(rect, 12.0, lerp_c(lerp_c(card_c(), muted_c(), 0.45), track, t));
    let x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
    ui.painter().circle_filled(pos2(x, rect.center().y), 9.0, Color32::WHITE);
    focus_ring(ui, &resp, rect, 12, text_c());
    resp
}

/// Colours of a row of choices.
#[derive(Clone, Copy)]
pub struct PillCol {
    pub bg: Color32,
    pub fg: Color32,
    pub on_bg: Color32,
    pub on_fg: Color32,
}
pub fn pill_plain() -> PillCol {
    PillCol { bg: card_hi(), fg: text_c(), on_bg: text_c(), on_fg: bg() }
}

/// Equal-width choices in one row; the marker slides to the selected one. Returns the clicked index.
pub fn pills(ui: &mut Ui, id: &str, options: &[&str], selected: Option<usize>, col: PillCol, height: f32) -> Option<usize> {
    let gap = 6.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let w = (rect.width() - gap * (options.len() as f32 - 1.0)) / options.len() as f32;
    let cell = |i: f32| Rect::from_min_size(pos2(rect.left() + i * (w + gap), rect.top()), vec2(w, height));
    let id = ui.scope_id().with(id);
    let radius = CornerRadius::same(9);
    let mut clicked = None;
    let mut resps = Vec::new();
    for (i, o) in options.iter().enumerate() {
        let r = ui.interact(cell(i as f32), id.with(i), Sense::click());
        r.widget_info(|| WidgetInfo::selected(egui::accesskit::Role::RadioButton, ui.is_enabled(), selected == Some(i), o));
        if r.clicked() {
            clicked = Some(i);
        }
        let h = ui.ctx().animate_bool_with_time(r.id.with("h"), r.hovered(), 0.12);
        ui.painter().rect_filled(cell(i as f32), radius, lerp_a(col.bg, col.fg, 0.10 * h));
        resps.push(r);
    }
    let at = selected.map(|s| ui.ctx().animate_value_with_time(id.with("at"), s as f32, 0.15));
    if let Some(at) = at {
        ui.painter().rect_filled(cell(at), radius, col.on_bg);
    }
    for (i, o) in options.iter().enumerate() {
        let near = at.map_or(0.0, |a| (1.0 - (a - i as f32).abs()).clamp(0.0, 1.0));
        let size = if w < 46.0 { 12.0 } else { 13.0 };
        let g = fit_text(ui.painter(), o, semi(size), lerp_c(opaque(col.fg), col.on_fg, near), w - 4.0);
        ui.painter().galley(cell(i as f32).center() - g.size() / 2.0, g, col.fg);
        focus_ring(ui, &resps[i], cell(i as f32), 9, opaque(col.fg));
    }
    clicked
}
fn opaque(c: Color32) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    rgb(r, g, b)
}
/// Blend that also works for translucent colours.
fn lerp_a(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

/// Plain button in the app's font.
pub trait UiExt {
    fn btn(&mut self, text: &str) -> Response;
}
impl UiExt for Ui {
    fn btn(&mut self, text: &str) -> Response {
        self.add(button(text))
    }
}
pub fn button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).font(semi(13.5)))
}

/// Square button with one icon.
pub fn icon_button(ui: &mut Ui, icon: &str, size: f32, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(egui::accesskit::Role::Button, ui.is_enabled(), tip));
    let t = ui.ctx().animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);
    ui.painter().rect_filled(rect, size * 0.28, card_hi().gamma_multiply(t));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, regular(size * 0.56), text_c());
    focus_ring(ui, &resp, rect, (size * 0.28) as u8, text_c());
    resp.on_hover_text(tip)
}

/// A line of text with a small arrow that opens something.
pub fn menu_row(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, text: &str, ink: Color32, open: bool) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let resp = ui.interact(rect.expand2(vec2(8.0, 1.0)), ui.scope_id().with(id), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(egui::accesskit::Role::Button, ui.is_enabled(), text));
    let t = ui.ctx().animate_bool_with_time(resp.id.with("hover"), resp.hovered() || open, 0.12);
    ui.painter().rect_filled(resp.rect, 8.0, ink.gamma_multiply(0.12 * t));
    let g = fit_text(ui.painter(), text, semi(14.0), ink, rect.width() - 26.0);
    ui.painter().galley(pos2(rect.left(), rect.center().y - g.size().y / 2.0), g, ink);
    ui.painter().text(rect.right_center() - vec2(8.0, 0.0), Align2::CENTER_CENTER, icon::CARET_DOWN, regular(16.0), ink);
    focus_ring(ui, &resp, resp.rect, 8, ink);
    resp
}

/// Dark or light label on top of the picture. Clickable when `sense` says so.
pub fn overlay_tag(ui: &mut Ui, pos: Pos2, align: Align2, text: &str, on: bool, id: Option<&str>) -> (Rect, Option<Response>) {
    let (fill, fg) = if on { (Color32::WHITE, rgb(17, 17, 17)) } else { (Color32::from_rgba_unmultiplied(12, 13, 15, 224), Color32::WHITE) };
    let g = ui.painter().layout_no_wrap(text.to_string(), semi(12.5), fg);
    let rect = align.anchor_size(pos, g.size() + vec2(22.0, 13.0));
    let resp = id.map(|i| {
        let r = ui.interact(rect, ui.scope_id().with(i), Sense::click());
        r.widget_info(|| WidgetInfo::selected(egui::accesskit::Role::Button, ui.is_enabled(), on, text));
        r
    });
    let hover = resp.as_ref().map_or(0.0, |r| ui.ctx().animate_bool_with_time(r.id.with("hover"), r.hovered(), 0.12));
    ui.painter().rect_filled(rect, 9.0, if on { fill } else { lerp_a(fill, Color32::from_rgba_unmultiplied(70, 64, 84, 240), hover) });
    ui.painter().galley(rect.center() - g.size() / 2.0, g, fg);
    if let Some(r) = &resp {
        focus_ring(ui, r, rect, 9, Color32::WHITE);
    }
    (rect, resp)
}

pub fn progress_bar(ui: &mut Ui, frac: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter().rect_filled(rect, height / 2.0, card_hi());
    if frac > 0.0 {
        let mut fill = rect;
        fill.set_width((rect.width() * frac.clamp(0.0, 1.0)).max(height));
        gradient_rect(ui.ctx(), ui.painter(), fill, (height / 2.0) as u8, Color32::WHITE);
    }
}

pub fn fmt_dur(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "-".into();
    }
    let s = secs.round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// "40 s", "48 min", "2 h 10 min": for estimates, where seconds would only pretend to be exact.
pub fn fmt_about(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "-".into();
    }
    let s = secs.round() as u64;
    match s {
        0..=89 => format!("{} s", s.max(1)),
        90..=5399 => format!("{} min", (s + 30) / 60),
        _ if s < 36_000 => format!("{} h {} min", (s + 30) / 3600, (s + 30) / 60 % 60),
        _ => format!("{} h", (s + 1800) / 3600),
    }
}

/// One choice in a list: title, optional small text below, a tick when selected.
pub fn option_row(ui: &mut Ui, selected: bool, title: &str, right: &str, sub: &str) -> Response {
    let g = ui.painter().layout_no_wrap(right.to_string(), regular(12.5), muted_c());
    choice(ui, selected, title, sub, g.size().x, 0.0, |ui, r, y| {
        ui.painter().galley(pos2(r - g.size().x, y - g.size().y / 2.0), g, muted_c());
    })
}

/// A number worth comparing: icon, its colour, value and a small caption under it.
pub struct Fact<'a> {
    pub icon: &'a str,
    pub color: Color32,
    pub value: String,
    pub caption: String,
}
impl Fact<'_> {
    pub fn width(&self, ui: &Ui) -> f32 {
        let w = |t: &str, f: FontId| ui.painter().layout_no_wrap(t.to_string(), f, text_c()).size().x;
        20.0 + w(&self.value, semi(13.5)).max(w(&self.caption, regular(12.0)))
    }
}

/// Like `option_row`, with columns of facts at the right end; `widths` is the same for all rows, so they line up.
pub fn fact_row<const N: usize>(ui: &mut Ui, selected: bool, title: &str, sub: &str, facts: &[Fact; N], widths: &[f32; N]) -> Response {
    let gap = 14.0;
    let width = widths.iter().map(|w| w + gap).sum::<f32>() - gap;
    choice(ui, selected, title, sub, width, width, |ui, right, y| {
        let mut x = right - width;
        for (f, w) in facts.iter().zip(widths) {
            let p = ui.painter();
            p.text(pos2(x, y), Align2::LEFT_CENTER, f.icon, regular(15.0), ensure_contrast(f.color, card_c(), 3.0));
            let (v, c) = (fit_text(p, &f.value, semi(13.5), text_c(), w - 19.0), fit_text(p, &f.caption, regular(12.0), muted_c(), w - 19.0));
            let below = y + v.size().y / 2.0 + 3.0;
            p.galley(pos2(x + 20.0, y - v.size().y / 2.0), v, text_c());
            p.galley(pos2(x + 20.0, below), c, muted_c());
            x += w + gap;
        }
    })
}

/// `draw` paints the right end: gets the right edge and the middle of the title line. `title_room` and
/// `sub_room` are the widths it takes from the title and from the small text.
fn choice(ui: &mut Ui, selected: bool, title: &str, sub: &str, title_room: f32, sub_room: f32, draw: impl FnOnce(&Ui, f32, f32)) -> Response {
    let w = ui.available_width();
    let on = ui.is_enabled();
    let ink = if on { text_c() } else { muted_c() };
    let tg = fit_text(ui.painter(), title, semi(13.5), ink, w - 54.0 - title_room);
    let sg = (!sub.is_empty()).then(|| ui.painter().layout(sub.to_string(), regular(12.5), muted_c(), w - 46.0 - sub_room));
    let h = 16.0 + tg.size().y + sg.as_ref().map_or(0.0, |g| g.size().y + 3.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(egui::accesskit::Role::RadioButton, on, selected, title));
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);
        let base = if selected { lerp_c(card_c(), accent(), if is_dark() { 0.30 } else { 0.16 }) } else { lerp_c(card_c(), card_hi(), t) };
        ui.painter().rect_filled(rect, 10.0, base);
        let y = rect.top() + 8.0;
        let c = pos2(rect.left() + 17.0, y + tg.size().y / 2.0);
        if selected {
            ui.painter().circle_filled(c, 7.5, accent());
            ui.painter().circle_filled(c, 3.0, Color32::WHITE);
        } else {
            ui.painter().circle_stroke(c, 7.0, Stroke::new(1.5_f32, muted_c().gamma_multiply(if on { 0.8 } else { 0.35 })));
        }
        draw(ui, rect.right() - 12.0, c.y);
        let ty = y + tg.size().y + 3.0;
        ui.painter().galley(pos2(rect.left() + 34.0, y), tg, ink);
        if let Some(g) = sg {
            ui.painter().galley(pos2(rect.left() + 34.0, ty), g, muted_c());
        }
        focus_ring(ui, &resp, rect, 10, text_c());
    }
    resp
}

/// Label with a switch at the right end; `sub` explains it.
pub fn toggle_row(ui: &mut Ui, on: &mut bool, title: &str, sub: &str) -> Response {
    let w = ui.available_width();
    let ink = if ui.is_enabled() { text_c() } else { muted_c() };
    let tg = ui.painter().layout(title.to_string(), semi(13.5), ink, w - 62.0);
    let sg = (!sub.is_empty()).then(|| ui.painter().layout(sub.to_string(), regular(12.5), muted_c(), w - 62.0));
    let h = (tg.size().y + sg.as_ref().map_or(0.0, |g| g.size().y + 2.0) + 6.0).max(28.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let th = h - 6.0;
    let mut y = rect.center().y - th.min(tg.size().y + sg.as_ref().map_or(0.0, |g| g.size().y + 2.0)) / 2.0;
    let ty = y;
    y += tg.size().y + 2.0;
    ui.painter().galley(pos2(rect.left(), ty), tg, ink);
    if let Some(g) = sg {
        ui.painter().galley(pos2(rect.left(), y), g, muted_c());
    }
    let sw = Rect::from_min_size(pos2(rect.right() - 42.0, rect.center().y - 12.0), vec2(42.0, 24.0));
    // A child on its own: the row keeps its full height.
    switch(&mut ui.new_child(egui::UiBuilder::new().max_rect(sw).id_salt(title)), on, accent(), title)
}

/// Label on the left, slider with its value on the right.
pub fn slider_row(ui: &mut Ui, label: &str, slider: egui::Slider<'_>) -> Response {
    ui.horizontal(|ui| {
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w * 0.36, 26.0), Sense::hover());
        let g = fit_text(ui.painter(), label, semi(13.5), if ui.is_enabled() { text_c() } else { muted_c() }, r.width());
        ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, text_c());
        ui.spacing_mut().slider_width = (ui.available_width() - 72.0).max(60.0);
        ui.add(slider)
    })
    .inner
}

/// A quiet heading inside a panel.
pub fn group(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).font(semi(13.0)).color(muted_c()));
}
