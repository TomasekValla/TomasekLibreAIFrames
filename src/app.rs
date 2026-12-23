// The app behind the window: queue, background work, previews and running jobs.
// What it looks like is in ui_main.rs (main window), ui_options.rs (all options) and ui_models.rs (models, setup).
use crate::ffmpeg::{self, Caps, Probe};
use crate::hw::{self, MemUse, System};
use crate::infer::Planar;
use crate::thumbs::{Grabber, Picture, Slot, STRIP};
use crate::models::{self, Kind, ModelInfo};
use crate::pipeline::{self, JobResult, Motion, Plan, Progress, Range};
use crate::settings::*;
use crate::setup::{SetupResult, SetupState};
use crate::theme::{self, *};
use egui::{Color32, TextureHandle, Ui};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const VIDEO_EXT: &[&str] = &["mp4", "mkv", "mov", "webm", "avi", "m4v", "ts", "m2ts", "wmv", "flv", "mpg", "mpeg", "gif"];

pub enum Status {
    Waiting,
    Running,
    Done(JobResult),
    Failed(String),
    Cancelled,
}

pub struct Item {
    pub path: PathBuf,
    pub probe: Option<Result<Probe, String>>,
    pub status: Status,
    pub notes: Vec<String>,
    /// Only this part is processed; None = the whole video.
    pub range: Option<Range>,
    /// Playhead position in seconds.
    pub time: f64,
    pub thumb: Option<TextureHandle>,
    pub strip: Vec<Option<TextureHandle>>,
}

impl Item {
    pub fn ok_probe(&self) -> Option<&Probe> {
        self.probe.as_ref().and_then(|p| p.as_ref().ok())
    }
    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
}

pub enum Bg {
    Probed(PathBuf, Result<Probe, String>),
    Encoders(Caps),
    Picture(Picture),
    Preview(PathBuf, Result<(Planar, Planar), String>),
    /// The settings key it was computed for, and the frames.
    Motion(String, Result<Motion, String>),
    Scale(String, Result<u32, String>),
    Setup(Result<SetupResult, String>),
    Download(Result<Vec<String>, String>),
    Bench(String, Result<Bench, String>),
    /// Files (or a "show the window" request) from a second start of the app.
    Inbox(Vec<PathBuf>, bool),
    Update(Result<Option<crate::update::UpdateInfo>, String>),
    UpdateReady(Result<PathBuf, String>),
}

pub struct Running {
    pub idx: usize,
    pub prog: Arc<Progress>,
    handle: JoinHandle<anyhow::Result<JobResult>>,
}

/// What the big picture shows.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Shown {
    #[default]
    Nothing,
    /// One frame of the original video.
    Source,
    /// One frame before / after in full detail.
    Still,
    /// The 2 s motion preview.
    Motion,
    /// Output of the running job.
    Live,
}

#[derive(Default)]
pub struct Preview {
    pub shown: Shown,
    pub source: Option<TextureHandle>,
    pub before: Option<TextureHandle>,
    pub after: Option<TextureHandle>,
    seq: u64,
    pub split: f32,
    /// The current drag moves the before/after divider (decided when the drag starts).
    pub dragging_split: bool,
    /// "Flip" view: the original is showing.
    pub flip_before: bool,
    pub zoom: f32,
    pub center: egui::Vec2,
    /// A full-detail still is being computed.
    pub loading: bool,
    pub motion: Option<Motion>,
    pub motion_key: String,
    /// The motion preview being computed.
    pub motion_run: Option<Arc<Progress>>,
    /// Playback: running since, and the position it started from.
    pub playing: Option<Instant>,
    pub pos: f64,
    /// Output frame in the textures now.
    frame: Option<usize>,
}

/// Length of the motion preview in seconds.
pub const MOTION_SECS: f64 = 2.0;

/// The panel with all options of one card.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pop {
    Smooth,
    SmoothModel,
    Sharp,
    SharpModel,
    Format,
    Folder,
    Details,
}

/// Background work of the setup / model windows.
#[derive(Default)]
pub struct Tasks {
    pub setup: Option<Arc<SetupState>>,
    pub download: Option<Arc<models::DownloadState>>,
    /// Model ids queued / running for benchmarking.
    pub bench_queue: Vec<String>,
    pub bench_running: Option<String>,
}

