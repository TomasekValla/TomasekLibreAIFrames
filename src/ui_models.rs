// AI models: the quick list beside a card, the ranking window, and the first-run setup window.
use crate::app::{App, Bg};
use crate::backend::{self, Ai};
use crate::hw;
use crate::models::{self, Content, Kind, ModelInfo};
use crate::settings::Bench;
use crate::setup;
use crate::theme::{self, *};
use crate::ui_options::dialog;
use egui::{vec2, RichText, Sense, Ui};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// "31 fps at 1080p" when measured here, otherwise the curated speed in words.
fn speed_text(m: &ModelInfo, bench: &HashMap<String, Bench>, ai: Ai) -> (String, bool) {
    match bench.get(&format!("{}|{}", m.id, ai.short())) {
        Some(b) => (crate::trf!("{:.1} fps při {}p", "{:.1} fps at {}p", b.fps, b.height), true),
        None => (speed_word(m.speed).into(), false),
    }
}

fn speed_word(speed: u8) -> &'static str {
    match speed {
        5 => crate::tr!("velmi rychlý", "very fast"),
        4 => crate::tr!("rychlý", "fast"),
        3 => crate::tr!("střední rychlost", "medium speed"),
        2 => crate::tr!("pomalý", "slow"),
        _ => crate::tr!("velmi pomalý", "very slow"),
    }
}

fn content_word(c: Content) -> &'static str {
    match c {
        Content::Anime => "anime",
        Content::RealLife => crate::tr!("reálné záběry", "real life"),
        Content::Any => crate::tr!("na všechno", "for everything"),
    }
}

impl App {
    /// Installed models of one kind, best quality first; a click selects.
    pub fn model_list(&mut self, ui: &mut Ui, kind: Kind) {
        let list = self.models_of(kind);
        let ai = backend::resolve(self.s.perf.ai);
        ui.label(head(crate::tr!("AI model", "AI model")));
        let facts = |m: &ModelInfo| {
            // Quality is a guess from comparisons; speed is a measurement as soon as there is one.
            let (speed, at) = match self.s.bench.get(&format!("{}|{}", m.id, ai.short())) {
                Some(b) => (format!("{:.1} fps", b.fps), crate::trf!("při {}p", "at {}p", b.height)),
                None => (speed_word(m.speed).to_string(), crate::tr!("odhad", "estimate").to_string()),
            };
            [
                Fact { icon: icon::STAR, color: RANGE, value: m.quality.map_or("?".into(), |q| format!("{q:.1}")), caption: crate::tr!("kvalita", "quality").into() },
                Fact { icon: icon::LIGHTNING, color: SMOOTH.fill, value: speed, caption: at },
            ]
        };
        let rows: Vec<_> = list.iter().map(|m| (m, facts(m))).collect();
        let widths = [0, 1].map(|i| rows.iter().map(|r| r.1[i].width(ui)).fold(0.0, f32::max));
        for (m, facts) in &rows {
            let cur = if kind == Kind::Interpolate { &mut self.s.interp.model } else { &mut self.s.upscale.model };
            let nc = if models::non_commercial(&m.license) { crate::tr!(", nekomerční", ", non-commercial") } else { "" };
            let sub = format!("{}{nc}", content_word(m.content));
            if theme::fact_row(ui, *cur == m.id, &m.name, &sub, facts, &widths).on_hover_text(crate::trf!("{}\nLicence: {}", "{}\nLicense: {}", models::entry(&m.id).map_or(m.desc.as_str(), |e| e.about()), m.license)).clicked() {
                *cur = m.id.clone();
            }
        }
        ui.add_space(4.0);
        if ui.btn(crate::tr!("Další modely a měření rychlosti...", "More models and speed test...")).clicked() {
            self.models_tab = (kind == Kind::Upscale) as usize;
            self.show_models = true;
            self.pop = None;
        }
    }

    pub fn setup_window(&mut self, ctx: &egui::Context) {
        if !self.show_setup {
            return;
        }
        let busy = self.tasks.setup.clone();
        let size = if busy.is_some() { vec2(560.0, 420.0) } else { vec2(660.0, 700.0) };
        let title = if busy.is_some() { crate::tr!("Připravuji", "Getting ready") } else { crate::tr!("Připravit všechno", "Get everything ready") };
        let open = dialog(ctx, "setup", title, size, busy.is_none(), |ui| match busy {
            Some(st) => setup_progress(ui, &st),
            None => self.setup_choice(ui, ctx),
        });
        if !open && self.tasks.setup.is_none() {
            self.show_setup = false;
            self.s.setup_done = true;
        }
    }

