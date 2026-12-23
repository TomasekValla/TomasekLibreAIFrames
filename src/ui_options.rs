// Every option: the panels that open beside the cards, and the settings window.
use crate::app::{fps_text, App, Pop};
use crate::backend;
use crate::ffmpeg::{self, Engine};
use crate::hw;
use crate::models::{Content, Kind};
use crate::pipeline;
use crate::settings::*;
use crate::theme::{self, *};
use crate::ui_main::SIZES;
use crate::update::UpdateState;
use egui::{pos2, vec2, Id, Rect, RichText, Ui};

/// A dialog in the middle of the window. Returns false once it was closed.
pub fn dialog(ctx: &egui::Context, id: &str, title: &str, size: egui::Vec2, closable: bool, add: impl FnOnce(&mut Ui)) -> bool {
    let screen = ctx.content_rect();
    let size = size.min(screen.size() - vec2(48.0, 48.0));
    let mut open = true;
    let frame = egui::Frame::new().fill(card_c()).corner_radius(20).inner_margin(22).stroke(egui::Stroke::new(1.0_f32, if is_dark() { card_hi() } else { egui::Color32::TRANSPARENT }));
    let r = egui::Modal::new(Id::unique(id)).backdrop_color(egui::Color32::from_black_alpha(if is_dark() { 150 } else { 90 })).frame(frame).show(ctx, |ui| {
        ui.set_width(size.x - 44.0);
        ui.set_height(size.y - 44.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).font(bold(20.0)));
            if closable {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::icon_button(ui, icon::X, 32.0, crate::tr!("Zavřít (Esc)", "Close (Esc)")).clicked() {
                        open = false;
                    }
                });
            }
        });
        ui.add_space(6.0);
        add(ui);
    });
    if closable && r.should_close() {
        open = false;
    }
    open
}

/// A row of plain choices.
fn choose<T: PartialEq + Copy>(ui: &mut Ui, id: &str, value: &mut T, options: &[(T, &str)]) -> bool {
    let names: Vec<&str> = options.iter().map(|o| o.1).collect();
    let on = options.iter().position(|o| o.0 == *value);
    match theme::pills(ui, id, &names, on, pill_plain(), 30.0) {
        Some(i) if options[i].0 != *value => {
            *value = options[i].0;
            true
        }
        _ => false,
    }
}

/// Free number next to a label.
fn number(ui: &mut Ui, label: &str, w: egui::DragValue<'_>) -> egui::Response {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).font(semi(13.5)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.add_sized(vec2(110.0, 28.0), w)).inner
    })
    .inner
}

impl App {
    // ---------- presets ----------

    /// The best installed models for a kind of video (ranking order), or the fastest ones.
    fn preset_models(&self, content: Content, fast: bool) -> (Option<String>, Option<String>) {
        let best = |kind: Kind, want: &[Content]| -> Option<String> {
            let mut list: Vec<_> = self.models.iter().filter(|m| m.kind == kind && want.contains(&m.content)).collect();
            // Best quality among models that are fast enough for video; the slowest only if nothing else exists.
            if list.iter().any(|m| m.speed >= 2) {
                list.retain(|m| m.speed >= 2);
            }
            if fast {
                list.sort_by(|a, b| b.speed.cmp(&a.speed).then(b.quality.unwrap_or(0.0).total_cmp(&a.quality.unwrap_or(0.0))));
            }
            list.first().map(|m| m.id.clone())
        };
        let up: &[Content] = match content {
            Content::RealLife => &[Content::RealLife, Content::Any],
            Content::Anime => &[Content::Anime, Content::Any],
            Content::Any => &[Content::Anime, Content::RealLife, Content::Any],
        };
        (best(Kind::Interpolate, &[Content::Any, Content::Anime, Content::RealLife]), best(Kind::Upscale, up))
    }

    /// The preset in use, as long as nobody picked other models since.
    pub fn active_preset(&self) -> Option<(Content, bool)> {
        self.preset.filter(|(c, f)| {
            let (it, up) = self.preset_models(*c, *f);
            it.is_none_or(|m| m == self.s.interp.model) && up.is_none_or(|m| m == self.s.upscale.model)
        })
    }

    pub fn apply_preset(&mut self, content: Content, fast: bool) {
        let (it, up) = self.preset_models(content, fast);
        if let Some(m) = it {
            self.s.interp.model = m;
        }
        if let Some(m) = up {
            self.s.upscale.model = m;
        }
        self.s.interp.scene_detect = true;
        self.s.interp.cut_threshold = 0.2;
        self.s.interp.dedupe = content != Content::RealLife;
        if fast {
            self.s.encode.speed = Speed::Fast;
        } else if self.preset.is_some_and(|p| p.1) {
            // Coming back from "Fast", which had lowered it.
            self.s.encode.speed = Speed::Quality;
        }
        self.preset = Some((content, fast));
    }

    // ---------- panels ----------