pub struct App {
    pub s: Settings,
    saved: String,
    pub sys: System,
    pub models: Vec<ModelInfo>,
    pub caps: Option<Caps>,
    pub queue: Vec<Item>,
    pub selected: Option<usize>,
    pub running: Option<Running>,
    batch: bool,
    pub stop_after: bool,
    pub preview: Preview,
    pub scales: HashMap<String, Result<u32, String>>,
    pub tx: Sender<Bg>,
    rx: Receiver<Bg>,
    pub message: Option<(String, Color32, Instant)>,
    pub batch_started: Option<Instant>,
    pub show_setup: bool,
    pub show_models: bool,
    pub show_settings: bool,
    pub settings_tab: usize,
    pub models_tab: usize,
    pub pop: Option<Pop>,
    pub fullscreen: bool,
    /// The last chosen preset (content, fast), highlighted while its models are still selected.
    pub preset: Option<(models::Content, bool)>,
    grab: Grabber,
    /// The Japanese / Chinese / Korean fonts are loaded.
    cjk: bool,
    pub logo: Option<TextureHandle>,
    /// Zoom applied last frame; a different value means Ctrl +/- changed it.
    applied_zoom: f32,
    /// Quit was asked while a job ran: the job is being stopped and cleaned up, then the app closes.
    quitting: Option<Instant>,
    pub setup_pick: Vec<String>,
    pub tasks: Tasks,
    live: hw::Live,
    pub mem_now: MemUse,
    /// What the last job really ran on (see Progress::ai).
    pub ran_on: Option<(crate::backend::Ai, String)>,
    pub update: crate::update::UpdateState,
    pub update_progress: Arc<std::sync::atomic::AtomicU32>,
    tray: Option<crate::tray::Tray>,
    tray_rx: Option<Receiver<crate::tray::TrayMsg>>,
    hidden: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        let s = Settings::load();
        theme::setup_fonts(&cc.egui_ctx, false);
        theme::apply(&cc.egui_ctx, s.theme.is_dark(&cc.egui_ctx));
        let (tx, rx) = channel();
        let sys = hw::detect();
        let models = models::scan_all(Path::new(&s.models_dir));
        let saved = serde_json::to_string(&s).unwrap_or_default();
        let show_setup = !s.setup_done;
        let grab = Grabber::new(tx.clone(), &cc.egui_ctx);
        let mut app = Self {
            s,
            saved,
            sys,
            models,
            caps: None,
            queue: Vec::new(),
            selected: None,
            running: None,
            batch: false,
            stop_after: false,
            preview: Preview { split: 0.5, zoom: 1.0, center: egui::vec2(0.5, 0.5), ..Default::default() },
            scales: HashMap::new(),
            tx,
            rx,
            message: None,
            batch_started: None,
            show_setup,
            show_models: false,
            show_settings: false,
            settings_tab: 0,
            models_tab: 0,
            pop: None,
            fullscreen: false,
            preset: None,
            grab,
            cjk: false,
            logo: None,
            applied_zoom: 0.0,
            quitting: None,
            setup_pick: crate::setup::recommended().into_iter().map(String::from).collect(),
            tasks: Tasks::default(),
            live: hw::Live::start(cc.egui_ctx.clone()),
            mem_now: MemUse::default(),
            ran_on: None,
            update: crate::update::UpdateState::Idle,
            update_progress: Arc::new(std::sync::atomic::AtomicU32::new(0)),
            tray: None,
            tray_rx: None,
            hidden: false,
        };
        #[cfg(debug_assertions)]
        let alone = crate::shot::active();
        #[cfg(not(debug_assertions))]
        let alone = false;
        if !alone {
            let (tx, ctx) = (app.tx.clone(), cc.egui_ctx.clone());
            crate::instance::spawn_inbox_watcher(move |files, show| {
                let _ = tx.send(Bg::Inbox(files, show));
                ctx.request_repaint();
            });
        }
        if crate::tray::supported() && !alone {
            let (ttx, trx) = channel();
            app.tray = crate::tray::create(cc.egui_ctx.clone(), ttx);
            app.tray_rx = Some(trx);
        }
        if std::env::args().any(|a| a == "--after-update") {
            app.notify(crate::trf!("Aktualizováno na {}", "Updated to {}", crate::update::current_version()), good());
        }
        if app.s.setup_done && app.s.update_check {
            app.check_update(&cc.egui_ctx);
        }
        app.check_encoders(&cc.egui_ctx);
        app.fix_model_choices();
        for a in std::env::args().skip(1) {
            app.add_path(&cc.egui_ctx, PathBuf::from(a));
        }
        app
    }

    pub fn check_update(&mut self, ctx: &egui::Context) {
        self.update = crate::update::UpdateState::Checking;
        let (tx, ctx2) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Bg::Update(crate::update::check()));
            ctx2.request_repaint();
        });
    }

    pub fn start_update(&mut self, ctx: &egui::Context, info: crate::update::UpdateInfo) {
        if info.mode == crate::update::InstallMode::Manual {
            crate::hw::open_url(&info.url);
            return;
        }
        self.update_progress.store(0, Ordering::Relaxed);
        self.update = crate::update::UpdateState::Downloading(info.clone());
        let (tx, ctx2, prog) = (self.tx.clone(), ctx.clone(), self.update_progress.clone());
        std::thread::spawn(move || {
            let c = ctx2.clone();
            let r = crate::update::download(&info, &move |f| {
                prog.store((f * 1000.0) as u32, Ordering::Relaxed);
                c.request_repaint();
            });
            let _ = tx.send(Bg::UpdateReady(r));
            ctx2.request_repaint();
        });
    }

    pub fn notify(&mut self, text: impl Into<String>, color: Color32) {
        self.message = Some((text.into(), color, Instant::now()));
    }

    pub fn check_encoders(&mut self, ctx: &egui::Context) {
        self.caps = None;
        let (tx, s, ctx2) = (self.tx.clone(), self.s.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Bg::Encoders(ffmpeg::detect_encoders(&s)));
            ctx2.request_repaint();
        });
    }

    pub fn rescan_models(&mut self) {
        self.models = models::scan_all(Path::new(&self.s.models_dir));
        self.scales.clear();
        self.fix_model_choices();
    }

    pub fn models_of(&self, kind: Kind) -> Vec<ModelInfo> {
        self.models.iter().filter(|m| m.kind == kind).cloned().collect()
    }

    pub fn model(&self, id: &str) -> Option<&ModelInfo> {
        self.models.iter().find(|m| m.id == id)
    }

    /// Point the settings at installed models (first run, or a model was deleted). Best quality first.
    pub fn fix_model_choices(&mut self) {
        let has = |id: &str, ms: &[ModelInfo]| ms.iter().any(|m| m.id == id);
        if !has(&self.s.interp.model, &self.models) {
            if let Some(m) = self.models.iter().find(|m| m.kind == Kind::Interpolate) {
                self.s.interp.model = m.id.clone();
            }
        }
        if !has(&self.s.upscale.model, &self.models) {
            if let Some(m) = self.models.iter().find(|m| m.kind == Kind::Upscale) {
                self.s.upscale.model = m.id.clone();
            }
        }
    }

    pub fn add_path(&mut self, ctx: &egui::Context, p: PathBuf) {
        if p.is_dir() {
            let mut files: Vec<PathBuf> = std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()).filter(|f| is_video(f)).collect();
            files.sort_by_key(|f| natural_key(f));
            for f in files {
                self.add_file(ctx, f);
            }
        } else if is_video(&p) {
            self.add_file(ctx, p);
        }
    }

    fn add_file(&mut self, ctx: &egui::Context, p: PathBuf) {
        if self.queue.iter().any(|i| i.path == p) {
            return;
        }
        self.probe(ctx, &p);
        self.queue.push(Item { path: p, probe: None, status: Status::Waiting, notes: Vec::new(), range: None, time: 0.0, thumb: None, strip: Vec::new() });
        if self.selected.is_none() {
            self.select(self.queue.len() - 1);
        }
    }

    fn probe(&self, ctx: &egui::Context, p: &Path) {
        let (tx, s, ctx2, p2) = (self.tx.clone(), self.s.clone(), ctx.clone(), p.to_path_buf());
        std::thread::spawn(move || {
            let r = ffmpeg::probe(&s, &p2).map_err(|e| e.to_string());
            let _ = tx.send(Bg::Probed(p2, r));
            ctx2.request_repaint();
        });
    }

    /// Show another video of the queue.
    pub fn select(&mut self, i: usize) {
        if self.selected == Some(i) && self.preview.shown != Shown::Nothing {
            return;
        }
        self.selected = Some(i);
        self.pop = None;
        if self.running.is_some() {
            return; // the big picture keeps showing the live output
        }
        self.drop_motion();
        self.preview.shown = Shown::Nothing;
        self.preview.source = None;
        self.reset_view();
        self.show_source();
    }

    pub fn reset_view(&mut self) {
        self.preview.zoom = 1.0;
        self.preview.center = egui::vec2(0.5, 0.5);
    }

    /// The motion preview takes hundreds of MB: gone as soon as it is not needed.
    fn drop_motion(&mut self) {
        if let Some(p) = self.preview.motion_run.take() {
            p.cancel.store(true, Ordering::Relaxed);
        }
        self.preview.motion = None;
        self.preview.motion_key.clear();
        self.preview.playing = None;
        self.preview.pos = 0.0;
        self.preview.frame = None;
    }

    /// Ask for the original frame under the playhead.
    pub fn show_source(&mut self) {
        let Some(it) = self.selected.and_then(|i| self.queue.get_mut(i)) else { return };
        let Some(Ok(p)) = &it.probe else { return };
        self.grab.source(&self.s, &it.path, p, it.time);
        self.preview.playing = None;
        if self.preview.shown != Shown::Nothing {
            self.preview.shown = if self.preview.source.is_some() { Shown::Source } else { Shown::Nothing };
        }
    }

    /// Nothing else is using the GPU right now.
    pub fn can_compute(&self) -> bool {
        self.running.is_none() && !self.preview.loading && self.preview.motion_run.is_none() && self.tasks.bench_running.is_none() && self.tasks.setup.is_none()
    }

    pub fn any_step(&self) -> bool {
        self.s.interp.enabled || self.s.upscale.enabled
    }

    /// Everything the motion preview depends on.
    pub fn motion_key(&self) -> String {
        let Some(it) = self.selected.and_then(|i| self.queue.get(i)) else { return String::new() };
        let s = &self.s;
        serde_json::to_string(&(&it.path, (it.time * 1000.0) as u64, &s.interp, &s.upscale, s.order, s.perf.ai, s.perf.device)).unwrap_or_default()
    }

    /// Play / pause the motion preview; computes it first when needed. While computing: cancel.
    pub fn toggle_play(&mut self, ctx: &egui::Context) {
        if let Some(p) = &self.preview.motion_run {
            p.cancel.store(true, Ordering::Relaxed);
            return;
        }
        let key = self.motion_key();
        if self.preview.motion.is_some() && (self.preview.motion_key == key || self.preview.playing.is_some()) {
            if let Some(t) = self.preview.playing.take() {
                self.preview.pos += t.elapsed().as_secs_f64();
            } else {
                self.preview.playing = Some(Instant::now());
                self.preview.shown = Shown::Motion;
                self.preview.frame = None;
            }
            return;
        }
        if !self.can_compute() || !self.any_step() {
            return;
        }
        let Some((path, time, dur)) = self.selected.and_then(|i| self.queue.get(i)).and_then(|it| Some((it.path.clone(), it.time, it.ok_probe()?.duration))) else { return };
        self.drop_motion();
        let start = time.min(dur - MOTION_SECS).max(0.0);
        let range = Range { start, end: (start + MOTION_SECS).min(dur) };
        let prog = Progress::new();
        self.preview.motion_run = Some(prog.clone());
        let (tx, s, sys, ctx2) = (self.tx.clone(), self.s.clone(), self.sys.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = pipeline::motion_preview(&s, &sys, &path, range, prog).map_err(|e| format!("{e:#}"));
            let _ = tx.send(Bg::Motion(key, r));
            ctx2.request_repaint();
        });
    }

    /// Put the right frame of the motion preview into the textures.
    fn tick_motion(&mut self, ctx: &egui::Context) {
        let pv = &mut self.preview;
        let (Some(m), Shown::Motion) = (&pv.motion, pv.shown) else { return };
        let t = pv.pos + pv.playing.map_or(0.0, |s| s.elapsed().as_secs_f64());
        let i = (t * m.fps) as usize % m.after.len();
        if pv.frame != Some(i) {
            let same_before = pv.frame.is_some_and(|f| Arc::ptr_eq(&m.before[f], &m.before[i])) && pv.before.is_some();
            let size = [m.size.0, m.size.1];
            let put = |slot: &mut Option<TextureHandle>, name: &str, px: &[u8]| {
                let img = egui::ColorImage::from_rgb(size, px);
                match slot {
                    Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                    None => *slot = Some(ctx.load_texture(name, img, egui::TextureOptions::LINEAR)),
                }
            };
            put(&mut pv.after, "after", &m.after[i]);
            if !same_before {
                put(&mut pv.before, "before", &m.before[i]);
            }
            pv.frame = Some(i);
        }
        if pv.playing.is_some() {
            ctx.request_repaint();
        }
    }

    pub fn up_scale(&self) -> Option<u32> {
        let id = &self.s.upscale.model;
        if let Some(Ok(s)) = self.scales.get(id) {
            return Some(*s);
        }
        self.model(id).and_then(|m| m.scale_hint)
    }

    pub fn selected_probe(&self) -> Option<&Probe> {
        self.selected.and_then(|i| self.queue.get(i)).and_then(|it| it.probe.as_ref()).and_then(|p| p.as_ref().ok())
    }

    /// The timeline pictures of the selected video, whichever way it got selected.
    fn fill_strip(&mut self) {
        let Some(it) = self.selected.and_then(|i| self.queue.get_mut(i)) else { return };
        if let (true, Some(Ok(p))) = (it.strip.is_empty(), &it.probe) {
            it.strip = vec![None; STRIP];
            self.grab.strip(&self.s, &it.path, p);
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        self.fill_strip();
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Bg::Probed(p, r) => {
                    let Some(i) = self.queue.iter().position(|i| i.path == p) else { continue };
                    if let Ok(probe) = &r {
                        // The very first frame is often black, so start a little later.
                        self.queue[i].time = probe.duration * 0.1;
                        self.grab.thumb(&self.s, &p, probe, probe.duration * 0.1);
                    }
                    self.queue[i].probe = Some(r);
                    if self.selected == Some(i) && self.running.is_none() {
                        self.show_source();
                    }
                }
                Bg::Picture(pic) => {
                    let Some(i) = self.queue.iter().position(|i| i.path == pic.path) else { continue };
                    let tex = ctx.load_texture("picture", egui::ColorImage::from_rgba_unmultiplied(pic.size, &pic.rgba), egui::TextureOptions::LINEAR);
                    match pic.slot {
                        Slot::Thumb => {
                            let it = &mut self.queue[i];
                            it.thumb = Some(tex);
                            // The start position was black and nobody has moved it yet: show the better place.
                            let start = it.ok_probe().map_or(0.0, |p| p.duration * 0.1);
                            if pic.time > start && it.time == start && it.range.is_none() {
                                it.time = pic.time;
                                if self.selected == Some(i) && self.running.is_none() && self.preview.motion_run.is_none() {
                                    self.show_source();
                                }
                            }
                        }
                        Slot::Strip(n) => {
                            if let Some(s) = self.queue[i].strip.get_mut(n) {
                                *s = Some(tex);
                            }
                        }
                        Slot::Source(_) if self.selected == Some(i) => {
                            self.preview.source = Some(tex);
                            if self.preview.shown == Shown::Nothing {
                                self.preview.shown = Shown::Source;
                            }
                        }
                        Slot::Source(_) => {}
                    }
                }
                Bg::Encoders(c) => self.caps = Some(c),
                Bg::Motion(key, r) => {
                    let cancelled = self.preview.motion_run.take().is_none_or(|p| p.cancel.load(Ordering::Relaxed));
                    match r {
                        _ if cancelled => {}
                        Ok(m) => {
                            self.preview.motion = Some(m);
                            self.preview.motion_key = key;
                            self.preview.shown = Shown::Motion;
                            self.preview.pos = 0.0;
                            self.preview.frame = None;
                            // Sizes differ from the stills, so start with fresh textures.
                            self.preview.before = None;
                            self.preview.after = None;
                            self.preview.playing = Some(Instant::now());
                        }
                        Err(e) => self.notify(crate::trf!("Náhled selhal: {e}", "Preview failed: {e}"), bad()),
                    }
                }
                Bg::Preview(path, r) => {
                    self.preview.loading = false;
                    let current = self.selected.and_then(|i| self.queue.get(i)).is_some_and(|i| i.path == path);
                    match r {
                        _ if !current || self.running.is_some() => {}
                        Ok((b, a)) => {
                            self.set_textures(ctx, b.preview_rgba(3840), a.preview_rgba(3840));
                            self.preview.shown = Shown::Still;
                            self.preview.playing = None;
                        }
                        Err(e) => self.notify(crate::trf!("Náhled selhal: {e}", "Preview failed: {e}"), bad()),
                    }
                }
                Bg::Scale(id, r) => {
                    self.scales.insert(id, r);
                }
                Bg::Setup(r) => {
                    self.tasks.setup = None;
                    match r {
                        Ok(res) => {
                            self.caps = Some(res.caps);
                            self.s.setup_done = true;
                            self.rescan_models();
                            self.show_setup = false;
                            self.notify(crate::trf!("Všechno připraveno, nových modelů: {}", "Everything is ready, new models: {}", res.installed.len()), good());
                            // Videos added before FFmpeg was there could not be read yet.
                            let again: Vec<PathBuf> = self.queue.iter().filter(|i| matches!(i.probe, Some(Err(_)))).map(|i| i.path.clone()).collect();
                            for p in again {
                                self.probe(ctx, &p);
                            }
                        }
                        Err(e) => self.notify(crate::trf!("Příprava selhala: {e}", "Setup failed: {e}"), bad()),
                    }
                }
                Bg::Download(r) => {
                    self.tasks.download = None;
                    match r {
                        Ok(ids) => self.notify(crate::trf!("Staženo modelů: {}", "Models downloaded: {}", ids.len()), good()),
                        Err(e) => self.notify(crate::trf!("Stahování selhalo: {e}", "Download failed: {e}"), bad()),
                    }
                    self.rescan_models();
                }
                Bg::Inbox(files, show) => {
                    for f in files {
                        self.add_path(ctx, f);
                    }
                    if show {
                        self.show_window(ctx);
                    }
                }
                Bg::Update(r) => {
                    self.update = match r {
                        Ok(Some(info)) => crate::update::UpdateState::Available(info),
                        Ok(None) => crate::update::UpdateState::UpToDate,
                        Err(e) => crate::update::UpdateState::Error(e),
                    };
                }
                Bg::UpdateReady(r) => match (r, std::mem::take(&mut self.update)) {
                    (Ok(file), crate::update::UpdateState::Downloading(info)) => {
                        if self.running.is_some() {
                            // Never restart in the middle of a video: install when the queue is done.
                            self.update = crate::update::UpdateState::Ready(info, file);
                        } else if let Err(e) = crate::update::apply(&info, &file) {
                            self.update = crate::update::UpdateState::Error(e);
                        }
                    }
                    (Err(e), _) => self.update = crate::update::UpdateState::Error(e),
                    (_, other) => self.update = other,
                },
                Bg::Bench(id, r) => {
                    self.tasks.bench_running = None;
                    match r {
                        Ok(b) => {
                            let key = format!("{id}|{}", b.backend);
                            self.s.bench.insert(key, b);
                        }
                        Err(e) => self.notify(crate::trf!("Benchmark selhal: {e}", "Benchmark failed: {e}"), bad()),
                    }
                }
            }
        }
        self.next_bench(ctx);

        // Live preview from the running job.
        if let Some(run) = &self.running {
            let (seq, b, a) = {
                let p = run.prog.preview.lock().unwrap();
                (p.seq, p.before.clone(), p.after.clone())
            };
            if seq != self.preview.seq {
                if let (Some(b), Some(a)) = (b, a) {
                    self.set_textures(ctx, b, a);
                    self.preview.shown = Shown::Live;
                }
                self.preview.seq = seq;
            }
        }
        self.live.busy.store(!self.can_compute(), Ordering::Relaxed);
        self.live.device.store(self.sys.resolve_device(self.s.perf.device), Ordering::Relaxed);
        self.mem_now = self.live.now();
        let prog = self.running.as_ref().map(|r| &r.prog).or(self.preview.motion_run.as_ref());
        if let Some(ai) = prog.map(|p| p.ai.lock().unwrap().clone()).filter(|a| !a.is_empty()) {
            self.ran_on = Some((crate::backend::resolve(self.s.perf.ai), ai));
        }
        // Job finished?
        if self.running.as_ref().is_some_and(|r| r.handle.is_finished()) {
            let run = self.running.take().unwrap();
            let cancelled = run.prog.cancel.load(Ordering::Relaxed);
            let res = run.handle.join().unwrap_or_else(|_| Err(anyhow::anyhow!("the worker crashed")));
            if let Some(it) = self.queue.get_mut(run.idx) {
                it.notes = run.prog.notes.lock().unwrap().clone();
                it.status = match res {
                    Ok(r) => Status::Done(r),
                    Err(_) if cancelled => Status::Cancelled,
                    Err(e) => Status::Failed(format!("{e:#}")),
                };
            }
            if self.batch && !cancelled && !self.stop_after {
                self.start_next(ctx);
            } else {
                self.batch = false;
                self.stop_after = false;
            }
            if self.running.is_none() {
                // Models stay cached between videos of one queue; afterwards give the VRAM back.
                crate::pipeline::unload_models();
                let done = self.queue.iter().filter(|i| matches!(i.status, Status::Done(_))).count();
                let failed = self.queue.iter().filter(|i| matches!(i.status, Status::Failed(_))).count();
                if failed > 0 {
                    self.notify(crate::trf!("Dokončeno: {done} hotovo, {failed} selhalo", "Finished: {done} done, {failed} failed"), warn());
                } else if !cancelled {
                    self.notify(crate::trf!("Hotovo: {}", "Done: {}", videos(done)), good());
                }
                if !ctx.input(|i| i.focused) && self.quitting.is_none() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
                }
                // The last live picture stays until the next click, unless another video is selected by now.
                self.preview.seq = 0;
                if self.selected != Some(run.idx) {
                    if let Some(i) = self.selected.take() {
                        self.select(i);
                    }
                }
            }
        }
    }

    fn quit_after_stop(&mut self) {
        if let Some(r) = &self.running {
            r.prog.cancel.store(true, Ordering::Relaxed);
            self.batch = false;
            self.notify(crate::tr!("Zastavuji a uklízím...", "Stopping and cleaning up..."), warn());
        }
        self.quitting.get_or_insert_with(Instant::now);
    }

    pub fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    /// Close button: while a video is processing (and a tray icon exists) hide to the tray instead of quitting.
    fn handle_close(&mut self, ctx: &egui::Context) {
        let msgs: Vec<crate::tray::TrayMsg> = self.tray_rx.as_ref().map(|r| r.try_iter().collect()).unwrap_or_default();
        for m in msgs {
            match m {
                crate::tray::TrayMsg::Show => self.show_window(ctx),
                crate::tray::TrayMsg::Quit => self.quit_after_stop(),
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.running.is_some() && self.quitting.is_none() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.tray.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                self.hidden = true;
            } else {
                // No tray to keep working in: stop the job, let it delete its unfinished file, then close.
                self.quit_after_stop();
            }
        }
        if let Some(t) = self.quitting {
            // Give the job up to 10 s to stop; whatever it leaves is removed on the next start.
            if self.running.is_none() || t.elapsed() > Duration::from_secs(10) {
                self.tray = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        // Finished while hidden: install a waiting update.
        // Take the state out only when an update is waiting: taking it every frame wiped every check result.
        if self.running.is_none() && matches!(self.update, crate::update::UpdateState::Ready(..)) {
            if let crate::update::UpdateState::Ready(info, file) = std::mem::take(&mut self.update) {
                if let Err(e) = crate::update::apply(&info, &file) {
                    self.update = crate::update::UpdateState::Error(e);
                }
            }
        }
    }

    fn set_textures(&mut self, ctx: &egui::Context, b: (usize, usize, Vec<u8>), a: (usize, usize, Vec<u8>)) {
        let tex = |name: &str, (w, h, d): (usize, usize, Vec<u8>)| ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied([w, h], &d), egui::TextureOptions::LINEAR);
        self.preview.before = Some(tex("before", b));
        self.preview.after = Some(tex("after", a));
    }

    pub fn start_batch(&mut self, ctx: &egui::Context) {
        self.s.save();
        self.pop = None;
        self.drop_motion();
        self.batch = true;
        self.stop_after = false;
        self.batch_started = Some(Instant::now());
        self.start_next(ctx);
        if self.running.is_none() {
            self.batch = false;
            self.notify(crate::tr!("Není co zpracovat, nejdřív přidej videa", "Nothing to process, add videos first"), warn());
        }
    }

    fn start_next(&mut self, ctx: &egui::Context) {
        let Some(idx) = self.queue.iter().position(|i| matches!(i.status, Status::Waiting) && i.probe.as_ref().is_some_and(|p| p.is_ok())) else {
            self.batch = false;
            return;
        };
        self.queue[idx].status = Status::Running;
        self.queue[idx].notes.clear();
        self.selected = Some(idx);
        self.reset_view();
        self.preview.seq = 0;
        self.preview.shown = Shown::Nothing;
        self.preview.source = None;
        if let Some(Ok(p)) = &self.queue[idx].probe {
            // Something to look at until the first finished frame arrives.
            self.grab.source(&self.s, &self.queue[idx].path, p, self.queue[idx].time);
        }
        let prog = Progress::new();
        let caps = self.caps.clone().unwrap_or_default();
        let (s, sys, path, p2, ctx2) = (self.s.clone(), self.sys.clone(), self.queue[idx].path.clone(), prog.clone(), ctx.clone());
        let range = self.queue[idx].range;
        let handle = std::thread::spawn(move || {
            let r = pipeline::run_job(&s, &sys, &caps, &path, range, p2);
            ctx2.request_repaint();
            r
        });
        self.running = Some(Running { idx, prog, handle });
    }

    pub fn request_preview(&mut self, ctx: &egui::Context) {
        if !self.can_compute() || !self.any_step() {
            return;
        }
        let Some(it) = self.selected.and_then(|i| self.queue.get(i)).filter(|i| i.ok_probe().is_some()) else { return };
        let (tx, s, sys, path, t, ctx2) = (self.tx.clone(), self.s.clone(), self.sys.clone(), it.path.clone(), it.time, ctx.clone());
        self.preview.loading = true;
        self.preview.playing = None;
        std::thread::spawn(move || {
            let r = pipeline::preview_frame(&s, &sys, &path, t).map_err(|e| format!("{e:#}"));
            let _ = tx.send(Bg::Preview(path, r));
            ctx2.request_repaint();
        });
    }

    fn ensure_scale(&mut self, ctx: &egui::Context) {
        if !self.s.upscale.enabled || self.up_scale().is_some() || self.scales.contains_key(&self.s.upscale.model) || self.running.is_some() {
            return;
        }
        let id = self.s.upscale.model.clone();
        self.scales.insert(id.clone(), Err("detecting...".into()));
        let path = models::resolve(Path::new(&self.s.models_dir), &id).unwrap_or_else(|_| Path::new(&self.s.models_dir).join(&id));
        let (tx, t, ctx2) = (self.tx.clone(), pipeline::target(&self.s, &self.sys), ctx.clone());
        std::thread::spawn(move || {
            let r = pipeline::model_scale(&path, &t).map_err(|e| e.to_string());
            let _ = tx.send(Bg::Scale(id, r));
            ctx2.request_repaint();
        });
    }

    /// Run queued benchmarks one at a time (never while a video is processing).
    fn next_bench(&mut self, ctx: &egui::Context) {
        if self.tasks.bench_queue.is_empty() || !self.can_compute() {
            return;
        }
        let id = self.tasks.bench_queue.remove(0);
        let Some(m) = self.model(&id).cloned() else { return };
        self.tasks.bench_running = Some(id.clone());
        let (tx, s, sys, ctx2) = (self.tx.clone(), self.s.clone(), self.sys.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = pipeline::benchmark(&s, &sys, &m).map_err(|e| format!("{e:#}"));
            let _ = tx.send(Bg::Bench(id, r));
            ctx2.request_repaint();
        });
    }

    pub fn plan_of(&self, it: &Item) -> Option<Plan> {
        Some(pipeline::plan(&self.s, &pipeline::probe_part(it.ok_probe()?, it.range), self.up_scale().unwrap_or(2)))
    }

    pub fn current_plan(&self) -> Option<Plan> {
        self.selected.and_then(|i| self.queue.get(i)).and_then(|it| self.plan_of(it))
    }

    /// Seconds for everything that waits, how many videos that is, and whether the speed was measured here.
    pub fn queue_time(&self) -> (f64, usize, bool) {
        let (up, it) = (self.model(&self.s.upscale.model), self.model(&self.s.interp.model));
        let plans: Vec<Plan> = self.queue.iter().filter(|i| matches!(i.status, Status::Waiting)).filter_map(|i| self.plan_of(i)).collect();
        let each: Vec<(f64, bool)> = plans.iter().map(|p| pipeline::estimate_time(&self.s, &self.sys, p, up, it)).collect();
        (each.iter().map(|e| e.0).sum(), each.len(), each.iter().all(|e| e.1))
    }

    pub fn remove(&mut self, i: usize) {
        self.queue.remove(i);
        if let Some(r) = &mut self.running {
            if r.idx > i {
                r.idx -= 1;
            }
        }
        match self.selected {
            Some(s) if s > i => self.selected = Some(s - 1),
            Some(s) if s == i => {
                self.selected = None;
                if self.running.is_none() {
                    self.drop_motion();
                    self.preview.shown = Shown::Nothing;
                    self.preview.source = None;
                }
                if !self.queue.is_empty() {
                    self.select(i.min(self.queue.len() - 1));
                }
            }
            _ => {}
        }
    }

    pub fn clear_finished(&mut self) {
        for i in (0..self.queue.len()).rev() {
            if !matches!(self.queue[i].status, Status::Waiting | Status::Running) {
                self.remove(i);
            }
        }
    }

    pub fn stop(&mut self) {
        if let Some(r) = &self.running {
            r.prog.cancel.store(true, Ordering::Relaxed);
        }
        self.batch = false;
    }
}

