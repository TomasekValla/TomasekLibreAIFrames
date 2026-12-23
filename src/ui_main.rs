// The main window: big picture with before / after, timeline, queue strip, and the cards on the right.
// Positions are computed from the window size (roomy at 1480 x 900, compact at the smallest size).
use crate::app::{fps_text, videos, App, Pop, Shown, Status, VIDEO_EXT};
use crate::hw;
use crate::models::{Content, Kind};
use crate::pipeline::{self, Plan, Range};
use crate::settings::*;
use crate::theme::{self, *};
use crate::thumbs::STRIP;
use crate::update::UpdateState;
use egui::{epaint::RectShape, lerp, pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, UiBuilder};
use std::sync::atomic::Ordering;
use std::time::Duration;

const TOAST_SECS: f32 = 5.0;

/// Common output sizes: name, width, height.
pub const SIZES: [(&str, u32, u32); 7] = [("720p", 1280, 720), ("1080p", 1920, 1080), ("1440p", 2560, 1440), ("4K", 3840, 2160), ("8K", 7680, 4320), ("16K", 15360, 8640), ("24K", 23040, 12960)];

/// "4K" for everything that fills a 4K screen in one direction, otherwise "1234×567".
pub fn size_name(w: u32, h: u32) -> String {
    let (long, short) = (w.max(h), w.min(h));
    let near = |a: u32, b: u32| a.abs_diff(b) <= 8;
    for (name, l, s) in SIZES {
        if (near(long, l) && short <= s + 8) || (near(short, s) && long <= l + 8) {
            return name.into();
        }
    }
    format!("{w}×{h}")
}

/// "60" for 59.94, "23.5" for odd rates.
pub fn fps_round(f: f64) -> String {
    if (f - f.round()).abs() / f.max(0.001) < 0.002 {
        format!("{}", f.round())
    } else {
        fps_text((f * 100.0).round() / 100.0)
    }
}

/// Time on the timeline; short videos also show tenths.
fn fmt_t(v: f64, dur: f64) -> String {
    if dur >= 120.0 {
        return fmt_dur(v);
    }
    let v = (v * 10.0).round() / 10.0;
    format!("{}:{:04.1}", (v / 60.0) as u64, v % 60.0)
}

fn at<R>(ui: &mut Ui, rect: Rect, salt: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect).id_salt(salt), add).inner
}

fn text(ui: &Ui, pos: egui::Pos2, align: Align2, t: &str, font: egui::FontId, c: Color32, width: f32) -> Rect {
    let g = theme::fit_text(ui.painter(), t, font, c, width);
    let r = align.anchor_size(pos, g.size());
    ui.painter().galley(r.min, g, c);
    r
}

/// Part of a texture in a rectangle with rounded corners.
fn picture(ui: &Ui, tex: &TextureHandle, rect: Rect, uv: Rect, radius: CornerRadius) {
    ui.painter().add(RectShape::filled(rect, radius, Color32::WHITE).with_texture(tex.id(), uv));
}

/// Texture coordinates that fill `rect` without distortion (the rest is cropped).
fn cover(tex: &TextureHandle, rect: Rect) -> Rect {
    let [w, h] = tex.size();
    let (ta, ra) = (w as f32 / h.max(1) as f32, rect.width() / rect.height().max(1.0));
    let s = if ta > ra { vec2(ra / ta, 1.0) } else { vec2(1.0, ta / ra) };
    Rect::from_center_size(pos2(0.5, 0.5), s)
}

fn icon_text(icon: &str, t: &str) -> String {
    format!("{icon}  {t}")
}

impl App {
    pub fn main_window(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let full = ctx.content_rect();
        if self.fullscreen {
            self.video(ui, full, true);
            self.toast(ctx, full);
            return;
        }
        let t = ((full.height() - 620.0) / 280.0).clamp(0.0, 1.0);
        let side = lerp(14.0..=20.0, t);
        let gap = lerp(8.0..=12.0, t);
        let top_h = lerp(58.0..=72.0, t);
        let body = Rect::from_min_max(pos2(full.left() + side, full.top() + top_h), pos2(full.right() - side, full.bottom() - lerp(12.0..=16.0, t)));
        let col_w = (full.width() * 0.243).clamp(316.0, 400.0);
        let col = Rect::from_min_max(pos2(body.right() - col_w, body.top()), body.max);
        let left = Rect::from_min_max(body.min, pos2(col.left() - gap - 2.0, body.bottom()));

        let bottom_h = lerp(84.0..=100.0, t);
        let time_h = lerp(68.0..=88.0, t);
        let queue = Rect::from_min_max(pos2(left.left(), left.bottom() - bottom_h), left.max);
        let time = Rect::from_min_max(pos2(left.left(), queue.top() - gap - time_h), pos2(left.right(), queue.top() - gap));
        let video = Rect::from_min_max(left.min, pos2(left.right(), time.top() - gap));

        let start = Rect::from_min_max(pos2(col.left(), col.bottom() - bottom_h), col.max);
        let cards_h = start.top() - gap - col.top() - 2.0 * gap;
        let step_h = ((cards_h - lerp(122.0..=188.0, t)) / 2.0).clamp(156.0, 270.0);
        let card = |y: f32, h: f32| Rect::from_min_size(pos2(col.left(), y), vec2(col_w, h));
        let smooth = card(col.top(), step_h);
        let sharp = card(smooth.bottom() + gap, step_h);
        let save = Rect::from_min_max(pos2(col.left(), sharp.bottom() + gap), pos2(col.right(), start.top() - gap));

        let pop_before = self.pop;
        at(ui, Rect::from_min_max(pos2(body.left(), full.top()), pos2(body.right(), body.top())), "top", |ui| self.top_bar(ui, ctx));
        if self.queue.is_empty() {
            self.video(ui, left, false);
        } else {
            self.video(ui, video, false);
            self.timeline(ui, time, ctx);
            self.queue_strip(ui, queue, ctx);
        }
        self.step_card(ui, smooth, true, t);
        self.step_card(ui, sharp, false, t);
        self.save_card(ui, save, t);
        self.start_button(ui, start, ctx);
        if let Some(p) = self.pop {
            let anchor = match p {
                Pop::Smooth | Pop::SmoothModel => smooth,
                Pop::Sharp | Pop::SharpModel => sharp,
                _ => save,
            };
            self.popover(ctx, p, anchor);
            // A click on the window behind closes it (the button that opened it toggles it by itself).
            let outside = ctx.input(|i| i.pointer.any_click().then(|| i.pointer.interact_pos()).flatten()).is_some_and(|p| ctx.layer_id_at(p).is_none_or(|l| l.order < egui::Order::Foreground));
            if outside && pop_before == self.pop {
                self.pop = None;
            }
        }
        self.toast(ctx, video);
    }

    pub fn keys(&mut self, ctx: &egui::Context) {
        let dialog = self.show_setup || self.show_models || self.show_settings;
        if dialog || ctx.egui_wants_keyboard_input() {
            return;
        }
        let key = |k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        if key(egui::Key::F) {
            self.set_fullscreen(ctx, !self.fullscreen);
        }
        if (self.fullscreen || self.pop.is_some()) && key(egui::Key::Escape) {
            if self.fullscreen {
                self.set_fullscreen(ctx, false);
            }
            self.pop = None;
        }
        // Space presses a focused button; without one it plays.
        if ctx.memory(|m| m.focused()).is_none() {
            if key(egui::Key::Space) {
                self.toggle_play(ctx);
            }
            for (k, d) in [(egui::Key::ArrowLeft, -1.0), (egui::Key::ArrowRight, 1.0)] {
                if key(k) && self.running.is_none() {
                    if let Some(it) = self.selected.and_then(|i| self.queue.get_mut(i)) {
                        let dur = it.ok_probe().map_or(0.0, |p| p.duration);
                        it.time = (it.time + d).clamp(0.0, (dur - 0.1).max(0.0));
                        self.show_source();
                    }
                }
            }
        }
    }

    fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        self.fullscreen = on;
        self.pop = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
    }

    fn no_models(&self) -> bool {
        self.models.is_empty()
    }
    fn no_ffmpeg(&self) -> bool {
        self.caps.as_ref().is_some_and(|c| c.ok.is_empty())
    }

    // ---------- top bar ----------

    fn top_bar(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let r = ui.max_rect();
        let logo = self.logo.get_or_insert_with(|| {
            let i = eframe::icon_data::from_png_bytes(crate::appicon::png()).unwrap_or_default();
            let opt = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
            ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba), opt)
        });
        let lr = Rect::from_center_size(pos2(r.left() + 20.0, r.center().y), vec2(38.0, 38.0));
        ui.painter().image(logo.id(), lr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let x = lr.right() + 13.0;
        let title = text(ui, pos2(x, r.center().y - 8.0), Align2::LEFT_CENTER, "TomasekLibreAIFrames", semi(18.0), text_c(), 260.0);
        // A small window has no room for the hardware names, but what the AI runs on is always visible.
        let (real, slow) = self.runs_on();
        let small = r.width() < 1250.0;
        let about = format!("{} · {}", crate::update::current_version(), if small { format!("AI: {real}") } else { self.sys.os.clone() });
        text(ui, pos2(x, r.center().y + 11.0), Align2::LEFT_CENTER, &about, regular(12.0), if small && slow { warn() } else { muted_c() }, title.width());

        let right = Rect::from_min_max(pos2(title.right() + 16.0, r.center().y - 18.0), pos2(r.right(), r.center().y + 18.0));
        ui.scope_builder(UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if theme::icon_button(ui, icon::GEAR, 36.0, crate::tr!("Nastavení", "Settings")).clicked() {
                self.show_settings = true;
            }
            if theme::icon_button(ui, icon::CUBE, 36.0, crate::tr!("AI modely: žebříček, stahování, měření rychlosti", "AI models: ranking, downloads, speed test")).clicked() {
                self.show_models = true;
            }
            ui.add_space(14.0);
            let w = (ui.available_width() - 4.0).min(300.0);
            let names = ["Anime", crate::tr!("Reálné", "Real life"), crate::tr!("Rychle", "Fast")];
            let list = [(Content::Anime, false), (Content::RealLife, false), (Content::Any, true)];
            let on = self.active_preset().and_then(|p| list.iter().position(|l| *l == p));
            let x = ui.cursor().right();
            let area = Rect::from_min_max(pos2(x - w, right.top()), pos2(x, right.bottom()));
            let locked = self.running.is_some() || self.no_models();
            ui.allocate_rect(area, Sense::hover());
            let pick = at(ui, area, "presets", |ui| {
                ui.add_enabled_ui(!locked, |ui| theme::pills(ui, "p", &names, on, PillCol { bg: if is_dark() { card_hi() } else { card_c() }, ..pill_plain() }, 34.0)).inner
            });
            if let Some(i) = pick {
                self.apply_preset(list[i].0, list[i].1);
            }
            ui.add_space(8.0);
            match self.update.clone() {
                UpdateState::Available(info) => {
                    let b = theme::primary_button(&icon_text(icon::DOWNLOAD_SIMPLE, &crate::trf!("Verze {}", "Version {}", info.version)));
                    if ui.add(b).on_hover_text(crate::trf!("Aktualizovat\n\n{}", "Update\n\n{}", info.notes)).clicked() {
                        self.start_update(ctx, info);
                    }
                }
                UpdateState::Downloading(_) => {
                    let p = self.update_progress.load(Ordering::Relaxed) as f32 / 10.0;
                    ui.label(muted(crate::trf!("Aktualizace {p:.0} %", "Update {p:.0} %")));
                }
                UpdateState::Ready(info, _) => {
                    ui.label(muted(crate::trf!("Verze {}", "Version {}", info.version))).on_hover_text(crate::tr!("Nainstaluje se po dokončení fronty", "Installs when the queue is done"));
                }
                _ => {}
            }
            let free = Rect::from_min_max(pos2(right.left() + 8.0, right.top()), pos2(ui.cursor().right() - 14.0, right.bottom()));
            self.usage(ui, free);
        });
    }

    /// The AI backend in use, and whether the processor has to do (some of) the AI work: that is what
    /// makes a job take hours.
    fn runs_on(&self) -> (String, bool) {
        let want = crate::backend::resolve(self.s.perf.ai);
        let real = self.ran_on.as_ref().filter(|r| r.0 == want).map_or(want.short(), |r| r.1.as_str());
        (real.to_string(), real.split(" + ").any(|a| a == "CPU"))
    }

    /// Hardware and live load in the top bar. Always visible, so one screenshot tells what is going on.
    fn usage(&self, ui: &Ui, area: Rect) {
        let m = self.mem_now;
        if m.ram_total == 0 || area.width() < 130.0 {
            return;
        }
        let gb = |b: u64| format!("{:.1}", b as f64 / (1u64 << 30) as f64);
        let share = |a: u64, b: u64| a as f32 / b.max(1) as f32;
        let vram = if self.sys.unified_memory { m.ram_total } else { self.sys.gpu(self.sys.resolve_device(self.s.perf.device)).map_or(0, |g| g.vram) };
        let ram_used = share(m.ram_total.saturating_sub(m.ram_free), m.ram_total);
        // Name, value, longer value, part of the bar that is this app, part that is everything, colour.
        let mut list: Vec<(&str, String, String, f32, f32, Color32)> = Vec::new();
        if let Some(g) = m.gpu {
            list.push(("GPU", format!("{g:.0} %"), String::new(), g / 100.0, 0.0, theme::SMOOTH.fill));
        }
        if let Some(v) = m.vram {
            let long = if vram > 0 { format!("{} / {} GB", gb(v), gb(vram)) } else { String::new() };
            list.push(("VRAM", format!("{} GB", gb(v)), long, share(v, vram), 0.0, theme::SHARP.fill));
        }
        list.push(("CPU", format!("{:.0} %", m.cpu_app), String::new(), m.cpu_app / 100.0, 0.0, theme::SMOOTH.fill));
        let long = crate::trf!("{} GB, volno {}", "{} GB, {} free", gb(m.ram_app), gb(m.ram_free));
        list.push(("RAM", format!("{} GB", gb(m.ram_app)), long, share(m.ram_app, m.ram_total), ram_used, theme::RANGE));

        let (name_f, value_f) = (regular(11.5), semi(12.5));
        let wide = |t: &str, f: &egui::FontId| ui.painter().layout_no_wrap(t.to_string(), f.clone(), text_c()).size().x;
        let col = |s: &(&str, String, String, f32, f32, Color32), long: bool| {
            // Room for the widest number, so nothing jumps around while the values change.
            let v = if long && !s.2.is_empty() { s.2.clone() } else { s.1.clone() };
            let least = if v.ends_with('%') { "100 %" } else { "88.8 GB" };
            (wide(s.0, &name_f) + 6.0 + wide(&v, &value_f).max(wide(least, &value_f)), v)
        };
        let gap = 16.0;
        let total = |long: bool| list.iter().map(|s| col(s, long).0 + gap).sum::<f32>() - gap;
        // The hardware names need about 120 points; the long values only come with room to spare.
        let long = total(true) + 150.0 <= area.width();
        let start = area.right() - total(long);
        let (y, line) = (area.center().y - 6.0, area.center().y + 9.0);
        if start < area.left() {
            return;
        }
        let mut x = start;
        for s in &list {
            let (w, v) = col(s, long);
            // Nearly full memory is the usual reason for trouble.
            let tight = match s.0 {
                "VRAM" => !self.sys.unified_memory && s.3 > 0.92,
                "RAM" => s.4 > 0.94,
                _ => false,
            };
            text(ui, pos2(x, y), Align2::LEFT_CENTER, s.0, name_f.clone(), muted_c(), w);
            text(ui, pos2(x + w, y), Align2::RIGHT_CENTER, &v, value_f.clone(), if tight { bad() } else { text_c() }, w);
            let bar = Rect::from_min_size(pos2(x, line), vec2(w, 4.0));
            let part = |p: f32| Rect::from_min_size(bar.min, vec2(w * p.clamp(0.0, 1.0), 4.0));
            let c = if tight { bad() } else { s.5 };
            ui.painter().rect_filled(bar, 2.0, muted_c().gamma_multiply(0.22));
            ui.painter().rect_filled(part(s.4), 2.0, muted_c().gamma_multiply(0.6));
            ui.painter().rect_filled(part(s.3), 2.0, c);
            x += w + gap;
        }

        let (gpu, cpu) = self.sys.short_names(self.sys.resolve_device(self.s.perf.device));
        let (real, slow) = self.runs_on();
        let room = start - gap - area.left();
        if room > 70.0 {
            let ai = text(ui, pos2(area.left(), area.center().y - 8.0), Align2::LEFT_CENTER, &format!("AI: {real}"), semi(12.5), if slow { warn() } else { text_c() }, room);
            if room - ai.width() > 60.0 {
                text(ui, pos2(ai.right(), ai.center().y), Align2::LEFT_CENTER, &format!(" · {gpu}"), semi(12.5), text_c(), room - ai.width());
            }
            text(ui, pos2(area.left(), area.center().y + 11.0), Align2::LEFT_CENTER, &cpu, regular(12.0), muted_c(), room);
        }
        let tip = format!("AI: {real}\n{gpu}\n{cpu}\n\n{}", self.memory_lines().join("\n"));
        ui.interact(area, Id::unique("usage"), Sense::hover()).on_hover_text(tip);
    }

    // ---------- the picture ----------

    fn video(&mut self, ui: &mut Ui, rect: Rect, full: bool) {
        let ctx = ui.ctx().clone();
        let radius = if full { 0 } else { 16 };
        ui.painter().rect_filled(rect, radius, if full { Color32::BLACK } else { canvas() });
        if self.queue.is_empty() && self.preview.shown == Shown::Nothing {
            if !full {
                self.empty_state(ui, rect, &ctx);
            }
            return;
        }
        let resp = ui.interact(rect, Id::unique("video"), Sense::click_and_drag());
        let (before, after) = match self.preview.shown {
            Shown::Nothing => (None, None),
            Shown::Source => (self.preview.source.clone(), None),
            _ => (self.preview.before.clone(), self.preview.after.clone()),
        };
        // The very first moment of a job: show the original until the first frame is done.
        let before = before.or_else(|| self.preview.source.clone());
        let compare = after.is_some();
        let view = self.s.view;
        let Some(main) = after.clone().or_else(|| before.clone()) else {
            let msg = match self.selected.and_then(|i| self.queue.get(i)).and_then(|i| i.probe.as_ref()) {
                Some(Err(e)) => crate::trf!("Tohle video nejde načíst\n{e}", "This video cannot be read\n{e}"),
                _ => crate::tr!("Načítám...", "Loading...").to_string(),
            };
            let g = ui.painter().layout(msg, regular(15.0), if is_dark() || !full { muted_c() } else { Color32::GRAY }, rect.width() * 0.7);
            ui.painter().galley(rect.center() - g.size() / 2.0, g, muted_c());
            return;
        };

        // Where the picture(s) go: as big as possible with the right proportions.
        let [w, h] = main.size();
        let aspect = w as f32 / h.max(1) as f32;
        let fit = |area: Rect| {
            let mut s = area.size();
            if s.x / s.y > aspect {
                s.x = s.y * aspect;
            } else {
                s.y = s.x / aspect;
            }
            // Almost the same shape: fill the area and crop a hair, instead of leaving thin bars.
            let full = area.size();
            let mut crop = vec2(1.0, 1.0);
            if s.x > full.x * 0.97 && s.y > full.y * 0.97 {
                crop = if full.x / full.y > aspect { vec2(1.0, s.y / full.y) } else { vec2(s.x / full.x, 1.0) };
                s = full;
            }
            (Rect::from_center_size(area.center(), s), crop)
        };
        let side = compare && view == View::Side;
        let halves = {
            let mid = rect.center().x;
            [Rect::from_min_max(rect.min, pos2(mid - 2.0, rect.max.y)), Rect::from_min_max(pos2(mid + 2.0, rect.min.y), rect.max)]
        };
        let (img, crop) = if side { fit(halves[if resp.hover_pos().is_some_and(|p| p.x > rect.center().x) { 1 } else { 0 }]) } else { fit(rect) };

        // Zoom with the wheel around the pointer, drag to move, or drag the dividing line.
        let split_on = compare && view == View::Split;
        let pv = &mut self.preview;
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let old = pv.zoom;
                pv.zoom = (pv.zoom * (scroll * 0.0025).exp()).clamp(1.0, 32.0);
                if let Some(pos) = resp.hover_pos() {
                    let rel = (pos - img.min) / img.size() - vec2(0.5, 0.5);
                    pv.center += rel * (1.0 / old - 1.0 / pv.zoom);
                }
            }
        }
        let on_line = split_on && resp.hover_pos().is_some_and(|p| (p.x - (img.left() + img.width() * pv.split)).abs() < 20.0);
        if resp.drag_started() {
            pv.dragging_split = split_on && (on_line || pv.zoom <= 1.01 || ui.input(|i| i.modifiers.shift));
        }
        if resp.dragged() && !pv.dragging_split {
            pv.center -= resp.drag_delta() / img.size() / pv.zoom;
        }
        if split_on && (resp.clicked() || (resp.dragged() && pv.dragging_split)) {
            if let Some(p) = resp.interact_pointer_pos() {
                pv.split = ((p.x - img.left()) / img.width()).clamp(0.0, 1.0);
            }
        }
        if resp.drag_stopped() {
            pv.dragging_split = false;
        }
        if compare && view == View::Flip && resp.clicked() {
            pv.flip_before = !pv.flip_before;
        }
        let half = 0.5 / pv.zoom;
        pv.center = pv.center.clamp(vec2(half, half), vec2(1.0 - half, 1.0 - half));
        let uv = Rect::from_center_size(pos2(pv.center.x, pv.center.y), vec2(2.0 * half, 2.0 * half) * crop);
        let (split, flip_before, zoom) = (pv.split, pv.flip_before, pv.zoom);
        let round = |r: Rect| {
            let c = |x: bool, y: bool| if x && y { radius } else { 0 };
            let (l, t) = ((r.left() - rect.left()).abs() < 1.0, (r.top() - rect.top()).abs() < 1.0);
            let (ri, b) = ((r.right() - rect.right()).abs() < 1.0, (r.bottom() - rect.bottom()).abs() < 1.0);
            CornerRadius { nw: c(l, t), ne: c(ri, t), sw: c(l, b), se: c(ri, b) }
        };
        let uv_part = |x0: f32, x1: f32| Rect::from_min_max(pos2(uv.left() + uv.width() * x0, uv.top()), pos2(uv.left() + uv.width() * x1, uv.bottom()));

        match (&before, &after) {
            (Some(b), Some(a)) if view == View::Split => {
                let x = img.left() + img.width() * split;
                let l = Rect::from_min_max(img.min, pos2(x, img.max.y));
                let r = Rect::from_min_max(pos2(x, img.min.y), img.max);
                picture(ui, b, l, uv_part(0.0, split), round(l));
                picture(ui, a, r, uv_part(split, 1.0), round(r));
                ui.painter().line_segment([pos2(x, img.top()), pos2(x, img.bottom())], Stroke::new(2.5_f32, Color32::WHITE));
                let c = pos2(x, img.center().y);
                ui.painter().circle_filled(c, 21.0, Color32::WHITE);
                ui.painter().text(c, Align2::CENTER_CENTER, icon::ARROWS_OUT_LINE_HORIZONTAL, regular(20.0), Color32::from_rgb(17, 17, 17));
            }
            (Some(b), Some(a)) if view == View::Side => {
                for (tex, area) in [(b, halves[0]), (a, halves[1])] {
                    let r = fit(area).0;
                    picture(ui, tex, r, uv, round(r));
                }
            }
            (Some(b), Some(_)) if flip_before => picture(ui, b, img, uv, round(img)),
            _ => picture(ui, &main, img, uv, round(img)),
        }

        // Labels and buttons on top of the picture.
        let m = 14.0;
        let live = self.running.is_some();
        if compare && view == View::Flip {
            let (r, b) = theme::overlay_tag(ui, rect.left_top() + vec2(m, m), Align2::LEFT_TOP, crate::tr!("Před", "Before"), flip_before, Some("flip-b"));
            let (_, a) = theme::overlay_tag(ui, pos2(r.right() + 6.0, rect.top() + m), Align2::LEFT_TOP, crate::tr!("Po", "After"), !flip_before, Some("flip-a"));
            if b.is_some_and(|r| r.clicked()) {
                self.preview.flip_before = true;
            }
            if a.is_some_and(|r| r.clicked()) {
                self.preview.flip_before = false;
            }
        } else if compare {
            theme::overlay_tag(ui, rect.left_top() + vec2(m, m), Align2::LEFT_TOP, crate::tr!("Před", "Before"), false, None);
            theme::overlay_tag(ui, rect.right_top() + vec2(-m, m), Align2::RIGHT_TOP, crate::tr!("Po", "After"), true, None);
        } else {
            theme::overlay_tag(ui, rect.left_top() + vec2(m, m), Align2::LEFT_TOP, crate::tr!("Originál", "Original"), false, None);
        }
        if zoom > 1.01 {
            let (_, r) = theme::overlay_tag(ui, pos2(rect.center().x, rect.top() + m), Align2::CENTER_TOP, &format!("{zoom:.1}×   {}", icon::X), false, Some("zoom"));
            if r.is_some_and(|r| r.on_hover_text(crate::tr!("Zrušit přiblížení", "Reset the zoom")).clicked()) {
                self.reset_view();
            }
        } else if live && compare {
            theme::overlay_tag(ui, pos2(rect.center().x, rect.top() + m), Align2::CENTER_TOP, crate::tr!("Živý výstup", "Live output"), false, None);
        }
        let mut x = rect.left() + m;
        let y = rect.bottom() - m;
        if full && !live {
            let on = self.preview.playing.is_some() || self.preview.motion_run.is_some();
            let label = if on { icon_text(icon::PAUSE, crate::tr!("Pauza", "Pause")) } else { icon_text(icon::PLAY, crate::tr!("Přehrát 2 s", "Play 2 s")) };
            let (r, c) = theme::overlay_tag(ui, pos2(x, y), Align2::LEFT_BOTTOM, &label, false, Some("fs-play"));
            if c.is_some_and(|c| c.clicked()) {
                self.toggle_play(&ctx);
            }
            x = r.right() + 14.0;
        }
        if compare {
            for (v, name) in [(View::Split, crate::tr!("Dělicí čára", "Split")), (View::Side, crate::tr!("Vedle sebe", "Side by side")), (View::Flip, crate::tr!("Přepínat", "Flip"))] {
                let (r, c) = theme::overlay_tag(ui, pos2(x, y), Align2::LEFT_BOTTOM, name, view == v, Some(name));
                if c.is_some_and(|c| c.clicked()) {
                    self.s.view = v;
                }
                x = r.right() + 6.0;
            }
        }
        let tip = if full { crate::tr!("Zpět do okna (Esc)", "Back to the window (Esc)") } else { crate::tr!("Celá obrazovka (F)", "Full screen (F)") };
        let (r, c) = theme::overlay_tag(ui, rect.right_bottom() - vec2(m, m), Align2::RIGHT_BOTTOM, if full { icon::CORNERS_IN } else { icon::CORNERS_OUT }, false, Some("fs"));
        if c.is_some_and(|c| c.on_hover_text(tip).clicked()) {
            self.set_fullscreen(&ctx, !full);
        }
        if self.preview.loading {
            theme::overlay_tag(ui, pos2(r.left() - 6.0, y), Align2::RIGHT_BOTTOM, crate::tr!("Počítám tenhle snímek...", "Working on this frame..."), false, None);
        } else if self.can_compute() && self.any_step() && !self.no_models() && self.preview.shown != Shown::Still {
            let (_, c) = theme::overlay_tag(ui, pos2(r.left() - 6.0, y), Align2::RIGHT_BOTTOM, &icon_text(icon::EYE, crate::tr!("Porovnat tenhle snímek", "Compare this frame")), false, Some("still"));
            if c.is_some_and(|c| c.on_hover_text(crate::tr!("Spočítá jeden snímek v plném rozlišení", "Computes one frame in full resolution")).clicked()) {
                self.request_preview(&ctx);
            }
        }
        if let Some(p) = &self.preview.motion_run {
            let (done, total) = (p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed).max(1));
            let b = Rect::from_center_size(rect.center(), vec2(300.0, 84.0));
            ui.painter().rect_filled(b, 14.0, Color32::from_rgba_unmultiplied(12, 13, 15, 235));
            let stage = if done > 0 { crate::tr!("Připravuji 2 sekundy", "Preparing 2 seconds").to_string() } else { p.stage.lock().unwrap().clone() };
            text(ui, b.left_top() + vec2(20.0, 27.0), Align2::LEFT_CENTER, &stage, semi(14.0), Color32::WHITE, 200.0);
            text(ui, b.right_top() + vec2(-20.0, 27.0), Align2::RIGHT_CENTER, &format!("{} %", done * 100 / total), semi(14.0), Color32::WHITE, 60.0);
            let bar = Rect::from_min_size(b.left_top() + vec2(20.0, 52.0), vec2(260.0, 8.0));
            ui.painter().rect_filled(bar, 4.0, Color32::from_white_alpha(38));
            if done > 0 {
                let w = (bar.width() * done as f32 / total as f32).max(8.0);
                gradient_rect(&ctx, ui.painter(), Rect::from_min_size(bar.min, vec2(w, 8.0)), 4, Color32::WHITE);
            }
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        if on_line || self.preview.dragging_split {
            ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
        } else if zoom > 1.01 && resp.hovered() {
            ctx.set_cursor_icon(if resp.dragged() { CursorIcon::Grabbing } else { CursorIcon::Grab });
        }
    }

    fn empty_state(&mut self, ui: &mut Ui, rect: Rect, ctx: &egui::Context) {
        let over = ctx.input(|i| !i.raw.hovered_files.is_empty());
        // One quiet line with round corners; it lights up while files hover over the window.
        let t = ctx.animate_bool_with_time(Id::unique("drop"), over, 0.15);
        let r = rect.shrink(16.0);
        let line = Stroke::new(lerp(1.5..=2.5, t), lerp_c(lerp_c(canvas(), muted_c(), 0.28), accent(), t));
        ui.painter().rect(r, 18.0, accent().gamma_multiply(0.10 * t), line, StrokeKind::Inside);
        let cy = rect.center().y;
        ui.painter().text(pos2(rect.center().x, cy - 96.0), Align2::CENTER_CENTER, icon::FILM_STRIP, regular(56.0), muted_c());
        text(ui, pos2(rect.center().x, cy - 34.0), Align2::CENTER_CENTER, crate::tr!("Přetáhni sem videa", "Drop your videos here"), bold(26.0), text_c(), rect.width() - 60.0);
        let missing = self.no_models() || self.no_ffmpeg();
        let sub = if missing { crate::tr!("Nejdřív je potřeba stáhnout AI modely", "The AI models have to be downloaded first") } else { crate::tr!("Klidně celou složku", "A whole folder works too") };
        text(ui, pos2(rect.center().x, cy - 2.0), Align2::CENTER_CENTER, sub, regular(15.0), muted_c(), rect.width() - 60.0);
        let (bw, bh) = (170.0, 42.0);
        if missing {
            at(ui, Rect::from_center_size(pos2(rect.center().x, cy + 50.0), vec2(240.0, bh)), "get", |ui| {
                if theme::gradient_button(ui, crate::tr!("Připravit všechno", "Get everything ready"), vec2(240.0, bh)).clicked() {
                    self.show_setup = true;
                }
            });
            return;
        }
        let row = Rect::from_center_size(pos2(rect.center().x, cy + 50.0), vec2(bw * 2.0 + 10.0, bh));
        at(ui, row, "add", |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if theme::gradient_button(ui, crate::tr!("Vybrat videa", "Choose videos"), vec2(bw, bh)).clicked() {
                    self.pick_files(ctx);
                }
                let b = egui::Button::new(egui::RichText::new(crate::tr!("Vybrat složku", "Choose a folder")).font(bold(15.0))).corner_radius(12).min_size(vec2(bw, bh));
                if ui.add(b).clicked() {
                    self.pick_folder(ctx);
                }
            });
        });
    }

    fn pick_files(&mut self, ctx: &egui::Context) {
        for f in rfd::FileDialog::new().add_filter("Video", VIDEO_EXT).pick_files().unwrap_or_default() {
            self.add_path(ctx, f);
        }
    }
    fn pick_folder(&mut self, ctx: &egui::Context) {
        if let Some(d) = rfd::FileDialog::new().pick_folder() {
            self.add_path(ctx, d);
        }
    }

    // ---------- timeline ----------

    fn timeline(&mut self, ui: &mut Ui, rect: Rect, ctx: &egui::Context) {
        ui.painter().rect_filled(rect, 16.0, card_c());
        let pad = 13.0;
        let bs = rect.height() - 2.0 * pad - if rect.height() > 80.0 { 10.0 } else { 0.0 };
        let sel = self.selected.filter(|_| self.selected_probe().is_some());
        let dur = self.selected_probe().map_or(0.0, |p| p.duration);
        let locked = self.running.is_some();
        let busy = self.preview.motion_run.is_some();
        let playing = self.preview.playing.is_some();
        let can = sel.is_some() && !locked && !self.no_models() && (busy || self.preview.motion.is_some() || (self.can_compute() && self.any_step()));

        // Play
        let b = Rect::from_min_size(pos2(rect.left() + 14.0, rect.center().y - bs / 2.0), vec2(bs, bs));
        let resp = ui.interact(b, Id::unique("play"), if can { Sense::click() } else { Sense::hover() });
        let tip = if busy { crate::tr!("Zrušit", "Cancel") } else { crate::tr!("Přehrát 2 sekundy od značky, před a po (mezerník)", "Play 2 seconds from the marker, before and after (Space)") };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, can, tip));
        let pr = theme::press_rect(ui, &resp, b);
        if can {
            theme::gradient_rect(ctx, ui.painter(), pr, 13, theme::hover_tint(ui, &resp));
        } else {
            ui.painter().rect_filled(pr, 13.0, card_hi());
        }
        let ic = if can { Color32::WHITE } else { muted_c() };
        match (busy, playing) {
            (true, _) => theme::stop_icon(ui.painter(), pr.center(), bs * 0.32, ic),
            (_, true) => theme::pause_icon(ui.painter(), pr.center(), bs * 0.36, ic),
            _ => theme::play_icon(ui.painter(), pr.center(), bs * 0.34, ic),
        }
        if resp.on_hover_text(tip).clicked() {
            self.toggle_play(ctx);
        }
        // The preview on screen was made with other settings or at another time.
        let stale = self.preview.shown == Shown::Motion && !playing && self.preview.motion_key != self.motion_key();
        let (l1, l2) = match () {
            _ if busy => (crate::tr!("Počítám", "Working"), crate::tr!("klikni a zruší se", "click to cancel")),
            _ if stale => (crate::tr!("Přehrát znovu", "Play again"), crate::tr!("s novým nastavením", "with new settings")),
            _ => (crate::tr!("Přehrát 2 s", "Play 2 s"), crate::tr!("před a po", "before and after")),
        };
        let tx = b.right() + 14.0;
        let tw = 118.0;
        let a = if can { 1.0 } else { 0.55 };
        text(ui, pos2(tx, rect.center().y - 9.0), Align2::LEFT_CENTER, l1, semi(14.0), text_c().gamma_multiply(a), tw);
        text(ui, pos2(tx, rect.center().y + 10.0), Align2::LEFT_CENTER, l2, regular(13.0), muted_c().gamma_multiply(a), tw);

        // Film strip
        let info_w = 122.0;
        let strip = Rect::from_min_max(pos2(tx + tw + 8.0, rect.top() + pad), pos2(rect.right() - info_w - 22.0, rect.bottom() - pad));
        ui.painter().rect_filled(strip, 10.0, if is_dark() { theme::canvas() } else { card_hi() });
        let Some(sel) = sel else {
            return;
        };
        let it = &self.queue[sel];
        let first = it.strip.iter().flatten().next().or(it.thumb.as_ref());
        if let Some(first) = first {
            let [w, h] = first.size();
            let n = (strip.width() / (strip.height() * (w as f32 / h.max(1) as f32)).max(24.0)).round().max(1.0) as usize;
            let cw = strip.width() / n as f32;
            for i in 0..n {
                let k = ((i as f32 + 0.5) / n as f32 * STRIP as f32) as usize;
                // Until the right picture arrives, the queue thumbnail stands in, faded.
                let (tex, tint) = match it.strip.get(k).and_then(|t| t.as_ref()) {
                    Some(t) => (t, 255),
                    None => (first, 90),
                };
                let r = Rect::from_min_size(pos2(strip.left() + cw * i as f32, strip.top()), vec2(cw + 0.5, strip.height()));
                let (l, e) = (if i == 0 { 10 } else { 0 }, if i + 1 == n { 10 } else { 0 });
                let c = CornerRadius { nw: l, sw: l, ne: e, se: e };
                ui.painter().add(RectShape::filled(r, c, Color32::from_white_alpha(tint)).with_texture(tex.id(), cover(tex, r)));
            }
        }
        let x_of = |t: f64| strip.left() + strip.width() * (t / dur.max(0.001)).clamp(0.0, 1.0) as f32;
        let t_of = |x: f32| (((x - strip.left()) / strip.width()).clamp(0.0, 1.0) as f64) * dur;
        let (r0, r1) = it.range.map_or((0.0, dur), |r| (r.start, r.end));

        let resp = ui.interact(strip.expand2(vec2(9.0, 4.0)), Id::unique("strip"), if locked { Sense::hover() } else { Sense::click_and_drag() });
        let drag_id = Id::unique("strip-drag");
        // 1 = left edge, 2 = right edge, 0 = playhead
        let near = |x: f32| {
            let (a, b) = ((x - x_of(r0)).abs(), (x - x_of(r1)).abs());
            if a.min(b) > 11.0 {
                0u8
            } else if a < b {
                1
            } else {
                2
            }
        };
        if resp.drag_started() {
            if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
                ctx.data_mut(|d| d.insert_temp(drag_id, near(p.x)));
            }
        }
        let what = if resp.dragged() || resp.drag_stopped() { ctx.data(|d| d.get_temp::<u8>(drag_id)).unwrap_or(0) } else { resp.hover_pos().map_or(0, |p| near(p.x)) };
        if (resp.dragged() || resp.clicked()) && dur > 0.0 {
            if let Some(p) = resp.interact_pointer_pos() {
                let t = t_of(p.x);
                let min = 0.5_f64.min(dur / 2.0);
                let it = &mut self.queue[sel];
                let last = (dur - 0.05).max(0.0);
                let old = it.time;
                match if resp.clicked() { 0 } else { what } {
                    1 => {
                        let s = t.min(r1 - min).max(0.0);
                        it.range = Some(Range { start: s, end: r1 });
                        it.time = s;
                    }
                    2 => {
                        let e = t.max(r0 + min).min(dur);
                        it.range = Some(Range { start: r0, end: e });
                        it.time = e.min(last);
                    }
                    _ => it.time = t.min(last),
                }
                // Both edges back at the ends = the whole video again.
                let snap = dur * 6.0 / strip.width() as f64;
                if it.range.is_some_and(|r| r.start < snap && r.end > dur - snap) {
                    it.range = None;
                }
                if (it.time - old).abs() > 1e-3 {
                    self.show_source();
                }
            }
        }
        let it = &self.queue[sel];
        let (r0, r1) = it.range.map_or((0.0, dur), |r| (r.start, r.end));
        let (x0, x1) = (x_of(r0), x_of(r1));
        let p = ui.painter();
        let shade = Color32::from_rgba_unmultiplied(card_c().r(), card_c().g(), card_c().b(), 178);
        if it.range.is_some() {
            p.rect_filled(Rect::from_min_max(strip.min, pos2(x0, strip.max.y)), CornerRadius { nw: 10, sw: 10, ne: 0, se: 0 }, shade);
            p.rect_filled(Rect::from_min_max(pos2(x1, strip.min.y), strip.max), CornerRadius { nw: 0, sw: 0, ne: 10, se: 10 }, shade);
            p.rect_stroke(Rect::from_min_max(pos2(x0, strip.top()), pos2(x1, strip.bottom())), 9.0, Stroke::new(3.0_f32, RANGE), StrokeKind::Middle);
        }
        if !locked {
            // Handles: always there, so it is clear that the ends can be moved.
            for (k, x) in [(1, x0), (2, x1)] {
                let hot = ctx.animate_bool_with_time(drag_id.with(k), what == k && (resp.hovered() || resp.dragged()), 0.12);
                let r = Rect::from_center_size(pos2(x, strip.center().y), vec2(lerp(9.0..=12.0, hot), strip.height() + lerp(0.0..=4.0, hot)));
                p.rect_filled(r, 4.5, RANGE);
                p.rect_filled(Rect::from_center_size(r.center(), vec2(2.0, strip.height() * 0.3)), 1.0, Color32::from_rgb(70, 40, 0));
            }
        }
        // Playhead: the marker, or the running position of the 2 s preview.
        let mut t = it.time;
        if let (Shown::Motion, Some(m)) = (self.preview.shown, &self.preview.motion) {
            let len = m.after.len() as f64 / m.fps;
            t = m.start + (self.preview.pos + self.preview.playing.map_or(0.0, |s| s.elapsed().as_secs_f64())) % len;
        }
        if locked {
            t = r0 + (r1 - r0) * self.progress() as f64;
        }
        let x = x_of(t);
        p.line_segment([pos2(x, strip.top() - 4.0), pos2(x, strip.bottom() + 4.0)], Stroke::new(5.0_f32, Color32::from_black_alpha(110)));
        p.line_segment([pos2(x, strip.top() - 4.0), pos2(x, strip.bottom() + 4.0)], Stroke::new(3.0_f32, Color32::WHITE));
        if resp.dragged() && what > 0 || resp.hovered() && what > 0 {
            ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if let Some(hp) = resp.hover_pos().filter(|_| !locked) {
            let t = if resp.dragged() { self.queue[sel].time } else { t_of(hp.x) };
            theme::overlay_tag(ui, pos2(hp.x.clamp(strip.left() + 24.0, strip.right() - 24.0), strip.top() - 6.0), Align2::CENTER_BOTTOM, &fmt_t(t, dur), false, None);
        }

        // Which part
        let ix = rect.right() - 16.0;
        let cy = rect.center().y;
        if let Some(r) = self.queue[sel].range {
            text(ui, pos2(ix, cy - 10.0), Align2::RIGHT_CENTER, &crate::trf!("{} až {}", "{} to {}", fmt_t(r.start, dur), fmt_t(r.end, dur)), semi(13.5), text_c(), info_w);
            let g = text(ui, pos2(ix, cy + 10.0), Align2::RIGHT_CENTER, crate::tr!("Celé video", "Whole video"), regular(13.0), if locked { muted_c() } else { accent_fg() }, info_w);
            if !locked {
                let c = ui.interact(g.expand(5.0), Id::unique("whole"), Sense::click());
                if c.hovered() {
                    ui.painter().hline(g.x_range(), g.bottom(), Stroke::new(1.0_f32, accent_fg()));
                }
                if c.on_hover_text(crate::tr!("Zrušit výběr části", "Clear the selected part")).clicked() {
                    self.queue[sel].range = None;
                }
            }
        } else {
            text(ui, pos2(ix, cy - 10.0), Align2::RIGHT_CENTER, crate::tr!("Celé video", "Whole video"), semi(13.5), text_c(), info_w);
            text(ui, pos2(ix, cy + 10.0), Align2::RIGHT_CENTER, &fmt_t(dur, dur), regular(13.0), muted_c(), info_w);
        }
    }

    /// 0..1 of the running video.
    fn progress(&self) -> f32 {
        self.running.as_ref().map_or(0.0, |r| (r.prog.done.load(Ordering::Relaxed) as f32 / r.prog.total.load(Ordering::Relaxed).max(1) as f32).min(1.0))
    }

    // ---------- queue ----------

    fn queue_strip(&mut self, ui: &mut Ui, rect: Rect, ctx: &egui::Context) {
        let th = (rect.height() - 10.0).min(84.0);
        let tw = (th * 16.0 / 9.0).round();
        let info_w = (rect.width() * 0.3).clamp(220.0, 340.0);
        let want = self.queue.len() as f32 * (tw + 10.0);
        let strip = Rect::from_min_size(rect.min, vec2(want.min(rect.width() - info_w - th - 26.0), rect.height()));
        // The add button stays in place however long the queue is.
        let add = Rect::from_min_size(pos2(strip.right() + 6.0, strip.top() + 3.0), vec2(th, th));
        let seen = Id::unique("queue_seen");
        let moved = ctx.data(|d| d.get_temp::<Option<usize>>(seen)) != Some(self.selected);
        ctx.data_mut(|d| d.insert_temp(seen, self.selected));
        let (mut remove, mut select, mut retry, mut reveal) = (None, None, None, None);
        let progress = self.progress();
        at(ui, strip, "queue", |ui| {
            ui.style_mut().always_scroll_the_only_direction = true;
            egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
                let n = self.queue.len();
                let (area, _) = ui.allocate_exact_size(vec2(want, th + 6.0), Sense::hover());
                for i in 0..n {
                    let it = &self.queue[i];
                    let r = Rect::from_min_size(pos2(area.left() + 3.0 + i as f32 * (tw + 10.0), area.top() + 3.0), vec2(tw, th));
                    if moved && self.selected == Some(i) {
                        ui.scroll_to_rect(r.expand(6.0), None);
                    }
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let resp = ui.interact(r, Id::unique(("item", &it.path)), Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::ListItem, true, self.selected == Some(i), it.name()));
                    ui.painter().rect_filled(r, 12.0, card_hi());
                    if let Some(t) = &it.thumb {
                        picture(ui, t, r, cover(t, r), CornerRadius::same(12));
                    } else if !matches!(it.probe, Some(Err(_))) {
                        ui.painter().text(r.center() - vec2(0.0, 8.0), Align2::CENTER_CENTER, icon::FILM_STRIP, regular(24.0), muted_c());
                    }
                    let running = matches!(it.status, Status::Running);
                    let (mark, c) = match (&it.status, &it.probe) {
                        (Status::Done(_), _) => (Some(icon::CHECK), Color32::from_rgb(125, 240, 180)),
                        (Status::Failed(_), _) | (_, Some(Err(_))) => (Some(icon::WARNING), Color32::from_rgb(255, 150, 158)),
                        (Status::Cancelled, _) => (Some(icon::STOP), Color32::from_rgb(255, 205, 120)),
                        _ => (it.range.map(|_| icon::SCISSORS), Color32::WHITE),
                    };
                    let stem = it.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    let label = mark.map_or(stem.clone(), |m| format!("{m} {stem}"));
                    let g = theme::fit_text(ui.painter(), &label, semi(11.5), c, tw - 28.0);
                    let tag = Rect::from_min_size(pos2(r.left() + 6.0, r.bottom() - 6.0 - g.size().y - 7.0), g.size() + vec2(14.0, 7.0));
                    ui.painter().rect_filled(tag, 7.0, Color32::from_rgba_unmultiplied(12, 13, 15, 224));
                    ui.painter().galley(tag.min + vec2(7.0, 3.5), g, c);
                    if running {
                        let bar = Rect::from_min_size(r.left_top() + vec2(8.0, 8.0), vec2(tw - 16.0, 6.0));
                        ui.painter().rect_filled(bar, 3.0, Color32::from_black_alpha(150));
                        gradient_rect(ctx, ui.painter(), Rect::from_min_size(bar.min, vec2((bar.width() * progress).max(6.0), 6.0)), 3, Color32::WHITE);
                    }
                    if self.selected == Some(i) {
                        ui.painter().rect_stroke(r, 12.0, Stroke::new(3.0_f32, text_c()), StrokeKind::Outside);
                    }
                    if resp.contains_pointer() && !running {
                        let x = Rect::from_center_size(r.right_top() + vec2(-15.0, 15.0), vec2(22.0, 22.0));
                        let xr = ui.interact(x, Id::unique(("remove", &it.path)), Sense::click());
                        ui.painter().circle_filled(x.center(), 11.0, if xr.hovered() { Color32::from_rgb(190, 50, 66) } else { Color32::from_rgba_unmultiplied(12, 13, 15, 224) });
                        ui.painter().text(x.center(), Align2::CENTER_CENTER, icon::X, regular(13.0), Color32::WHITE);
                        if xr.on_hover_text(crate::tr!("Odebrat z fronty", "Remove from the queue")).clicked() {
                            remove = Some(i);
                        }
                    }
                    if resp.clicked() {
                        select = Some(i);
                    }
                    resp.context_menu(|ui| {
                        match &it.status {
                            Status::Done(d) => {
                                if ui.btn(crate::tr!("Ukázat výsledek ve složce", "Show the result in its folder")).clicked() {
                                    reveal = Some(d.output.clone());
                                }
                                if ui.btn(crate::tr!("Zpracovat znovu", "Process again")).clicked() {
                                    retry = Some(i);
                                }
                            }
                            Status::Failed(_) | Status::Cancelled => {
                                if ui.btn(crate::tr!("Zkusit znovu", "Try again")).clicked() {
                                    retry = Some(i);
                                }
                            }
                            _ => {}
                        }
                        if ui.btn(crate::tr!("Ukázat originál ve složce", "Show the original in its folder")).clicked() {
                            reveal = Some(it.path.clone());
                        }
                        if !running && ui.btn(crate::tr!("Odebrat z fronty", "Remove from the queue")).clicked() {
                            remove = Some(i);
                        }
                    });
                }
            });
        });
        let resp = ui.interact(add, Id::unique("add"), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, crate::tr!("Přidat videa", "Add videos")));
        let h = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.12);
        ui.painter().rect_filled(add, 12.0, lerp_c(card_c(), card_hi(), h));
        ui.painter().text(add.center(), Align2::CENTER_CENTER, icon::PLUS, regular(25.0), text_c());
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(170.0);
            if ui.btn(&icon_text(icon::FILE_PLUS, crate::tr!("Přidat videa", "Add videos"))).clicked() {
                self.pick_files(ctx);
            }
            if ui.btn(&icon_text(icon::FOLDER_PLUS, crate::tr!("Přidat složku", "Add a folder"))).clicked() {
                self.pick_folder(ctx);
            }
        });

        // The selected video in words
        if let Some(it) = self.selected.and_then(|i| self.queue.get(i)) {
            let i = self.selected.unwrap_or(0);
            let x = add.right() + 24.0;
            let w = rect.right() - x;
            let y = rect.top() + 3.0;
            let mid = y + th / 2.0;
            let sub = match &it.probe {
                None => crate::tr!("Načítám...", "Loading...").to_string(),
                Some(Err(_)) => String::new(),
                Some(Ok(p)) => format!("{} · {} fps · {}", size_name(p.width, p.height), fps_round(p.fps_f()), fmt_dur(p.duration)),
            };
            let (status, color) = match (&it.status, &it.probe) {
                (_, Some(Err(e))) => (crate::trf!("Nejde načíst: {e}", "Cannot be read: {e}"), bad()),
                (Status::Done(d), _) => (crate::trf!("Hotovo za {}", "Done in {}", fmt_about(d.secs)), good()),
                (Status::Failed(e), _) => (crate::trf!("Selhalo: {}", "Failed: {}", e.lines().next().unwrap_or("")), bad()),
                (Status::Cancelled, _) => (crate::tr!("Zastaveno", "Stopped").to_string(), warn()),
                _ => (String::new(), muted_c()),
            };
            let three = !status.is_empty();
            let line = |k: f32| mid + if three { (k - 1.0) * 23.0 } else { (k - 0.5) * 22.0 };
            text(ui, pos2(x, line(0.0)), Align2::LEFT_CENTER, &it.name(), semi(16.0), text_c(), w);
            text(ui, pos2(x, line(1.0)), Align2::LEFT_CENTER, &sub, regular(13.5), muted_c(), w);
            // Hovering the text shows everything about the file and how it went.
            let mut full = it.path.display().to_string();
            if let Some(Ok(p)) = &it.probe {
                full.push_str(&format!("\n{}×{} · {} fps · {} · {}-bit", p.width, p.height, fps_text(p.fps_f()), p.codec, p.bit_depth));
            }
            match &it.status {
                Status::Done(d) => full.push_str(&crate::trf!("\n\n{} snímků za {}\n{}", "\n\n{} frames in {}\n{}", d.frames, fmt_dur(d.secs), d.info)),
                Status::Failed(e) => full.push_str(&format!("\n\n{e}")),
                _ => {}
            }
            for n in &it.notes {
                full.push_str(&format!("\n{n}"));
            }
            ui.interact(Rect::from_min_max(pos2(x, y), pos2(x + w, mid + 12.0)), Id::unique("about"), Sense::hover()).on_hover_text(full);
            if three {
                let mut bx = Rect::from_min_max(pos2(x, line(2.0) - 12.0), pos2(rect.right(), line(2.0) + 12.0));
                let g = text(ui, pos2(x, line(2.0)), Align2::LEFT_CENTER, &status, semi(13.0), color, w - 96.0);
                bx.min.x = g.right() + 10.0;
                at(ui, bx, "act", |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().button_padding = vec2(9.0, 2.0);
                        ui.spacing_mut().interact_size.y = 24.0;
                        match &it.status {
                            Status::Done(d) => {
                                if ui.btn(crate::tr!("Ukázat", "Show")).clicked() {
                                    reveal = Some(d.output.clone());
                                }
                            }
                            Status::Failed(_) | Status::Cancelled => {
                                if ui.btn(crate::tr!("Znovu", "Try again")).clicked() {
                                    retry = Some(i);
                                }
                            }
                            _ => {}
                        }
                    });
                });
            }
        }
        let finished = self.queue.iter().filter(|i| !matches!(i.status, Status::Waiting | Status::Running)).count();
        if finished > 1 {
            let b = Rect::from_min_size(pos2(rect.right() - 30.0, rect.top()), vec2(30.0, 30.0));
            if at(ui, b, "clear", |ui| theme::icon_button(ui, icon::BROOM, 30.0, crate::tr!("Vyčistit hotové z fronty", "Clear finished videos from the queue"))).clicked() {
                self.clear_finished();
                return;
            }
        }
        if let Some(p) = reveal {
            hw::reveal(&p);
        }
        if let Some(i) = retry {
            self.queue[i].status = Status::Waiting;
            self.queue[i].notes.clear();
        }
        if let Some(i) = remove {
            self.remove(i);
        } else if let Some(i) = select {
            self.select(i);
        }
    }

    // ---------- cards ----------

    /// "Smoother" (more frames) and "Sharper" (more pixels) share one layout.
    fn step_card(&mut self, ui: &mut Ui, rect: Rect, smooth: bool, t: f32) {
        let plan = self.current_plan();
        let locked = self.running.is_some();
        let kind = if smooth { Kind::Interpolate } else { Kind::Upscale };
        let on = if smooth { self.s.interp.enabled } else { self.s.upscale.enabled };
        let col = if smooth { SMOOTH } else { SHARP };
        let k = ui.ctx().animate_bool_with_time(Id::unique(("card", smooth)), on, 0.18);
        let fill = lerp_c(card_c(), col.fill, k);
        let ink = lerp_c(text_c(), col.ink, k);
        let dim = lerp_c(muted_c(), col.muted, k);
        ui.painter().rect_filled(rect, 16.0, fill);
        let pad = lerp(14.0..=18.0, t);
        let r = rect.shrink2(vec2(18.0, pad));

        // Title and switch
        let title = if smooth { crate::tr!("Plynulejší", "Smoother") } else { crate::tr!("Ostřejší", "Sharper") };
        text(ui, pos2(r.left(), r.top() + 11.0), Align2::LEFT_CENTER, title, semi(15.5), ink, 200.0);
        let sw = Rect::from_min_size(pos2(r.right() - 42.0, r.top() - 1.0), vec2(42.0, 24.0));
        let tip = if smooth { crate::tr!("Víc snímků za sekundu (interpolace)", "More frames per second (interpolation)") } else { crate::tr!("Vyšší rozlišení (upscale)", "Higher resolution (upscaling)") };
        at(ui, sw, if smooth { "sw1" } else { "sw2" }, |ui| {
            ui.add_enabled_ui(!locked, |ui| {
                let v = if smooth { &mut self.s.interp.enabled } else { &mut self.s.upscale.enabled };
                theme::switch(ui, v, Color32::from_rgb(17, 14, 24), title).on_hover_text(tip);
            });
        });

        // What comes out
        let (big, sub) = if smooth { self.smooth_words(plan.as_ref()) } else { self.sharp_words(plan.as_ref()) };
        let short = match &plan {
            Some(p) if smooth && on => crate::trf!("+{:.0} za sekundu", "+{:.0} per second", p.out_fps_f() - p.in_fps.0 as f64 / p.in_fps.1 as f64),
            _ => String::new(),
        };
        let (names, picked, values) = if smooth { self.fps_choices(plan.as_ref()) } else { self.size_choices(plan.as_ref()) };
        let model_h = 24.0;
        let pill_h = lerp(30.0..=34.0, t);
        let model_y = r.bottom() - model_h + 3.0;
        let pill_y = model_y - lerp(6.0..=10.0, t) - pill_h;
        let head = r.top() + 24.0;
        let show_sub = pill_y - head > 74.0;
        let mid = (head + pill_y) / 2.0;
        let size = lerp(32.0..=50.0, t).min((pill_y - head) * 0.72);
        let mut font = size;
        while font > 20.0 && ui.painter().layout_no_wrap(big.clone(), bold(font), ink).size().x > r.width() {
            font -= 2.0;
        }
        if show_sub {
            text(ui, pos2(r.left() - 1.0, mid - 8.0), Align2::LEFT_CENTER, &big, bold(font), ink, r.width());
            text(ui, pos2(r.left(), mid + size * 0.5 + 4.0), Align2::LEFT_CENTER, &sub, regular(14.0), dim, r.width());
        } else {
            let g = text(ui, pos2(r.left() - 1.0, mid), Align2::LEFT_CENTER, &big, bold(font), ink, r.width());
            let room = r.right() - g.right() - 12.0;
            // The full sentence only when it fits; "+24 per second" otherwise.
            let sub = if ui.painter().layout_no_wrap(sub.clone(), regular(13.0), dim).size().x <= room { sub } else { short };
            if room > 60.0 {
                text(ui, pos2(g.right() + 12.0, mid + size * 0.16), Align2::LEFT_CENTER, &sub, regular(13.0), dim, room);
            }
        }

        // Quick choices; "..." opens every option.
        let cols = if on || k > 0.5 {
            PillCol { bg: Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), 30), fg: ink, on_bg: Color32::from_rgb(17, 14, 24), on_fg: Color32::WHITE }
        } else {
            PillCol { bg: card_hi(), fg: text_c(), on_bg: card_hi(), on_fg: text_c() }
        };
        let mut labels: Vec<&str> = names.iter().map(String::as_str).collect();
        labels.push("…");
        let picked = on.then(|| picked.unwrap_or(labels.len() - 1));
        let pr = Rect::from_min_size(pos2(r.left(), pill_y), vec2(r.width(), pill_h));
        let click = at(ui, pr, if smooth { "p1" } else { "p2" }, |ui| ui.add_enabled_ui(!locked, |ui| theme::pills(ui, "p", &labels, picked, cols, pill_h)).inner);
        if let Some(i) = click {
            if i < values.len() {
                if smooth {
                    let s = &mut self.s.interp;
                    (s.enabled, s.mode, s.target_fps) = (true, FpsMode::TargetFps, values[i].0 as f64);
                } else {
                    let s = &mut self.s.upscale;
                    (s.enabled, s.target, s.width, s.height, s.keep_aspect) = (true, UpscaleTarget::Resolution, values[i].0, values[i].1, true);
                }
            } else {
                self.toggle_pop(if smooth { Pop::Smooth } else { Pop::Sharp });
            }
        }

        // Model
        let id = if smooth { &self.s.interp.model } else { &self.s.upscale.model };
        let have = self.models.iter().any(|m| m.kind == kind);
        let name = match self.model(id) {
            Some(m) => m.name.clone(),
            None if have => crate::tr!("Vyber model", "Choose a model").into(),
            None => crate::tr!("Stáhnout model", "Download a model").into(),
        };
        let pop = if smooth { Pop::SmoothModel } else { Pop::SharpModel };
        let mr = Rect::from_min_size(pos2(r.left(), model_y), vec2(r.width(), model_h));
        let open = self.pop == Some(pop);
        let c = at(ui, mr, if smooth { "m1" } else { "m2" }, |ui| ui.add_enabled_ui(!locked, |ui| theme::menu_row(ui, "m", &name, ink, open)).inner);
        if c.clicked() {
            if have {
                self.toggle_pop(pop);
            } else {
                self.models_tab = !smooth as usize;
                self.show_models = true;
            }
        }
    }

    pub fn toggle_pop(&mut self, p: Pop) {
        self.pop = if self.pop == Some(p) { None } else { Some(p) };
    }

    fn smooth_words(&self, plan: Option<&Plan>) -> (String, String) {
        let s = &self.s.interp;
        let Some(p) = plan else {
            return match s.mode {
                _ if !s.enabled => (crate::tr!("Vypnuto", "Off").into(), crate::tr!("snímky zůstanou, jak jsou", "frames stay as they are").into()),
                FpsMode::Multiplier => (format!("×{}", fps_text(s.multiplier)), crate::tr!("víc snímků než originál", "as many frames as the original").into()),
                FpsMode::TargetFps => (format!("{} fps", fps_text(s.target_fps)), crate::tr!("pro každé video", "for every video").into()),
            };
        };
        let (a, b) = (p.in_fps.0 as f64 / p.in_fps.1 as f64, p.out_fps_f());
        let new = (b - a).round() as i64;
        let sub = match new {
            _ if !s.enabled => crate::tr!("beze změny", "not changed").into(),
            ..=0 => crate::tr!("méně snímků než originál", "no more frames than the original").into(),
            1 => crate::tr!("1 nový snímek každou sekundu", "1 new frame every second").into(),
            2..=4 => crate::trf!("{new} nové snímky každou sekundu", "{new} new frames every second"),
            _ => crate::trf!("{new} nových snímků každou sekundu", "{new} new frames every second"),
        };
        (format!("{} fps", fps_round(b)), sub)
    }

    fn sharp_words(&self, plan: Option<&Plan>) -> (String, String) {
        let s = &self.s.upscale;
        let Some(p) = plan else {
            return match s.target {
                _ if !s.enabled => (crate::tr!("Vypnuto", "Off").into(), crate::tr!("rozlišení zůstane, jak je", "the resolution stays as it is").into()),
                UpscaleTarget::Resolution => (size_name(s.width, s.height), crate::tr!("pro každé video", "for every video").into()),
                UpscaleTarget::Factor => (format!("×{}", fps_text(s.factor)), crate::tr!("širší a vyšší obraz", "wider and taller").into()),
                UpscaleTarget::ModelNative => (format!("×{}", self.up_scale().unwrap_or(2)), crate::tr!("širší a vyšší obraz", "wider and taller").into()),
            };
        };
        let (w, h) = p.out_size();
        let r = (w as f64 * h as f64) / (p.in_size.0 as f64 * p.in_size.1 as f64);
        let r = if r >= 10.0 { r.round() } else { (r * 10.0).round() / 10.0 };
        let sub = match r {
            _ if !s.enabled => crate::tr!("beze změny", "not changed").into(),
            r if r > 1.0 => crate::trf!("{}× víc pixelů", "{}× more pixels", fps_text(r)),
            1.0 => crate::tr!("stejně velké jako originál", "same size as the original").into(),
            _ => crate::tr!("menší než originál", "smaller than the original").into(),
        };
        (size_name(w, h), sub)
    }

    /// Four useful frame rates for this video: labels, the active one, values.
    fn fps_choices(&self, plan: Option<&Plan>) -> (Vec<String>, Option<usize>, Vec<(u32, u32)>) {
        let src = plan.map_or(24.0, |p| p.in_fps.0 as f64 / p.in_fps.1 as f64);
        let mut v: Vec<u32> = [48, 60, 120, 240, 480, 960].into_iter().filter(|f| *f as f64 >= src * 1.45).take(4).collect();
        if v.is_empty() {
            v.push(960);
        }
        let s = &self.s.interp;
        let now = match plan {
            Some(p) => p.out_fps_f(),
            None if s.mode == FpsMode::TargetFps => s.target_fps,
            None => 0.0,
        };
        let on = v.iter().position(|f| (now / *f as f64 - 1.0).abs() < 0.0015);
        (v.iter().map(|f| f.to_string()).collect(), on, v.into_iter().map(|f| (f, 0)).collect())
    }

    fn size_choices(&self, plan: Option<&Plan>) -> (Vec<String>, Option<usize>, Vec<(u32, u32)>) {
        let (iw, ih) = plan.map_or((1280, 720), |p| p.in_size);
        let mut v: Vec<_> = SIZES.iter().filter(|s| s.1 as f64 > iw.max(ih) as f64 * 1.05 && s.2 as f64 > iw.min(ih) as f64 * 1.05).take(4).collect();
        if v.is_empty() {
            v.push(&SIZES[6]);
        }
        let s = &self.s.upscale;
        let now = match plan {
            Some(p) => size_name(p.out_size().0, p.out_size().1),
            None if s.target == UpscaleTarget::Resolution => size_name(s.width, s.height),
            None => String::new(),
        };
        (v.iter().map(|s| s.0.to_string()).collect(), v.iter().position(|s| s.0 == now), v.iter().map(|s| (s.1, s.2)).collect())
    }

    fn save_card(&mut self, ui: &mut Ui, rect: Rect, t: f32) {
        ui.painter().rect_filled(rect, 16.0, card_c());
        let r = rect.shrink2(vec2(18.0, lerp(13.0..=18.0, t)));
        if self.running.is_some() {
            return self.running_card(ui, r, t);
        }
        text(ui, pos2(r.left(), r.top() + 10.0), Align2::LEFT_CENTER, crate::tr!("Uložit", "Save"), semi(15.5), text_c(), 120.0);
        let row_h = lerp(24.0..=27.0, t);
        let compact = rect.height() < 128.0;
        let (secs, n, timed) = self.queue_time();
        let est = self.current_plan().map(|p| pipeline::estimate(&self.s, &self.sys, &p, self.model(&self.s.upscale.model), self.model(&self.s.interp.model)));
        let over = est.is_some_and(|e| self.memory_over(&e));

        // Details button, amber when something needs attention
        let b = Rect::from_min_size(pos2(r.right() - 26.0, r.top() - 4.0), vec2(28.0, 28.0));
        let warn_now = over || secs > 3.0 * 3600.0;
        if n > 0 {
            let ic = if warn_now { icon::WARNING } else { icon::INFO };
            let resp = ui.interact(b, Id::unique("details"), Sense::click());
            let tip = crate::tr!("Co přesně se bude dít", "What exactly will happen");
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, tip));
            let h = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || self.pop == Some(Pop::Details), 0.12);
            ui.painter().rect_filled(b, 8.0, card_hi().gamma_multiply(h));
            ui.painter().text(b.center(), Align2::CENTER_CENTER, ic, regular(18.0), if warn_now { warn() } else { muted_c() });
            if resp.on_hover_text(tip).clicked() {
                self.toggle_pop(Pop::Details);
            }
        }

        let (big, sub) = if n > 0 && secs > 0.0 && self.any_step() {
            let what = videos(n);
            (fmt_about(secs), if timed { crate::trf!("na {what}", "for {what}") } else { crate::trf!("na {what}, odhad", "for {what}, a guess") })
        } else {
            (String::new(), String::new())
        };
        let rows_top = (r.bottom() - 2.0 * row_h + 3.0).min(r.top() + 130.0);
        if !big.is_empty() {
            let size = if compact { 20.0 } else { lerp(26.0..=34.0, t) };
            let (x, y) = if compact { (r.left() + 76.0, r.top() + 10.0) } else { (r.left() - 1.0, (r.top() + 22.0 + rows_top) / 2.0) };
            let g = text(ui, pos2(x, y), Align2::LEFT_CENTER, &big, bold(size), text_c(), r.width());
            text(ui, pos2(g.right() + 10.0, y + size * 0.14), Align2::LEFT_CENTER, &sub, regular(13.5), muted_c(), r.right() - g.right() - if compact { 40.0 } else { 10.0 });
        } else if !compact {
            let hint = if self.queue.is_empty() { crate::tr!("Čas se ukáže, až přidáš videa", "The time shows up once you add videos") } else { crate::tr!("Teď tu není co počítat", "Nothing to do right now") };
            text(ui, pos2(r.left(), (r.top() + 22.0 + rows_top) / 2.0), Align2::LEFT_CENTER, hint, regular(14.0), muted_c(), r.width());
        }
        for (i, (label, pop)) in [(self.format_words(), Pop::Format), (self.folder_words(), Pop::Folder)].into_iter().enumerate() {
            let rr = Rect::from_min_size(pos2(r.left(), rows_top + i as f32 * row_h), vec2(r.width(), 24.0));
            let open = self.pop == Some(pop);
            if at(ui, rr, if i == 0 { "fmt" } else { "dir" }, |ui| theme::menu_row(ui, "r", &label, text_c(), open)).clicked() {
                self.toggle_pop(pop);
            }
        }
        // A tall window has room for the details right here.
        let spare = Rect::from_min_max(pos2(r.left(), rows_top + 2.0 * row_h + 14.0), r.max);
        if spare.height() > 170.0 && n > 0 {
            ui.painter().hline(spare.x_range(), spare.top() - 5.0, Stroke::new(1.0_f32, card_hi()));
            at(ui, spare, "det", |ui| {
                ui.set_clip_rect(spare.intersect(ui.clip_rect()));
                ui.add_space(8.0);
                self.details(ui);
            });
        }
    }

    fn format_words(&self) -> String {
        let e = &self.s.encode;
        let codec = match e.codec.as_str() {
            "hevc" => "HEVC",
            "av1" => "AV1",
            "h264" => "H.264",
            "prores" => "ProRes",
            _ => return crate::tr!("FFV1, bezztrátově", "FFV1, lossless").into(),
        };
        let q = match e.quality {
            q if q > 88.0 => crate::tr!("nejvyšší kvalita", "highest quality"),
            q if q >= 65.0 => crate::tr!("vysoká kvalita", "high quality"),
            q if q >= 45.0 => crate::tr!("střední kvalita", "medium quality"),
            _ => crate::tr!("malý soubor", "small file"),
        };
        format!("{codec}, {q}")
    }

    fn folder_words(&self) -> String {
        match self.s.output_place {
            OutputPlace::NextToInput => crate::tr!("Vedle originálu", "Next to the original").into(),
            OutputPlace::Downloads => crate::tr!("Stažené soubory", "Downloads folder").into(),
            OutputPlace::Custom => {
                let d = std::path::Path::new(&self.s.output_dir);
                let n = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| self.s.output_dir.clone());
                if n.is_empty() {
                    crate::tr!("Vyber složku", "Choose a folder").into()
                } else {
                    crate::trf!("Složka „{n}“", "\"{n}\" folder")
                }
            }
            OutputPlace::SiblingFolder => {
                let n = self.selected.and_then(|i| self.queue.get(i)).and_then(|i| i.path.parent()).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
                match n {
                    Some(n) => crate::trf!("Složka „{n} Output“", "\"{n} Output\" folder"),
                    None => crate::tr!("Složka „... Output“", "\"... Output\" folder").into(),
                }
            }
        }
    }

    pub fn memory_over(&self, e: &pipeline::Estimate) -> bool {
        let vram = self.sys.gpu(self.sys.resolve_device(self.s.perf.device)).map_or(0, |g| g.vram);
        (e.vram > 0 && vram > 0 && !self.sys.unified_memory && e.vram as f64 > vram as f64 * 0.9) || e.ram as f64 > self.sys.ram as f64 * 0.8
    }

    /// The same card while videos are being processed.
    fn running_card(&mut self, ui: &mut Ui, r: Rect, t: f32) {
        let Some(run) = &self.running else { return };
        let p = &run.prog;
        let (done, total) = (p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed));
        let el = p.started.lock().unwrap().elapsed().as_secs_f64();
        let fps = if el > 0.5 { done as f64 / el } else { 0.0 };
        let left = if fps > 0.0 && total > done { (total - done) as f64 / fps } else { f64::NAN };
        let file_no = self.queue.iter().take(run.idx + 1).filter(|i| !matches!(i.status, Status::Waiting)).count();
        let compact = r.height() < 130.0;
        text(ui, pos2(r.left(), r.top() + 10.0), Align2::LEFT_CENTER, crate::tr!("Pracuji", "Working"), semi(15.5), text_c(), 120.0);
        text(ui, pos2(r.right(), r.top() + 10.0), Align2::RIGHT_CENTER, &crate::trf!("video {file_no} z {}", "video {file_no} of {}", self.queue.len()), regular(13.5), muted_c(), 160.0);
        let size = lerp(24.0..=34.0, t);
        let y = r.top() + lerp(38.0..=52.0, t);
        let stage = p.stage.lock().unwrap().clone();
        if left.is_finite() && done > 8 {
            let g = text(ui, pos2(r.left() - 1.0, y), Align2::LEFT_CENTER, &fmt_about(left), bold(size), text_c(), r.width());
            text(ui, pos2(g.right() + 10.0, y + size * 0.14), Align2::LEFT_CENTER, crate::tr!("do konce videa", "left for this video"), regular(13.5), muted_c(), r.right() - g.right() - 10.0);
        } else {
            text(ui, pos2(r.left(), y), Align2::LEFT_CENTER, &stage, semi(16.0), text_c(), r.width());
        }
        let mut lines = vec![crate::trf!("{done} z {total} snímků, {fps:.1} za sekundu", "{done} of {total} frames, {fps:.1} per second")];
        let notes = p.notes.lock().unwrap().clone();
        if !compact {
            let batch = self.batch_started.map_or(0.0, |b| b.elapsed().as_secs_f64());
            lines.push(crate::trf!("běží {}, celá fronta {}", "running {}, whole queue {}", fmt_dur(el), fmt_dur(batch)));
        }
        if r.height() > 200.0 {
            lines.extend(self.memory_lines());
            lines.extend(notes.iter().cloned());
        }
        let mut ly = y + size * 0.5 + lerp(10.0..=16.0, t);
        for l in &lines {
            let g = text(ui, pos2(r.left(), ly), Align2::LEFT_CENTER, l, regular(13.0), muted_c(), r.width());
            ly = g.bottom() + 9.0;
        }
        let row = Rect::from_min_max(pos2(r.left(), r.bottom() - 21.0), pos2(r.right(), r.bottom() + 3.0));
        text(ui, row.left_center(), Align2::LEFT_CENTER, crate::tr!("Zastavit po tomhle videu", "Stop after this video"), semi(13.5), text_c(), r.width() - 60.0);
        at(ui, Rect::from_min_size(pos2(row.right() - 42.0, row.top()), vec2(42.0, 24.0)), "after", |ui| {
            theme::switch(ui, &mut self.stop_after, accent(), crate::tr!("Zastavit po tomhle videu", "Stop after this video"));
        });
        let tip = self.memory_lines().into_iter().chain(notes).collect::<Vec<_>>().join("\n");
        ui.interact(Rect::from_min_max(r.min, pos2(r.right(), row.top())), Id::unique("run-info"), Sense::hover()).on_hover_text(tip);
    }

    /// What the app and the computer use right now.
    pub fn memory_lines(&self) -> Vec<String> {
        let m = self.mem_now;
        let mut v = vec![crate::trf!("RAM: appka {}, volno {} z {}", "RAM: app {}, free {} of {}", hw::fmt_bytes(m.ram_app), hw::fmt_bytes(m.ram_free), hw::fmt_bytes(m.ram_total))];
        if let Some(x) = m.vram {
            v.push(if m.vram_is_process { crate::trf!("Paměť GPU: appka {}", "GPU memory: app {}", hw::fmt_bytes(x)) } else { crate::trf!("Paměť GPU: celkem {}", "GPU memory: total {}", hw::fmt_bytes(x)) });
        }
        let mut load = crate::trf!("Vytížení: CPU {:.0} %", "Load: CPU {:.0} %", m.cpu_app);
        if let Some(g) = m.gpu {
            load.push_str(&format!(", GPU {g:.0} %"));
        }
        v.push(load);
        v
    }

    // ---------- start ----------

    fn start_button(&mut self, ui: &mut Ui, rect: Rect, ctx: &egui::Context) {
        enum Do {
            Start,
            Stop,
            Setup,
            Add,
            Show(std::path::PathBuf),
            Nothing,
        }
        let ready = self.queue.iter().filter(|i| matches!(i.status, Status::Waiting) && !matches!(i.probe, Some(Err(_)))).count();
        let last = self.queue.iter().rev().find_map(|i| if let Status::Done(d) = &i.status { Some(d.output.clone()) } else { None });
        let (act, label) = if self.running.is_some() {
            (Do::Stop, crate::tr!("Zastavit", "Stop").to_string())
        } else if self.no_models() || self.no_ffmpeg() {
            (Do::Setup, crate::tr!("Stáhnout modely", "Get AI models").into())
        } else if ready > 0 && !self.any_step() {
            (Do::Nothing, crate::tr!("Zapni aspoň jeden krok", "Turn on a step first").into())
        } else if ready > 0 {
            (Do::Start, crate::trf!("Spustit {}", "Start {}", videos(ready)))
        } else if let Some(p) = last {
            (Do::Show(p), crate::tr!("Ukázat výsledek", "Show the result").into())
        } else {
            (Do::Add, crate::tr!("Přidat videa", "Add videos").into())
        };
        let off = matches!(act, Do::Nothing);
        let resp = ui.interact(rect, Id::unique("start"), if off { Sense::hover() } else { Sense::click() });
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, !off, &label));
        let r = theme::press_rect(ui, &resp, rect);
        let size: f32 = if label.chars().count() > 16 { 20.0 } else { 26.0 };
        let c = pos2(r.right() - 40.0, r.center().y);
        let x = r.left() + 24.0;
        match &act {
            Do::Stop => {
                // The button is the progress bar at the same time.
                let f = self.progress();
                let h = ctx.animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);
                ui.painter().rect_filled(r, 16.0, lerp_c(Color32::from_rgb(44, 34, 62), Color32::from_rgb(62, 49, 86), h));
                if f > 0.0 {
                    let clip = Rect::from_min_max(r.min, pos2(r.left() + r.width() * f, r.bottom()));
                    gradient_rect(ctx, &ui.painter().with_clip_rect(clip.intersect(ui.clip_rect())), r, 16, Color32::from_gray(205));
                }
                text(ui, pos2(x, r.center().y), Align2::LEFT_CENTER, &label, bold(26.0), Color32::WHITE, 170.0);
                text(ui, pos2(c.x - 26.0, r.center().y), Align2::RIGHT_CENTER, &format!("{:.0} %", (f * 100.0).floor()), bold(18.0), Color32::WHITE, 80.0);
                theme::stop_icon(ui.painter(), c, 25.0, Color32::WHITE);
            }
            Do::Nothing => {
                ui.painter().rect_filled(r, 16.0, card_c());
                text(ui, pos2(x, r.center().y), Align2::LEFT_CENTER, &label, bold(size.min(20.0)), muted_c(), r.width() - 48.0);
            }
            _ => {
                gradient_rect(ctx, ui.painter(), r, 16, theme::hover_tint(ui, &resp));
                text(ui, pos2(x, r.center().y), Align2::LEFT_CENTER, &label, bold(size), Color32::WHITE, r.width() - 100.0);
                match &act {
                    Do::Start => theme::play_icon(ui.painter(), c, 27.0, Color32::WHITE),
                    Do::Setup => drop(ui.painter().text(c, Align2::CENTER_CENTER, icon::DOWNLOAD_SIMPLE, regular(28.0), Color32::WHITE)),
                    Do::Show(_) => drop(ui.painter().text(c, Align2::CENTER_CENTER, icon::FOLDER_OPEN, regular(28.0), Color32::WHITE)),
                    _ => drop(ui.painter().text(c, Align2::CENTER_CENTER, icon::PLUS, regular(28.0), Color32::WHITE)),
                }
            }
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(rect.expand(2.0), 18.0, Stroke::new(2.0_f32, text_c()), StrokeKind::Outside);
        }
        if resp.clicked() {
            match act {
                Do::Start => self.start_batch(ctx),
                Do::Stop => self.stop(),
                Do::Setup => self.show_setup = true,
                Do::Add => self.pick_files(ctx),
                Do::Show(p) => hw::reveal(&p),
                Do::Nothing => {}
            }
        }
    }

    // ---------- messages ----------

    fn toast(&mut self, ctx: &egui::Context, over: Rect) {
        let Some((msg, color, since)) = &self.message else { return };
        let age = since.elapsed().as_secs_f32();
        if age > TOAST_SECS {
            self.message = None;
            return;
        }
        let a = (age / 0.15).min((TOAST_SECS - age) / 0.25).clamp(0.0, 1.0);
        if a < 1.0 {
            ctx.request_repaint();
        }
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("toast")));
        let bg = Color32::from_rgb(20, 16, 28);
        let g = p.layout(msg.clone(), semi(14.0), theme::ensure_contrast(*color, bg, 6.0), (over.width() - 80.0).min(640.0));
        let c = pos2(over.center().x, over.top() + 34.0 + g.size().y / 2.0 - 8.0 * (1.0 - a));
        let r = Rect::from_center_size(c, g.size() + vec2(34.0, 22.0));
        p.add(RectShape::filled(r, 13.0, bg.gamma_multiply(a)));
        p.rect_stroke(r, 13.0, Stroke::new(1.0_f32, Color32::from_white_alpha((36.0 * a) as u8)), StrokeKind::Inside);
        p.galley_with_override_text_color(c - g.size() / 2.0, g, theme::ensure_contrast(*color, bg, 6.0).gamma_multiply(a));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_have_short_names() {
        assert_eq!(size_name(3840, 2160), "4K");
        assert_eq!(size_name(3840, 1600), "4K");
        assert_eq!(size_name(2160, 3840), "4K");
        assert_eq!(size_name(1920, 800), "1080p");
        assert_eq!(size_name(1440, 1080), "1080p");
        assert_eq!(size_name(640, 360), "640×360");
        assert_eq!(size_name(5120, 2880), "5120×2880");
    }

    #[test]
    fn frame_rates_and_times_read_naturally() {
        assert_eq!(fps_round(60000.0 / 1001.0), "60");
        assert_eq!(fps_round(24000.0 / 1001.0), "24");
        assert_eq!(fps_round(12.5), "12.5");
        assert_eq!(fmt_t(63.25, 90.0), "1:03.3");
        assert_eq!(fmt_t(59.98, 90.0), "1:00.0");
        assert_eq!(fmt_t(250.0, 1420.0), "4:10");
        assert_eq!(fmt_about(48.0 * 60.0), "48 min");
        assert_eq!(fmt_about(2.0 * 3600.0 + 600.0), "2 h 10 min");
    }
}