    /// The panel of one card, to its left.
    pub fn popover(&mut self, ctx: &egui::Context, pop: Pop, anchor: Rect) {
        let screen = ctx.content_rect().shrink(10.0);
        let width = if matches!(pop, Pop::SmoothModel | Pop::SharpModel) { 430.0 } else { 390.0 };
        let id = Id::unique(("popover", pop as u8));
        // Keep it inside the window: its height is known from the last frame.
        let h = ctx.data(|d| d.get_temp::<f32>(id)).unwrap_or(400.0);
        let y = anchor.top().min(screen.bottom() - h).max(screen.top());
        let r = egui::Area::new(id).order(egui::Order::Foreground).pivot(egui::Align2::RIGHT_TOP).fixed_pos(pos2(anchor.left() - 10.0, y)).show(ctx, |ui| {
            // An area remembers its last size; the next panel may need more.
            ui.set_max_height(screen.height());
            egui::Frame::new().fill(card_c()).corner_radius(16).inner_margin(16).shadow(ui.visuals().popup_shadow).stroke(egui::Stroke::new(1.0_f32, if is_dark() { card_hi() } else { egui::Color32::TRANSPARENT })).show(ui, |ui| {
                ui.set_width(width - 32.0);
                egui::ScrollArea::vertical().max_height(screen.height() - 34.0).show(ui, |ui| {
                    ui.set_width(width - 32.0);
                    ui.spacing_mut().item_spacing.y = 7.0;
                    let locked = self.running.is_some() && pop != Pop::Details;
                    if locked {
                        ui.label(small(crate::tr!("Změny platí až od dalšího videa.", "Changes apply from the next video on.")));
                    }
                    match pop {
                        Pop::Smooth => self.smooth_options(ui),
                        Pop::Sharp => self.sharp_options(ui),
                        Pop::SmoothModel => self.model_list(ui, Kind::Interpolate),
                        Pop::SharpModel => self.model_list(ui, Kind::Upscale),
                        Pop::Format => self.format_options(ui),
                        Pop::Folder => self.folder_options(ui),
                        Pop::Details => {
                            ui.label(head(crate::tr!("Co se bude dít", "What will happen")));
                            self.details(ui);
                        }
                    }
                });
            });
        });
        let nh = r.response.rect.height();
        if (nh - h).abs() > 0.5 {
            ctx.data_mut(|d| d.insert_temp(id, nh));
            ctx.request_repaint();
        }
    }

    fn smooth_options(&mut self, ui: &mut Ui) {
        ui.label(head(crate::tr!("Plynulejší: všechny volby", "Smoother: all options")));
        let s = &mut self.s.interp;
        choose(ui, "mode", &mut s.mode, &[(FpsMode::TargetFps, crate::tr!("Cílové fps", "Target fps")), (FpsMode::Multiplier, crate::tr!("Násobek", "Multiply"))]);
        match s.mode {
            FpsMode::Multiplier => {
                choose(ui, "mul", &mut s.multiplier, &[(2.0, "×2"), (3.0, "×3"), (4.0, "×4"), (6.0, "×6"), (8.0, "×8"), (16.0, "×16")]);
                number(ui, crate::tr!("Vlastní násobek", "Any multiple"), egui::DragValue::new(&mut s.multiplier).range(0.01..=100000.0).speed(0.05).prefix("×").custom_formatter(|v, _| fps_text(v)));
            }
            FpsMode::TargetFps => {
                choose(ui, "fps", &mut s.target_fps, &[(48.0, "48"), (60.0, "60"), (120.0, "120"), (144.0, "144"), (240.0, "240")]);
                number(ui, crate::tr!("Vlastní fps", "Any frame rate"), egui::DragValue::new(&mut s.target_fps).range(0.01..=1_000_000.0).speed(0.5).suffix(" fps").custom_formatter(|v, _| fps_text(v)));
            }
        }
        ui.add_space(4.0);
        theme::toggle_row(ui, &mut s.dedupe, crate::tr!("Přeskočit držené snímky", "Skip held frames"), crate::tr!("Anime drží každou kresbu 2 až 3 snímky. Tohle pohyb rozloží rovnoměrně, místo aby poskakoval.", "Anime holds each drawing for 2 to 3 frames. This spreads the motion evenly instead of in jumps."));
        theme::toggle_row(ui, &mut s.scene_detect, crate::tr!("Nemíchat přes střih", "Don't blend across cuts"), "");
        if s.scene_detect {
            theme::slider_row(ui, crate::tr!("Citlivost střihu", "Cut threshold"), egui::Slider::new(&mut s.cut_threshold, 0.05..=0.6).max_decimals(2))
                .on_hover_text(crate::tr!("Jak moc se musí obraz změnit, aby šlo o střih. Vyšší = méně střihů. 0,2 sedí na většinu videí.", "How much the picture must change to count as a cut. Higher = fewer cuts. 0.2 fits most videos."));
        }
        tile_rows(ui, &mut s.tile, &mut s.tile_overlap);
        self.order_options(ui);
    }