/// "1 video", "3 videos" (Czech has three forms).
pub fn videos(n: usize) -> String {
    match n {
        1 => "1 video".into(),
        2..=4 => crate::trf!("{n} videa", "{n} videos"),
        _ => crate::trf!("{n} videí", "{n} videos"),
    }
}

pub fn is_video(p: &Path) -> bool {
    p.is_file() && p.extension().is_some_and(|e| VIDEO_EXT.iter().any(|v| e.eq_ignore_ascii_case(v)))
}

fn natural_key(p: &Path) -> String {
    let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let mut out = String::new();
    let mut num = String::new();
    for c in name.chars() {
        if c.is_ascii_digit() {
            num.push(c);
        } else {
            if !num.is_empty() {
                out.push_str(&format!("{num:0>12}"));
                num.clear();
            }
            out.push(c);
        }
    }
    if !num.is_empty() {
        out.push_str(&format!("{num:0>12}"));
    }
    out
}

pub fn fps_text(f: f64) -> String {
    let s = format!("{f:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl eframe::App for App {
    #[cfg(debug_assertions)]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        crate::shot::input(raw);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let dark = self.s.theme.is_dark(&ctx);
        if dark != theme::is_dark() {
            theme::apply(&ctx, dark);
        }
        theme::paint_background(&ctx);
        self.poll(&ctx);
        self.handle_close(&ctx);
        self.ensure_scale(&ctx);
        self.fit_zoom(&ctx);

        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        for p in dropped {
            self.add_path(&ctx, p);
        }

        if !self.cjk && self.queue.iter().any(|i| theme::needs_cjk(&i.name())) {
            self.cjk = true;
            theme::setup_fonts(&ctx, true);
        }
        self.keys(&ctx);
        self.tick_motion(&ctx);
        self.main_window(ui, &ctx);
        self.setup_window(&ctx);
        self.models_window(&ctx);
        self.settings_window(&ctx);

        let now = serde_json::to_string(&self.s).unwrap_or_default();
        if now != self.saved {
            self.s.save();
            self.saved = now;
        }
        #[cfg(debug_assertions)]
        crate::shot::step(self, &ctx);
        let bg_busy = self.tasks.setup.is_some() || self.tasks.download.is_some() || self.tasks.bench_running.is_some();
        if self.running.is_some() || self.preview.loading || self.preview.motion_run.is_some() || bg_busy {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if self.message.as_ref().is_some_and(|m| m.2.elapsed() < Duration::from_secs(6)) {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

impl App {
    /// Applies the UI size from settings, capped so the layout still fits the window.
    fn fit_zoom(&mut self, ctx: &egui::Context) {
        let z = ctx.zoom_factor();
        if self.applied_zoom > 0.0 && (z - self.applied_zoom).abs() > 1e-3 {
            // Changed by egui's own Ctrl +/- / Ctrl 0 keys.
            self.s.ui_scale = z.clamp(0.5, 3.0);
        }
        let r = ctx.content_rect();
        if r.width() < 300.0 || r.height() < 200.0 || ctx.input(|i| i.viewport().minimized == Some(true)) {
            // Minimized or not laid out yet: the size says nothing about the window.
            return;
        }
        let eff = self.s.ui_scale.min(self.max_zoom(ctx)).clamp(0.5, 3.0);
        if (eff - z).abs() > 1e-3 {
            ctx.set_zoom_factor(eff);
        }
        self.applied_zoom = eff;
    }

    /// Largest UI size that fits the current window.
    pub fn max_zoom(&self, ctx: &egui::Context) -> f32 {
        let base = ctx.content_rect().size() * ctx.zoom_factor(); // window size in points at 100 %
        (base.x / MIN_LAYOUT.x).min(base.y / MIN_LAYOUT.y)
    }
}

/// The smallest layout the window is designed for, in points at 100 %.
/// The UI size is capped so the window always has at least this much room.
const MIN_LAYOUT: egui::Vec2 = egui::vec2(1040.0, 620.0);

#[cfg(test)]
mod tests {
    // A clickable card with a button on it: the button must get the click (it did not when the card's
    // click area was registered after the content).
    fn click_button(card_first: bool) -> (bool, bool) {
        let ctx = egui::Context::default();
        let (mut button_rect, mut button, mut card) = (egui::Rect::NOTHING, false, false);
        for frame in 0..4 {
            let mut input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
            if frame >= 1 {
                let p = button_rect.center();
                input.events.push(egui::Event::PointerMoved(p));
                if frame == 2 {
                    input.events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
                    input.events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
                }
            }
            let mut out = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    if card_first {
                        let r = ui.scope_builder(egui::UiBuilder::new().sense(egui::Sense::click()), |ui| {
                            ui.set_min_size(egui::vec2(300.0, 80.0));
                            let b = ui.button("x");
                            button_rect = b.rect;
                            button |= b.clicked();
                        });
                        card |= r.response.clicked();
                    } else {
                        let r = egui::Frame::new().show(ui, |ui| {
                            ui.set_min_size(egui::vec2(300.0, 80.0));
                            let b = ui.button("x");
                            button_rect = b.rect;
                            button |= b.clicked();
                        });
                        card |= r.response.interact(egui::Sense::click()).clicked();
                    }
                });
            });
            out.textures_delta.clear();
        }
        (button, card)
    }

    #[test]
    fn buttons_on_a_clickable_card_get_their_clicks() {
        assert_eq!(click_button(false), (false, true), "old layout: the card swallowed the click");
        assert_eq!(click_button(true), (true, false), "new layout: the button gets the click");
    }
}