    fn setup_choice(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.label(muted(crate::tr!(
            "Appka si stáhne AI modely přímo od jejich autorů a ověří, co tvůj počítač umí. FFmpeg, který čte a ukládá video, doplní, jen když chybí.",
            "The app downloads the AI models straight from their authors and checks what your computer can do. FFmpeg, which reads and saves video, is only added if it is missing."
        )));
        let ai = backend::auto();
        ui.label(RichText::new(crate::trf!("AI poběží na: {}", "The AI will run on: {}", ai.label())).font(semi(13.5)).color(if ai.is_gpu() { good() } else { warn() })).on_hover_text(ai.hint());
        ui.add_space(4.0);
        let installed: Vec<String> = self.models.iter().map(|m| m.id.clone()).collect();
        let mut total = 0u64;
        let mut urls = Vec::new();
        egui::ScrollArea::vertical().max_height(ui.available_height() - 86.0).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width() - 12.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            for (title, kind, anime) in [
                (crate::tr!("Plynulejší pohyb", "Smoother motion"), Kind::Interpolate, None),
                (crate::tr!("Ostřejší anime", "Sharper anime"), Kind::Upscale, Some(true)),
                (crate::tr!("Ostřejší reálné záběry", "Sharper real life"), Kind::Upscale, Some(false)),
            ] {
                theme::group(ui, title);
                for e in models::CATALOG.iter().filter(|e| e.kind == kind && anime.is_none_or(|a| (e.content == Content::Anime) == a)) {
                    let have = installed.iter().any(|i| i == e.id);
                    let mut on = have || self.setup_pick.iter().any(|p| p == e.id);
                    let size = if have { crate::tr!("už máš", "installed").to_string() } else { hw::fmt_bytes(e.size) };
                    let nc = if models::non_commercial(e.license) { crate::tr!(", jen nekomerční použití", ", non-commercial use only") } else { "" };
                    let sub = crate::trf!("kvalita {:.1}, {}{nc}, {size}", "quality {:.1}, {}{nc}, {size}", e.quality, speed_word(e.speed));
                    ui.add_enabled_ui(!have, |ui| {
                        let r = theme::toggle_row(ui, &mut on, e.name, &sub).on_hover_text(crate::trf!("{}\nLicence: {}\n{}", "{}\nLicense: {}\n{}", e.about(), e.license, e.source));
                        if r.changed() {
                            if on {
                                self.setup_pick.push(e.id.to_string());
                            } else {
                                self.setup_pick.retain(|p| p != e.id);
                            }
                        }
                    });
                    if on && !have && !urls.contains(&e.url) {
                        urls.push(e.url);
                        total += e.download_size;
                    }
                }
            }
        });
        ui.add_space(8.0);
        let ff = self.caps.as_ref().is_some_and(|c| c.ok.is_empty());
        ui.horizontal(|ui| {
            let label = if total == 0 && !ff { crate::tr!("Jen ověřit počítač", "Just check the computer") } else { crate::tr!("Stáhnout a připravit", "Download and set up") };
            if theme::gradient_button(ui, label, vec2(230.0, 44.0)).clicked() {
                self.start_setup(ctx);
            }
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                let ff = if ff { crate::tr!(" a FFmpeg (100 MB)", " and FFmpeg (100 MB)") } else { "" };
                ui.label(RichText::new(if total == 0 && ff.is_empty() { crate::tr!("Vybrané modely už máš", "You already have these models").to_string() } else { crate::trf!("Stáhne se {}{ff}", "Downloads {}{ff}", hw::fmt_bytes(total)) }).font(semi(13.5)));
                ui.label(small(crate::tr!("Podrobnosti a licence ukáže najetí myší.", "Hover a model for details and its license.")));
            });
        });
    }

    fn start_setup(&mut self, ctx: &egui::Context) {
        let st = Arc::new(setup::SetupState::default());
        self.tasks.setup = Some(st.clone());
        let (tx, s, ctx2) = (self.tx.clone(), self.s.clone(), ctx.clone());
        let pick = self.setup_pick.clone();
        std::thread::spawn(move || {
            let ids: Vec<&str> = pick.iter().map(String::as_str).collect();
            let r = setup::run(&s, &ids, st).map_err(|e| format!("{e:#}"));
            let _ = tx.send(Bg::Setup(r));
            ctx2.request_repaint();
        });
    }

    pub fn models_window(&mut self, ctx: &egui::Context) {
        if !self.show_models {
            return;
        }
        let ai = backend::resolve(self.s.perf.ai);
        let dir = PathBuf::from(&self.s.models_dir);
        let mut download: Vec<&'static str> = Vec::new();
        let mut delete: Option<String> = None;
        let mut bench: Vec<String> = Vec::new();
        let open = dialog(ctx, "models", crate::tr!("AI modely", "AI models"), vec2(860.0, 760.0), true, |ui| {
            let tabs = [crate::tr!("Plynulejší pohyb", "Smoother motion"), crate::tr!("Ostřejší obraz", "Sharper picture")];
            if let Some(i) = theme::pills(ui, "tabs", &tabs, Some(self.models_tab), pill_plain(), 34.0) {
                self.models_tab = i;
            }
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let free = self.running.is_none() && self.tasks.bench_running.is_none();
                if ui.add_enabled(free && !self.models.is_empty(), theme::button(crate::tr!("Změřit rychlost všech", "Test the speed of all"))).on_hover_text(crate::tr!("Každý stažený model se krátce spustí na tomhle počítači. Trvá minutu až dvě.", "Runs each installed model briefly on this computer. Takes a minute or two.")).clicked() {
                    bench = self.models.iter().map(|m| m.id.clone()).collect();
                }
                if ui.btn(crate::tr!("Znovu načíst složku", "Rescan the folder")).clicked() {
                    self.rescan_models();
                }
                ui.add(egui::Label::new(small(crate::tr!("Kvalita je odhad z veřejných srovnání, rychlost se měří u tebe.", "Quality is a guess from public comparisons, speed is measured here."))).truncate());
            });
            if let Some(d) = &self.tasks.download {
                let (done, total) = (d.done.load(Ordering::Relaxed), d.total.load(Ordering::Relaxed).max(1));
                ui.label(RichText::new(crate::trf!("Stahuji {}, {} z {}", "Downloading {}, {} of {}", d.current.lock().unwrap(), hw::fmt_bytes(done), hw::fmt_bytes(total))).font(semi(13.5)));
                theme::progress_bar(ui, done as f32 / total as f32, 8.0);
            }
            if let Some(b) = &self.tasks.bench_running {
                let name = self.model(b).map_or(b.clone(), |m| m.name.clone());
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(muted(crate::trf!("Měřím {name}, zbývá {}", "Testing {name}, {} left", self.tasks.bench_queue.len())));
                });
            }
            ui.add_space(4.0);
            let kind = if self.models_tab == 0 { Kind::Interpolate } else { Kind::Upscale };
            // Catalog and custom models together, best quality first.
            let mut rows: Vec<(Option<&'static models::Entry>, Option<ModelInfo>)> = models::CATALOG.iter().filter(|e| e.kind == kind).map(|e| (Some(e), self.model(e.id).cloned())).collect();
            rows.extend(self.models.iter().filter(|m| m.kind == kind && models::entry(&m.id).is_none()).map(|m| (None, Some(m.clone()))));
            let quality = |r: &(Option<&'static models::Entry>, Option<ModelInfo>)| r.0.map(|e| e.quality).or(r.1.as_ref().and_then(|m| m.quality));
            rows.sort_by(|a, b| quality(b).unwrap_or(-1.0).total_cmp(&quality(a).unwrap_or(-1.0)));
            egui::ScrollArea::vertical().id_salt(self.models_tab).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 12.0);
                for r in &rows {
                    let q = quality(r);
                    let (entry, inst) = (r.0, r.1.as_ref());
                    let name = entry.map(|e| e.name.to_string()).or(inst.map(|m| m.name.clone())).unwrap_or_default();
                    let desc = entry.map(|e| e.about().to_string()).or(inst.map(|m| m.desc.clone())).unwrap_or_default();
                    let content = entry.map(|e| e.content).or(inst.map(|m| m.content)).unwrap_or(Content::Any);
                    let speed = entry.map(|e| e.speed).or(inst.map(|m| m.speed)).unwrap_or(3);
                    egui::Frame::new().fill(bg()).corner_radius(14).inner_margin(14).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            score(ui, q);
                            ui.add_space(6.0);
                            let right = 170.0;
                            ui.allocate_ui_with_layout(vec2(ui.available_width() - right, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                ui.label(RichText::new(&name).font(semi(15.5)));
                                ui.add(egui::Label::new(muted(&desc).font(regular(13.0))).wrap());
                                let mut facts = vec![content_word(content).to_string()];
                                match inst {
                                    Some(m) => {
                                        facts.push(speed_text(m, &self.s.bench, ai).0);
                                        let mb = self.s.bench.get(&format!("{}|{}", m.id, ai.short())).filter(|b| b.mb_per_mp > 0.0).map_or(m.mb_per_mp, |b| b.mb_per_mp);
                                        // Memory for a 1080p input as a relatable number.
                                        let at1080 = (m.size as f64 * 1.5 + mb as f64 * 2.07 * (1u64 << 20) as f64) as u64;
                                        facts.push(crate::trf!("{} paměti při 1080p", "{} memory at 1080p", hw::fmt_bytes(at1080)));
                                    }
                                    None => facts.push(speed_word(speed).into()),
                                }
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.label(RichText::new(format!("{}, ", facts.join(", "))).font(regular(12.5)));
                                    match entry {
                                        Some(e) => {
                                            ui.hyperlink_to(RichText::new(crate::trf!("licence {}", "license {}", e.license)).font(regular(12.5)), e.source);
                                            if models::non_commercial(e.license) {
                                                ui.label(RichText::new(crate::tr!(", nekomerční", ", non-commercial")).font(regular(12.5)).color(warn()));
                                            }
                                        }
                                        None => drop(ui.label(RichText::new(crate::tr!("licence neznámá", "license unknown")).font(regular(12.5)))),
                                    }
                                });
                            });
                            // A fixed height, otherwise the row grows to fill the whole list.
                            let size = vec2(ui.available_width(), 44.0);
                            ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| match (entry, inst) {
                                (Some(e), None) => {
                                    let b = theme::button(&crate::trf!("Stáhnout {}", "Download {}", hw::fmt_bytes(e.download_size)));
                                    if ui.add_enabled(self.tasks.download.is_none() && self.tasks.setup.is_none(), b).clicked() {
                                        download.push(e.id);
                                    }
                                }
                                (_, Some(m)) => {
                                    let idle = self.running.is_none() && self.tasks.bench_running.as_deref() != Some(m.id.as_str());
                                    if ui.add_enabled_ui(idle, |ui| theme::icon_button(ui, icon::TRASH, 32.0, crate::tr!("Smazat z disku", "Delete from disk"))).inner.clicked() {
                                        delete = Some(m.id.clone());
                                    }
                                    let busy = self.running.is_some() || self.tasks.bench_running.as_ref() == Some(&m.id) || self.tasks.bench_queue.contains(&m.id);
                                    if ui.add_enabled(!busy, theme::button(crate::tr!("Změřit rychlost", "Test speed"))).clicked() {
                                        bench.push(m.id.clone());
                                    }
                                }
                                _ => {}
                            });
                        });
                    });
                }
            });
        });
        self.show_models = open;
        for id in bench {
            if !self.tasks.bench_queue.contains(&id) {
                self.tasks.bench_queue.push(id);
            }
        }
        if let Some(id) = delete {
            match models::delete(&dir, &id) {
                Ok(()) => {
                    crate::pipeline::unload_models();
                    self.rescan_models();
                }
                Err(e) => self.notify(e.to_string(), bad()),
            }
        }
        if !download.is_empty() {
            let st = Arc::new(models::DownloadState::default());
            self.tasks.download = Some(st.clone());
            let (tx, ctx2) = (self.tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let r = models::download(&download, &dir, st).map_err(|e| format!("{e:#}"));
                let _ = tx.send(Bg::Download(r));
                ctx2.request_repaint();
            });
        }
    }
}

