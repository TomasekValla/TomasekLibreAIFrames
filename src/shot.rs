// Development only (debug builds): runs the window off-screen through a list of steps and saves a PNG of each.
//   TLAF_SHOT=folder             where the pictures go
//   TLAF_SHOT_SIZE=1480x900      window size in points
//   TLAF_SHOT_STEPS="name[@secs]:action,action;name:..."
// Actions stay in effect for the following steps ("close" closes every panel and window):
//   pop=smooth|smoothmodel|sharp|sharpmodel|format|folder|details   models=0|1   settings=0|1|2   setup   close
//   dark light cs en   size=1100x680   view=split|side|flip   still   play   start   stop   fullscreen
//   click=X/Y  hover=X/Y  drag=X/Y/X2/Y2  scroll=X/Y/AMOUNT  key=Space   wait (until nothing is computing)
use crate::app::{App, Pop};
use crate::settings::{ThemeMode, View};
use egui::{pos2, Event, PointerButton, Pos2};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct State {
    steps: VecDeque<(String, f32, Vec<String>)>,
    since: Option<Instant>,
    started: Instant,
    /// Input events, one group per frame.
    events: VecDeque<Vec<Event>>,
    shooting: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static SAVED: AtomicBool = AtomicBool::new(false);

fn var(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

pub fn active() -> bool {
    var("TLAF_SHOT").is_some()
}

fn size_of(v: &str) -> Option<egui::Vec2> {
    v.split_once('x').and_then(|(a, b)| Some(egui::vec2(a.parse().ok()?, b.parse().ok()?)))
}

pub fn adjust(mut o: eframe::NativeOptions) -> eframe::NativeOptions {
    if !active() {
        return o;
    }
    let size = var("TLAF_SHOT_SIZE").and_then(|v| size_of(&v)).unwrap_or(egui::vec2(1480.0, 900.0));
    let steps = var("TLAF_SHOT_STEPS").unwrap_or("main".into());
    let steps = steps
        .split(';')
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            let (head, acts) = s.trim().split_once(':').unwrap_or((s.trim(), ""));
            let (name, secs) = head.split_once('@').unwrap_or((head, "0.6"));
            (name.to_string(), secs.parse().unwrap_or(0.6), acts.split(',').filter(|a| !a.is_empty()).map(str::to_string).collect())
        })
        .collect();
    *STATE.lock().unwrap() = Some(State { steps, since: None, started: Instant::now(), events: VecDeque::new(), shooting: false });
    // Far outside every monitor, never focused, not in the taskbar.
    o.viewport = o.viewport.with_inner_size(size).with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);
    o
}

pub fn input(raw: &mut egui::RawInput) {
    if let Some(st) = STATE.lock().unwrap().as_mut() {
        raw.focused = true;
        raw.events.retain(|e| !matches!(e, Event::PointerGone | Event::WindowFocused(false)));
        if let Some(e) = st.events.pop_front() {
            raw.events.extend(e);
        }
    }
}