    fn sharp_options(&mut self, ui: &mut Ui) {
        ui.label(head(crate::tr!("Ostřejší: všechny volby", "Sharper: all options")));
        let scale = self.up_scale();
        let err = self.scales.get(&self.s.upscale.model).and_then(|r| r.as_ref().err().cloned()).filter(|e| e != "detecting...");
        let s = &mut self.s.upscale;
        choose(ui, "target", &mut s.target, &[(UpscaleTarget::Resolution, crate::tr!("Rozlišení", "Resolution")), (UpscaleTarget::Factor, crate::tr!("Násobek", "Factor")), (UpscaleTarget::ModelNative, crate::tr!("Podle modelu", "As the model"))]);
        match s.target {
            UpscaleTarget::ModelNative => {
                ui.label(muted(match scale {
                    Some(k) => crate::trf!("Vybraný model zvětšuje {k}×.", "The selected model enlarges {k}×."),
                    None => crate::tr!("Zjišťuji, kolikrát model zvětšuje...", "Finding out how much the model enlarges...").into(),
                }));
            }
            UpscaleTarget::Factor => {
                choose(ui, "factor", &mut s.factor, &[(1.5, "×1.5"), (2.0, "×2"), (3.0, "×3"), (4.0, "×4"), (8.0, "×8")]);
                number(ui, crate::tr!("Vlastní násobek", "Any factor"), egui::DragValue::new(&mut s.factor).range(0.1..=64.0).speed(0.05).prefix("×").custom_formatter(|v, _| fps_text(v)));
            }
            UpscaleTarget::Resolution => {
                let names: Vec<&str> = SIZES.iter().skip(1).map(|x| x.0).collect();
                let on = SIZES.iter().skip(1).position(|x| x.1 == s.width && x.2 == s.height);
                if let Some(i) = theme::pills(ui, "res", &names, on, pill_plain(), 30.0) {
                    (s.width, s.height) = (SIZES[i + 1].1, SIZES[i + 1].2);
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(crate::tr!("Vlastní", "Any size")).font(semi(13.5)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_sized(vec2(92.0, 28.0), egui::DragValue::new(&mut s.height).range(2..=65536).suffix(" px"));
                        ui.label("×");
                        ui.add_sized(vec2(92.0, 28.0), egui::DragValue::new(&mut s.width).range(2..=65536).suffix(" px"));
                    });
                });
                theme::toggle_row(ui, &mut s.keep_aspect, crate::tr!("Zachovat poměr stran", "Keep the proportions"), crate::tr!("Obraz se do rozlišení vejde bez deformace. Videa na výšku se otočí sama.", "The picture fits inside without stretching. Portrait videos are handled too."));
            }
        }
        if let Some(e) = err {
            ui.label(RichText::new(crate::trf!("Chyba modelu: {e}", "Model error: {e}")).color(bad()));
        }
        ui.add_space(4.0);
        let s = &mut self.s.upscale;
        tile_rows(ui, &mut s.tile, &mut s.tile_overlap);
        self.order_options(ui);
    }

    fn order_options(&mut self, ui: &mut Ui) {
        if !(self.s.upscale.enabled && self.s.interp.enabled) {
            return;
        }
        theme::group(ui, crate::tr!("Co dřív", "Which goes first"));
        for (o, t, d) in [
            (Order::Auto, crate::tr!("Automaticky", "Automatic"), crate::tr!("Vybere rychlejší pořadí pro každé video.", "Picks the faster order for each video.")),
            (Order::UpscaleFirst, crate::tr!("Nejdřív zvětšit", "Upscale first"), crate::tr!("Obvykle rychlejší s těžkými modely.", "Usually faster with heavy models.")),
            (Order::InterpolateFirst, crate::tr!("Nejdřív nové snímky", "New frames first"), crate::tr!("Lepší pro obří rozlišení, kde by došla paměť.", "Better for huge sizes that would run out of memory.")),
        ] {
            if theme::option_row(ui, self.s.order == o, t, "", d).clicked() {
                self.s.order = o;
            }
        }
    }

    fn format_options(&mut self, ui: &mut Ui) {
        let caps = self.caps.clone();
        let first = caps.as_ref().and_then(|c| ffmpeg::ladder(&self.s, c).first().copied());
        ui.label(head(crate::tr!("Formát a kvalita", "Format and quality")));
        let e = &mut self.s.encode;
        let names = ["HEVC", "AV1", "H.264", "ProRes", "FFV1"];
        let on = ffmpeg::CODECS.iter().position(|c| c.0 == e.codec);
        if let Some(i) = theme::pills(ui, "codec", &names, on, pill_plain(), 30.0) {
            e.codec = ffmpeg::CODECS[i].0.into();
        }
        ui.label(small(match e.codec.as_str() {
            "hevc" => crate::tr!("Malé soubory, přehraje skoro všechno. Dobrá volba pro většinu videí.", "Small files, plays almost everywhere. A good choice for most videos."),
            "av1" => crate::tr!("Nejmenší soubory, potřebuje novější zařízení.", "The smallest files, needs newer devices."),
            "h264" => crate::tr!("Přehraje úplně všechno, soubory jsou větší.", "Plays on everything, files are larger."),
            "prores" => crate::tr!("Pro střih v editoru, velké soubory.", "For video editing, large files."),
            _ => crate::tr!("Bezztrátové: dokonalá kvalita, obří soubory.", "Lossless: perfect quality, huge files."),
        }));
        if !ffmpeg::containers(&e.codec).contains(&e.container.as_str()) {
            e.container = ffmpeg::containers(&e.codec)[0].into();
        }
        if e.codec != "ffv1" {
            let r = theme::slider_row(ui, crate::tr!("Kvalita", "Quality"), egui::Slider::new(&mut e.quality, 0.0..=100.0).step_by(1.0).fixed_decimals(0));
            if let Some((_, enc)) = first {
                let (v, unit) = ffmpeg::native_quality(enc, e.quality);
                r.on_hover_text(format!("{unit} {v} ({enc})"));
            }
            if e.quality > 90.0 {
                ui.label(RichText::new(crate::tr!("Nad 90 jsou soubory obří a přehrávání může sekat.", "Above 90 the files are huge and playback may stutter.")).small().color(warn()));
            }
        }
        theme::group(ui, crate::tr!("Rychlost ukládání", "Encoding speed"));
        choose(ui, "speed", &mut e.speed, &[(Speed::Fast, crate::tr!("Rychlá", "Fast")), (Speed::Balanced, crate::tr!("Střední", "Balanced")), (Speed::Quality, crate::tr!("Nejlepší kvalita", "Best quality"))]);
        theme::group(ui, crate::tr!("Zvuk", "Audio"));
        choose(ui, "audio", &mut e.audio, &[(AudioMode::Copy, crate::tr!("Originál", "Original")), (AudioMode::Aac, "AAC"), (AudioMode::Opus, "Opus"), (AudioMode::None, crate::tr!("Žádný", "None"))]);
        if matches!(e.audio, AudioMode::Aac | AudioMode::Opus) {
            number(ui, crate::tr!("Datový tok zvuku", "Audio bit rate"), egui::DragValue::new(&mut e.audio_kbps).range(32..=1024).suffix(" kbps"));
        }
        theme::group(ui, crate::tr!("Typ souboru", "File type"));
        let list = ffmpeg::containers(&e.codec);
        let dotted: Vec<String> = list.iter().map(|c| format!(".{c}")).collect();
        let names: Vec<&str> = dotted.iter().map(String::as_str).collect();
        if let Some(i) = theme::pills(ui, "container", &names, list.iter().position(|c| *c == e.container), pill_plain(), 30.0) {
            e.container = list[i].into();
        }
        if e.container == "mkv" {
            theme::toggle_row(ui, &mut e.copy_subs, crate::tr!("Přenést titulky", "Keep subtitles"), "");
        }
        theme::toggle_row(ui, &mut e.ten_bit, "10-bit", crate::tr!("Jemnější přechody bez pruhů. Když to grafika neumí, appka použije jiný enkodér.", "Smoother gradients. If the GPU cannot do it, the app uses another encoder."));

        theme::group(ui, crate::tr!("Čím se ukládá", "Encoder"));
        let auto = first.map(|f| f.0.label()).unwrap_or("");
        if theme::option_row(ui, e.engine.is_none(), crate::tr!("Automaticky", "Automatic"), auto, "").clicked() {
            e.engine = None;
        }
        for eng in ffmpeg::GPU_ENGINES.iter().copied().chain([Engine::Cpu]) {
            let Some(enc) = eng.encoder(&e.codec) else { continue };
            let (ok, why) = match &caps {
                None => (true, String::new()),
                Some(c) if c.works(enc) => (true, String::new()),
                Some(c) => (eng == Engine::Cpu, c.failed.get(enc).map(|f| f.text()).unwrap_or_else(|| crate::tr!("není k dispozici", "not available").into())),
            };
            ui.add_enabled_ui(ok, |ui| {
                if theme::option_row(ui, e.engine == Some(eng), eng.label(), "", &why).clicked() {
                    e.engine = Some(eng);
                }
            });
        }
        theme::group(ui, crate::tr!("Vlastní parametry FFmpeg", "Extra FFmpeg arguments"));
        ui.add(egui::TextEdit::singleline(&mut e.extra_args).hint_text("-g 240").desired_width(f32::INFINITY));
    }

    fn folder_options(&mut self, ui: &mut Ui) {
        ui.label(head(crate::tr!("Kam ukládat", "Where to save")));
        let s = &mut self.s;
        let mut pick = false;
        let downloads = hw::downloads_dir().display().to_string();
        for (p, t, d) in [
            (OutputPlace::SiblingFolder, crate::tr!("Vlastní složka vedle originálů", "A folder next to the originals"), crate::tr!("Z „Anime“ vznikne „Anime Output“.", "\"Anime\" gets \"Anime Output\".")),
            (OutputPlace::NextToInput, crate::tr!("Stejná složka jako originál", "Same folder as the original"), ""),
            (OutputPlace::Downloads, crate::tr!("Stažené soubory", "Downloads"), downloads.as_str()),
        ] {
            if theme::option_row(ui, s.output_place == p, t, "", d).clicked() {
                s.output_place = p;
            }
        }
        if theme::option_row(ui, s.output_place == OutputPlace::Custom, crate::tr!("Vždycky sem", "Always here"), "", &s.output_dir).clicked() {
            s.output_place = OutputPlace::Custom;
            pick = s.output_dir.is_empty();
        }
        if s.output_place == OutputPlace::Custom {
            pick |= ui.btn(crate::tr!("Vybrat složku...", "Choose a folder...")).clicked();
        }
        if pick {
            match rfd::FileDialog::new().pick_folder() {
                Some(d) => s.output_dir = d.to_string_lossy().into_owned(),
                None if s.output_dir.is_empty() => s.output_place = OutputPlace::SiblingFolder,
                None => {}
            }
        }
        theme::group(ui, crate::tr!("Dovětek za názvem souboru", "Text after the file name"));
        ui.add(egui::TextEdit::singleline(&mut s.output_suffix).hint_text(crate::tr!("automaticky", "automatic")).desired_width(f32::INFINITY));
        if let Some(it) = self.selected.and_then(|i| self.queue.get(i)) {
            if let Some(p) = self.plan_of(it) {
                let out = pipeline::output_path(&self.s, &it.path, &p, it.range);
                ui.label(small(crate::trf!("Vznikne: {}", "Result: {}", out.file_name().unwrap_or_default().to_string_lossy())));
            }
        }
    }

    /// Exactly what happens with the selected video: sizes, steps, memory, time.
    pub fn details(&mut self, ui: &mut Ui) {
        let Some(plan) = self.current_plan() else {
            ui.label(muted(crate::tr!("Vyber video ve frontě.", "Select a video in the queue.")));
            return;
        };
        let up = self.model(&self.s.upscale.model).cloned();
        let it = self.model(&self.s.interp.model).cloned();
        let est = pipeline::estimate(&self.s, &self.sys, &plan, up.as_ref(), it.as_ref());
        let row = |ui: &mut Ui, k: &str, v: &str| {
            ui.horizontal_top(|ui| {
                let w = ui.available_width();
                ui.allocate_ui_with_layout(vec2(w * 0.27, 18.0), egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    ui.set_min_width(w * 0.27);
                    ui.label(RichText::new(k).font(regular(13.0)).color(muted_c()));
                });
                ui.add(egui::Label::new(RichText::new(v).font(semi(13.0))).wrap());
            });
        };
        let (iw, ih) = plan.in_size;
        let (ow, oh) = plan.out_size();
        let in_fps = plan.in_fps.0 as f64 / plan.in_fps.1 as f64;
        row(ui, crate::tr!("Obraz", "Picture"), &format!("{iw}×{ih} → {ow}×{oh}"));
        row(ui, crate::tr!("Rychlost", "Rate"), &format!("{} → {} fps", fps_text(in_fps), fps_text(plan.out_fps_f())));
        row(ui, crate::tr!("Snímky", "Frames"), &format!("{} → {}", plan.in_frames, plan.out_frames));

        let (order, why) = pipeline::resolve_order(&self.s, &plan, up.as_ref(), it.as_ref());
        let mut steps = Vec::new();
        let up_txt = crate::trf!("zvětšení {}×{}", "upscale {}×{}", plan.up_scale, if plan.up_passes > 1 { crate::trf!(" ({} průchody)", " ({} passes)", plan.up_passes) } else { String::new() });
        if plan.up_passes > 0 && (order == Order::UpscaleFirst || !plan.interp) {
            steps.push(up_txt.clone());
        }
        if plan.interp {
            steps.push(crate::trf!("nové snímky {}×", "new frames {}×", fps_text(((plan.out_fps_f() / in_fps) * 100.0).round() / 100.0)));
        }
        if plan.up_passes > 0 && plan.interp && order == Order::InterpolateFirst {
            steps.push(up_txt);
        }
        if plan.final_size.is_some() {
            steps.push(crate::tr!("doladění velikosti", "exact resize").into());
        }
        if !steps.is_empty() {
            row(ui, crate::tr!("Kroky", "Steps"), &steps.join(", "));
        }
        if !why.is_empty() {
            ui.label(small(why));
        }
        let enc = self.caps.as_ref().map(|c| ffmpeg::ladder(&self.s, c)).and_then(|l| l.first().map(|(e, _)| e.label())).unwrap_or("...");
        row(ui, crate::tr!("Uložení", "Encoder"), &format!("{}, {enc}", ffmpeg::codec_label(&self.s.encode.codec)));

        let vram = self.sys.gpu(self.sys.resolve_device(self.s.perf.device)).map_or(0, |g| g.vram);
        let mut mem = Vec::new();
        if est.vram > 0 && !self.sys.unified_memory {
            mem.push(if vram > 0 { crate::trf!("grafika {} z {}", "GPU {} of {}", hw::fmt_bytes(est.vram), hw::fmt_bytes(vram)) } else { crate::trf!("grafika {}", "GPU {}", hw::fmt_bytes(est.vram)) });
        }
        mem.push(crate::trf!("RAM {} z {}", "RAM {} of {}", hw::fmt_bytes(est.ram), hw::fmt_bytes(self.sys.ram)));
        row(ui, crate::tr!("Paměť", "Memory"), &mem.join("\n"));

        let (secs, timed) = pipeline::estimate_time(&self.s, &self.sys, &plan, up.as_ref(), it.as_ref());
        if secs > 0.0 {
            row(ui, crate::tr!("Čas", "Time"), &fmt_about(secs));
        }
        let note = |ui: &mut Ui, t: &str, c: egui::Color32| {
            ui.label(RichText::new(t).font(regular(13.0)).color(c));
        };
        if !timed && secs > 0.0 {
            note(ui, crate::tr!("Čas je hrubý odhad. Přesnější bude po změření rychlosti v Modelech.", "The time is a rough guess. Run the speed test in Models for a better one."), muted_c());
        }
        if secs > 3.0 * 3600.0 {
            note(ui, crate::tr!("To je hodně dlouho. Lehčí model nebo menší rozlišení by to výrazně zrychlily.", "That is very long. A lighter model or a smaller size would be much faster."), warn());
        }
        if self.up_scale().is_none() && self.s.upscale.enabled {
            note(ui, crate::tr!("Zjišťuji, kolikrát model zvětšuje...", "Finding out how much the model enlarges..."), warn());
        }
        if backend::resolve(self.s.perf.ai) == backend::Ai::Cpu {
            note(ui, crate::tr!("AI běží na procesoru, to je pomalé.", "The AI runs on the CPU, which is slow."), warn());
        }
        if est.vram > 0 && vram > 0 && !self.sys.unified_memory && est.vram as f64 > vram as f64 * 0.9 {
            note(ui, crate::tr!("Do paměti grafiky se to nemusí vejít.", "This may not fit into the GPU memory."), warn());
            if ui.btn(crate::tr!("Zpracovat snímky po částech", "Process frames in pieces")).clicked() {
                if self.s.upscale.enabled && self.s.upscale.tile == 0 {
                    self.s.upscale.tile = 512;
                }
                if plan.interp && self.s.interp.tile == 0 {
                    self.s.interp.tile = 1024;
                }
            }
        }
        if est.ram as f64 > self.sys.ram as f64 * 0.8 {
            note(ui, crate::tr!("RAM nemusí stačit. Pomůže menší zásobník snímků v Nastavení, Výkon.", "RAM may not be enough. A smaller frame buffer helps (Settings, Performance)."), warn());
        }
    }

    // ---------- settings window ----------

    pub fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let open = dialog(ctx, "settings", crate::tr!("Nastavení", "Settings"), vec2(640.0, 640.0), true, |ui| {
            let tabs = [crate::tr!("Obecné", "General"), crate::tr!("Výkon", "Performance"), crate::tr!("Tenhle počítač", "This computer")];
            if let Some(i) = theme::pills(ui, "tabs", &tabs, Some(self.settings_tab), pill_plain(), 34.0) {
                self.settings_tab = i;
            }
            ui.add_space(6.0);
            let tab = self.settings_tab;
            egui::ScrollArea::vertical().id_salt(tab).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 9.0;
                ui.set_width(ui.available_width() - 12.0);
                match tab {
                    0 => self.general_settings(ui, ctx),
                    1 => self.performance_settings(ui),
                    _ => self.computer_settings(ui, ctx),
                }
            });
        });
        self.fix_model_choices();
        self.show_settings = open;
    }

    fn general_settings(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let max_zoom = self.max_zoom(ctx);
        let s = &mut self.s;
        theme::group(ui, crate::tr!("Vzhled", "Appearance"));
        choose(ui, "theme", &mut s.theme, &[(ThemeMode::System, crate::tr!("Podle systému", "Same as system")), (ThemeMode::Dark, crate::tr!("Tmavý", "Dark")), (ThemeMode::Light, crate::tr!("Světlý", "Light"))]);
        theme::group(ui, crate::tr!("Jazyk", "Language"));
        if choose(ui, "lang", &mut s.czech, &[(false, "English"), (true, "Čeština")]) {
            crate::i18n::set_english(!s.czech);
        }
        theme::group(ui, crate::tr!("Velikost ovládání", "Interface size"));
        let mut z = (s.ui_scale * 100.0).round();
        if theme::slider_row(ui, crate::tr!("Zvětšení", "Zoom"), egui::Slider::new(&mut z, 75.0..=200.0).step_by(5.0).fixed_decimals(0).suffix(" %")).changed() {
            s.ui_scale = z / 100.0;
        }
        if s.ui_scale > max_zoom + 0.01 {
            let now = max_zoom.max(0.5) * 100.0;
            ui.label(RichText::new(crate::trf!("Do okna se teď vejde nejvíc {now:.0} %. Zvětši okno.", "The window only has room for {now:.0} % now. Make it bigger.")).small().color(warn()));
        } else {
            ui.label(small(crate::tr!("Jde i klávesami Ctrl a + nebo -, Ctrl 0 vrátí 100 %.", "Ctrl with + or - works too, Ctrl 0 goes back to 100 %.")));
        }

        theme::group(ui, crate::tr!("Aktualizace", "Updates"));
        theme::toggle_row(ui, &mut s.update_check, crate::tr!("Hledat novou verzi při spuštění", "Look for a new version at start"), crate::tr!("Jen dotaz na GitHub, nic dalšího se neposílá.", "Only asks GitHub, nothing else is sent."));
        let (mut check, mut update) = (false, None);
        ui.horizontal_wrapped(|ui| {
            ui.label(crate::trf!("Verze {}", "Version {}", crate::update::current_version()));
            match &self.update {
                UpdateState::Checking => drop(ui.label(muted(crate::tr!("kontroluji...", "checking...")))),
                UpdateState::UpToDate => drop(ui.label(RichText::new(crate::tr!("je nejnovější", "is the latest")).color(good()))),
                UpdateState::Error(e) => drop(ui.label(RichText::new(e).color(bad()))),
                UpdateState::Available(info) => {
                    if ui.add(theme::primary_button(&crate::trf!("Aktualizovat na {}", "Update to {}", info.version))).clicked() {
                        update = Some(info.clone());
                    }
                }
                UpdateState::Downloading(_) => {
                    let p = self.update_progress.load(std::sync::atomic::Ordering::Relaxed) as f32 / 10.0;
                    ui.label(muted(crate::trf!("stahuji {p:.0} %", "downloading {p:.0} %")));
                }
                UpdateState::Ready(info, _) => drop(ui.label(muted(crate::trf!("{} se nainstaluje po dokončení fronty", "{} installs when the queue is done", info.version)))),
                _ => {}
            }
            if !matches!(self.update, UpdateState::Checking | UpdateState::Downloading(_) | UpdateState::Available(_) | UpdateState::Ready(..)) {
                check = ui.btn(crate::tr!("Zkontrolovat", "Check now")).clicked();
            }
        });

        theme::group(ui, crate::tr!("Propojení se systémem", "System integration"));
        let mut err = None;
        let id = Id::unique("start-menu");
        // Asking the disk every frame would be wasteful.
        let mut has = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or_else(crate::shell::shortcut_exists);
        ctx.data_mut(|d| d.insert_temp(id, has));
        let label = if cfg!(windows) { crate::tr!("V nabídce Start", "In the Start menu") } else { crate::tr!("V nabídce aplikací", "In the app menu") };
        if theme::toggle_row(ui, &mut has, label, "").changed() {
            err = if has { crate::shell::create_start_shortcut().map(|_| ()) } else { crate::shell::remove_start_shortcut() }.err();
            ctx.data_mut(|d| d.insert_temp(id, crate::shell::shortcut_exists()));
        }
        let s = &mut self.s;
        if theme::toggle_row(ui, &mut s.context_menu, crate::tr!("V nabídce pravého tlačítka u videí", "In the right-click menu of videos"), "").changed() {
            err = crate::shell::set_context_menu(s.context_menu).err();
        }
        if theme::toggle_row(ui, &mut s.open_with, crate::tr!("V nabídce „Otevřít v programu“", "In the \"Open with\" menu"), "").changed() {
            err = crate::shell::set_open_with(s.open_with).err();
        }
        if let Some(e) = err {
            self.notify(e, bad());
        }
        if let Some(info) = update {
            self.start_update(ctx, info);
        } else if check {
            self.check_update(ctx);
        }
    }

    fn performance_settings(&mut self, ui: &mut Ui) {
        if self.running.is_some() {
            ui.label(small(crate::tr!("Změny platí až od dalšího videa.", "Changes apply from the next video on.")));
        }
        let s = &mut self.s;
        let cur = backend::resolve(s.perf.ai);
        theme::group(ui, crate::tr!("Na čem AI běží", "What the AI runs on"));
        if theme::option_row(ui, s.perf.ai.is_none(), crate::tr!("Automaticky", "Automatic"), backend::auto().short(), "").clicked() {
            s.perf.ai = None;
        }
        for a in backend::available() {
            if theme::option_row(ui, s.perf.ai == Some(a), a.label(), "", a.hint()).clicked() {
                s.perf.ai = Some(a);
            }
        }
        if !self.sys.gpus.is_empty() && cur.is_gpu() {
            theme::group(ui, crate::tr!("Grafická karta", "Graphics card"));
            let auto = self.sys.gpu_name(self.sys.resolve_device(-1));
            if theme::option_row(ui, s.perf.device < 0, crate::tr!("Automaticky", "Automatic"), &auto, "").clicked() {
                s.perf.device = -1;
            }
            for g in &self.sys.gpus {
                let mem = if g.vram > 0 { hw::fmt_bytes(g.vram) } else { String::new() };
                if theme::option_row(ui, s.perf.device == g.index, &g.name, &mem, "").clicked() {
                    s.perf.device = g.index;
                }
            }
        }
        theme::group(ui, crate::tr!("Pokročilé", "Advanced"));
        theme::toggle_row(ui, &mut s.perf.cpu_fallback, crate::tr!("Při potížích s grafikou pokračovat na procesoru", "Continue on the CPU if the GPU fails"), crate::tr!("Mnohem pomalejší, ale video se dokončí.", "Much slower, but the video gets finished."));
        theme::toggle_row(ui, &mut s.perf.hw_decode, crate::tr!("Číst video grafikou", "Decode video on the GPU"), crate::tr!("Rychlejší u velkých zdrojů (4K a víc, HEVC, AV1).", "Faster for large sources (4K and up, HEVC, AV1)."));
        theme::slider_row(ui, crate::tr!("AI proudy", "AI streams"), egui::Slider::new(&mut s.perf.streams, 0..=6).custom_formatter(|v, _| if v == 0.0 { "auto".into() } else { format!("{v}") }))
            .on_hover_text(crate::tr!("Kolik kopií modelu běží naráz, aby grafika nečekala. Každá potřebuje vlastní paměť. Auto vybere 1 až 3.", "How many copies of a model run at once, so the GPU never waits. Each needs its own memory. Auto picks 1 to 3."));
        theme::slider_row(ui, crate::tr!("Zásobník snímků", "Frame buffer"), egui::Slider::new(&mut s.perf.queue, 1..=32)).on_hover_text(crate::tr!("Snímky v paměti mezi čtením, AI a ukládáním. Víc = plynulejší, ale víc RAM.", "Frames kept in memory between reading, the AI and saving. More = smoother, more RAM."));
        theme::slider_row(ui, crate::tr!("Zarovnání pro RIFE", "RIFE padding"), egui::Slider::new(&mut s.perf.pad_multiple, 8..=128)).on_hover_text(crate::tr!("Rozměry se doplní na násobek tohoto čísla. 64 je bezpečné pro všechny modely 4.x.", "Sizes are padded to a multiple of this. 64 is safe for all 4.x models."));
        ui.add_space(4.0);
        if ui.add_enabled(self.running.is_none(), theme::button(crate::tr!("Uvolnit paměť grafiky", "Free the GPU memory"))).clicked() {
            pipeline::unload_models();
            self.notify(crate::tr!("Modely jsou uvolněné z paměti", "The models are out of memory"), good());
        }
    }

    fn computer_settings(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let row = |ui: &mut Ui, k: &str, v: &str| {
            ui.horizontal_top(|ui| {
                let w = ui.available_width();
                ui.allocate_ui_with_layout(vec2(w * 0.24, 18.0), egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    ui.set_min_width(w * 0.24);
                    ui.label(muted(k));
                });
                ui.add(egui::Label::new(RichText::new(v).font(semi(14.0))).wrap());
            });
        };
        theme::group(ui, "Hardware");
        row(ui, "AI", backend::resolve(self.s.perf.ai).label());
        let gpus: Vec<String> = self.sys.gpus.iter().map(|g| if g.vram > 0 && !self.sys.unified_memory { format!("{}, {}", g.name, hw::fmt_bytes(g.vram)) } else { g.name.clone() }).collect();
        row(ui, crate::tr!("Grafika", "Graphics"), &if gpus.is_empty() { crate::tr!("žádná nenalezena", "none found").to_string() } else { gpus.join("\n") });
        let simd = if self.sys.avx512 { ", AVX-512" } else if self.sys.avx2 { ", AVX2" } else { "" };
        row(ui, crate::tr!("Procesor", "Processor"), &crate::trf!("{}, {} vláken{simd}", "{}, {} threads{simd}", self.sys.cpu_name, self.sys.threads));
        row(ui, crate::tr!("Právě teď", "Right now"), &self.memory_lines().join("\n"));

        theme::group(ui, crate::tr!("Ukládání videa", "Video encoders"));
        let mut recheck = false;
        match &self.caps {
            None => drop(ui.label(muted(crate::tr!("Ověřuji...", "Checking...")))),
            Some(c) if c.ok.is_empty() => drop(ui.label(RichText::new(crate::tr!("FFmpeg chybí. Stáhne ho „Připravit všechno“.", "FFmpeg is missing. \"Get everything ready\" downloads it.")).color(bad()))),
            Some(c) => drop(ui.label(crate::trf!("Fungují: {}", "Working: {}", c.ok.join(", ")))),
        }
        ui.horizontal(|ui| {
            recheck = ui.btn(crate::tr!("Ověřit znovu", "Check again")).clicked();
            if ui.btn(crate::tr!("Připravit všechno...", "Get everything ready...")).clicked() {
                self.show_setup = true;
            }
        });

        theme::group(ui, crate::tr!("Složka s modely", "Models folder"));
        let s = &mut self.s;
        let mut rescan = false;
        ui.horizontal(|ui| {
            rescan = ui.add(egui::TextEdit::singleline(&mut s.models_dir).desired_width(ui.available_width() - 100.0)).lost_focus();
            if ui.btn(crate::tr!("Otevřít", "Open")).clicked() {
                let _ = std::fs::create_dir_all(&s.models_dir);
                hw::reveal(std::path::Path::new(&s.models_dir));
            }
        });
        ui.label(small(crate::tr!("Vlastní .onnx model stačí dát do téhle složky. S „rife“ v názvu dělá nové snímky, jinak zvětšuje.", "Drop your own .onnx model in here. With \"rife\" in its name it makes new frames, otherwise it upscales.")));
        theme::group(ui, crate::tr!("Složka s FFmpeg", "FFmpeg folder"));
        ui.add(egui::TextEdit::singleline(&mut s.ffmpeg_dir).hint_text(crate::tr!("prázdné = najde se sám", "empty = found automatically")).desired_width(f32::INFINITY));

        ui.add_space(12.0);
        let id = Id::unique("reset-sure");
        let sure = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        let label = if sure { crate::tr!("Opravdu? Klikni ještě jednou", "Really? Click once more") } else { crate::tr!("Vrátit výchozí nastavení", "Reset all settings") };
        let r = ui.add_enabled(self.running.is_none(), egui::Button::new(RichText::new(label).color(if sure { bad() } else { text_c() })));
        if r.clicked() {
            ctx.data_mut(|d| d.insert_temp(id, !sure));
            if sure {
                let old = std::mem::take(&mut self.s);
                self.s = Settings { setup_done: true, bench: old.bench, czech: old.czech, models_dir: old.models_dir, ffmpeg_dir: old.ffmpeg_dir, context_menu: old.context_menu, open_with: old.open_with, ..Settings::default() };
                self.fix_model_choices();
                self.notify(crate::tr!("Nastavení je zase výchozí", "Settings are back to default"), good());
            }
        } else if sure && !r.hovered() && ctx.input(|i| i.pointer.any_click()) {
            ctx.data_mut(|d| d.insert_temp(id, false));
        }
        if recheck {
            self.check_encoders(ctx);
        }
        if rescan {
            self.rescan_models();
        }
    }
}

fn tile_rows(ui: &mut Ui, tile: &mut u32, overlap: &mut u32) {
    let mut on = *tile > 0;
    if theme::toggle_row(ui, &mut on, crate::tr!("Zpracovat po dlaždicích", "Process in tiles"), crate::tr!("Pomůže, když dojde paměť grafiky (8K a víc).", "Helps when the GPU runs out of memory (8K and up).")).changed() {
        *tile = if on { 1024 } else { 0 };
    }
    if on {
        number(ui, crate::tr!("Velikost dlaždice", "Tile size"), egui::DragValue::new(tile).range(64..=16384).speed(16).suffix(" px"));
        number(ui, crate::tr!("Překryv", "Overlap"), egui::DragValue::new(overlap).range(0..=1024).speed(4).suffix(" px"));
    }
}