fn setup_progress(ui: &mut Ui, st: &setup::SetupState) {
    ui.label(RichText::new(st.step.lock().unwrap().clone()).font(semi(15.0)));
    let (done, total) = (st.dl.done.load(Ordering::Relaxed), st.dl.total.load(Ordering::Relaxed));
    if total > 0 {
        theme::progress_bar(ui, done as f32 / total as f32, 10.0);
        ui.label(muted(crate::trf!("{} z {}  {}", "{} of {}  {}", hw::fmt_bytes(done), hw::fmt_bytes(total), st.dl.current.lock().unwrap())));
    } else if done > 0 {
        ui.label(muted(crate::trf!("staženo {}", "{} downloaded", hw::fmt_bytes(done))));
    } else {
        ui.spinner();
    }
    ui.add_space(6.0);
    egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
        for l in st.log.lock().unwrap().iter() {
            ui.label(small(l));
        }
    });
}

/// Quality 0-10 as a number in a ring.
fn score(ui: &mut Ui, q: Option<f32>) {
    let (rect, resp) = ui.allocate_exact_size(vec2(46.0, 46.0), Sense::hover());
    let c = rect.center();
    ui.painter().circle_stroke(c, 20.0, egui::Stroke::new(4.0_f32, card_hi()));
    let label = q.map_or("?".to_string(), |q| format!("{q:.1}"));
    if let Some(q) = q {
        let n = (60.0 * q / 10.0) as usize;
        let pts: Vec<egui::Pos2> = (0..=n).map(|i| c + 20.0 * egui::Vec2::angled(i as f32 / 60.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2)).collect();
        // One short piece after another, so the colour can run along the ring.
        for (i, w) in pts.windows(2).enumerate() {
            let t = i as f32 / 60.0;
            ui.painter().line_segment([w[0], w[1]], egui::Stroke::new(4.0_f32, lerp_c(SMOOTH.fill, SHARP.fill, t)));
        }
    }
    ui.painter().text(c, egui::Align2::CENTER_CENTER, label, bold(13.0), text_c());
    resp.on_hover_text(crate::tr!("Kvalita od 0 do 10, odhad z veřejných srovnání", "Quality from 0 to 10, a guess from public comparisons"));
}