fn act(app: &mut App, ctx: &egui::Context, st: &mut State, a: &str) {
    let (k, v) = a.split_once('=').unwrap_or((a, ""));
    let n: Vec<f32> = v.split('/').filter_map(|x| x.parse().ok()).collect();
    let press = |p: Pos2, pressed: bool| vec![Event::PointerMoved(p), Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Default::default() }];
    match k {
        "pop" => {
            app.pop = Some(match v {
                "smooth" => Pop::Smooth,
                "smoothmodel" => Pop::SmoothModel,
                "sharp" => Pop::Sharp,
                "sharpmodel" => Pop::SharpModel,
                "format" => Pop::Format,
                "folder" => Pop::Folder,
                _ => Pop::Details,
            })
        }
        "models" => (app.show_models, app.models_tab) = (true, n[0] as usize),
        "settings" => (app.show_settings, app.settings_tab) = (true, n[0] as usize),
        "setup" => app.show_setup = true,
        "zoom" => app.s.ui_scale = v.parse().unwrap_or(1.0),
        // Made-up hardware, for pictures that go public.
        "anon" => {
            (app.sys.cpu_name, app.sys.os) = ("Ryzen 5 5600".into(), "Windows 11".into());
            app.sys.gpus.iter_mut().for_each(|g| (g.name, g.vram) = ("GeForce RTX 3060".into(), 12 << 30));
        }
        "ranon" => app.ran_on = Some((crate::backend::resolve(app.s.perf.ai), v.into())),
        "close" => (app.pop, app.show_models, app.show_settings, app.show_setup) = (None, false, false, false),
        "dark" => app.s.theme = ThemeMode::Dark,
        "light" => app.s.theme = ThemeMode::Light,
        "cs" | "en" => {
            app.s.czech = k == "cs";
            crate::i18n::set_english(k == "en");
        }
        "size" => ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size_of(v).unwrap())),
        "view" => app.s.view = if v == "side" { View::Side } else if v == "flip" { View::Flip } else { View::Split },
        "still" => app.request_preview(ctx),
        "play" => app.toggle_play(ctx),
        "start" => app.start_batch(ctx),
        "stop" => app.stop(),
        "fullscreen" => app.fullscreen = !app.fullscreen,
        "hover" => st.events.push_back(vec![Event::PointerMoved(pos2(n[0], n[1]))]),
        "click" => {
            let p = pos2(n[0], n[1]);
            st.events.extend([vec![Event::PointerMoved(p)], press(p, true), press(p, false)]);
        }
        "drag" => {
            let (a, b) = (pos2(n[0], n[1]), pos2(n[2], n[3]));
            st.events.extend([vec![Event::PointerMoved(a)], press(a, true)]);
            st.events.extend((1..=8).map(|i| vec![Event::PointerMoved(a + (b - a) * (i as f32 / 8.0))]));
            st.events.push_back(press(b, false));
        }
        "scroll" => {
            st.events.push_back(vec![Event::PointerMoved(pos2(n[0], n[1]))]);
            st.events.push_back(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, n[2]), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Default::default() }]);
        }
        "key" => {
            if let Some(key) = egui::Key::from_name(v) {
                for pressed in [true, false] {
                    st.events.push_back(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() }]);
                }
            }
        }
        _ => {}
    }
}

pub fn step(app: &mut App, ctx: &egui::Context) {
    let mut guard = STATE.lock().unwrap();
    let Some(st) = guard.as_mut() else { return };
    ctx.request_repaint_after(Duration::from_millis(30));
    if SAVED.swap(false, Ordering::Relaxed) {
        st.steps.pop_front();
        st.since = None;
        st.shooting = false;
    }
    // Give the start (file info, encoder check) a moment.
    if st.shooting || st.started.elapsed().as_secs_f32() < 2.0 {
        return;
    }
    let Some((name, secs, acts)) = st.steps.front().cloned() else {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        return;
    };
    let Some(since) = st.since else {
        for a in &acts {
            act(app, ctx, st, a);
        }
        st.since = Some(Instant::now());
        return;
    };
    let busy = acts.iter().any(|a| a == "wait") && (app.preview.loading || app.preview.motion_run.is_some() || app.running.is_some() || app.tasks.bench_running.is_some());
    if since.elapsed().as_secs_f32() < secs || busy || !st.events.is_empty() {
        return;
    }
    st.shooting = true;
    let out = std::path::Path::new(&var("TLAF_SHOT").unwrap_or_default()).join(format!("{name}.png"));
    let sel = app.selected.and_then(|i| app.queue.get(i));
    println!("{name}: pop {:?}, shown {:?}, time {:.2}, range {:?}, queue {}, fps {:?} {}, size {:?} {}x{}", app.pop, app.preview.shown, sel.map_or(0.0, |i| i.time), sel.and_then(|i| i.range), app.queue.len(), app.s.interp.mode, app.s.interp.target_fps, app.s.upscale.target, app.s.upscale.width, app.s.upscale.height);
    let ctx2 = ctx.clone();
    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img: std::sync::Arc<egui::ColorImage>| {
        use eframe::icon_data::IconDataExt;
        let data = egui::IconData { rgba: img.pixels.iter().flat_map(|c| c.to_array()).collect(), width: img.size[0] as u32, height: img.size[1] as u32 };
        if let Ok(png) = data.to_png_bytes() {
            let _ = std::fs::write(&out, png);
        }
        SAVED.store(true, Ordering::Relaxed);
        ctx2.request_repaint();
    })));
}
