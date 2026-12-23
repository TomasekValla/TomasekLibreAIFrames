// Pictures for the window (queue thumbnails, the timeline strip, the frame under the playhead), read by
// one-shot FFmpeg processes. Three quiet workers, so a folder with 200 videos never starts 200 processes.
use crate::app::Bg;
use crate::ffmpeg::{self, Probe};
use crate::settings::Settings;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Number of pictures read for the timeline strip.
pub const STRIP: usize = 12;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slot {
    Thumb,
    Strip(usize),
    /// The frame shown big; carries its time.
    Source(f64),
}

pub struct Picture {
    pub path: PathBuf,
    pub slot: Slot,
    /// Where in the video the picture is from.
    pub time: f64,
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

struct Req {
    s: Settings,
    path: PathBuf,
    slot: Slot,
    time: f64,
    w: u32,
    h: u32,
}

pub struct Grabber {
    thumb: Sender<Req>,
    strip: Sender<Req>,
    source: Sender<Req>,
}

fn worker(rx: Receiver<Req>, latest_only: bool, tx: Sender<Bg>, ctx: egui::Context) {
    while let Ok(mut r) = rx.recv() {
        if latest_only {
            // While scrubbing only the newest position matters.
            while let Ok(n) = rx.try_recv() {
                r = n;
            }
        }
        let mut got = ffmpeg::grab(&r.s, &r.path, r.time, r.w, r.h);
        if r.slot == Slot::Thumb {
            // Films fade in and out: a black picture says nothing, so look further into the video (30 %, 50 %).
            for k in [3.0, 5.0] {
                if !got.as_ref().is_ok_and(|p| dark(p)) {
                    break;
                }
                if let Some(p) = ffmpeg::grab(&r.s, &r.path, r.time * k, r.w, r.h).ok().filter(|p| !dark(p)) {
                    got = Ok(p);
                    r.time *= k;
                }
            }
        }
        if let Ok(rgba) = got {
            let _ = tx.send(Bg::Picture(Picture { path: r.path, slot: r.slot, time: r.time, size: [r.w as usize, r.h as usize], rgba }));
            ctx.request_repaint();
        }
    }
}

/// Nearly black all over.
fn dark(rgba: &[u8]) -> bool {
    let sum: u64 = rgba.chunks_exact(4).map(|p| p[0] as u64 + p[1] as u64 + p[2] as u64).sum();
    sum < 3 * 12 * (rgba.len() as u64 / 4)
}

/// Size for a picture `h` high (never larger than the video itself), even numbers for FFmpeg.
fn scaled(p: &Probe, h: f64) -> (u32, u32) {
    let k = (h / p.height.max(1) as f64).min(1.0);
    let even = |v: f64| (((v / 2.0).round() as u32) * 2).max(2);
    (even(p.width as f64 * k), even(p.height as f64 * k))
}

impl Grabber {
    pub fn new(tx: Sender<Bg>, ctx: &egui::Context) -> Self {
        let start = |latest: bool| {
            let (qtx, rx) = channel();
            let (tx, ctx) = (tx.clone(), ctx.clone());
            std::thread::spawn(move || worker(rx, latest, tx, ctx));
            qtx
        };
        Self { thumb: start(false), strip: start(false), source: start(true) }
    }

    pub fn thumb(&self, s: &Settings, path: &std::path::Path, p: &Probe, time: f64) {
        let (w, h) = scaled(p, 180.0);
        let _ = self.thumb.send(Req { s: s.clone(), path: path.into(), slot: Slot::Thumb, time, w, h });
    }

    pub fn strip(&self, s: &Settings, path: &std::path::Path, p: &Probe) {
        let (w, h) = scaled(p, 140.0);
        for i in 0..STRIP {
            let time = p.duration * (i as f64 + 0.5) / STRIP as f64;
            let _ = self.strip.send(Req { s: s.clone(), path: path.into(), slot: Slot::Strip(i), time, w, h });
        }
    }

    pub fn source(&self, s: &Settings, path: &std::path::Path, p: &Probe, time: f64) {
        let (w, h) = scaled(p, 1440.0);
        let _ = self.source.send(Req { s: s.clone(), path: path.into(), slot: Slot::Source(time), time, w, h });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_pictures_are_recognised() {
        assert!(dark(&[4, 4, 4, 255].repeat(100)));
        assert!(!dark(&[60, 40, 20, 255].repeat(100)));
    }

    #[test]
    fn pictures_keep_the_proportions_and_never_grow() {
        let p = |w, h| Probe { width: w, height: h, ..Default::default() };
        assert_eq!(scaled(&p(1920, 1080), 180.0), (320, 180));
        assert_eq!(scaled(&p(1080, 1920), 180.0), (102, 180));
        assert_eq!(scaled(&p(64, 48), 180.0), (64, 48));
    }
}
