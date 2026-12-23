// Model catalog (curated, downloadable from the original sources), installed-model scan and the downloader.
// Model files are never shipped with the app: each one is fetched from its author's release and checked by SHA-256.
use anyhow::{anyhow, Context, Result};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Interpolate,
    Upscale,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Content {
    Anime,
    RealLife,
    Any,
}

pub struct Entry {
    /// Path inside the models folder (forward slashes); also the settings key.
    pub id: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    pub content: Content,
    pub scale: Option<u32>,
    /// Curated quality score 0-10 (community comparisons, not a measurement). Higher = better.
    pub quality: f32,
    /// Curated speed 1 (slow) - 5 (fast), until a benchmark on this machine replaces it.
    pub speed: u8,
    /// Rough GPU memory for activations per input megapixel, in MB (replaced by measurements when available).
    pub mb_per_mp: f32,
    pub desc: &'static str,
    pub license: &'static str,
    pub source: &'static str,
    pub url: &'static str,
    /// Path of the .onnx inside a .7z archive; None = the URL is the .onnx itself.
    pub inner: Option<&'static str>,
    pub download_size: u64,
    pub size: u64,
    pub sha256: &'static str,
    pub recommended: bool,
}

const PACK: &str = "https://github.com/AmusementClub/vs-mlrt/releases/download/v16.4.test1/models.v16.4.test1.7z";
const PACK_SIZE: u64 = 852_114_227;

macro_rules! url {
    (VSMLRT, $p:literal) => {
        concat!("https://github.com/AmusementClub/vs-mlrt/releases/download", $p)
    };
    (PHH, $p:literal) => {
        concat!("https://github.com/Phhofm/models/releases/download", $p)
    };
}

pub const CATALOG: &[Entry] = &[
    // ---- interpolation ----
    Entry { id: "rife_v2/rife_v4.26_heavy.onnx", name: "RIFE 4.26 Heavy", kind: Kind::Interpolate, content: Content::Any, scale: None, quality: 9.3, speed: 2, mb_per_mp: 1000.0,
        desc: "Best overall. Newest heavy RIFE - clean lines in anime, stable textures in real footage.",
        license: "MIT", source: "https://github.com/hzwer/Practical-RIFE", url: url!(VSMLRT, "/external-models/rife_v4.26_heavy.7z"), inner: Some("rife_v2/rife_v4.26_heavy.onnx"),
        download_size: 21_261_063, size: 22_981_573, sha256: "990ceae958e3da49a112125fa2ba3d1bcc361e97012e609492e37f33527d7955", recommended: true },
    Entry { id: "rife_v2/rife_v4.25_heavy.onnx", name: "RIFE 4.25 Heavy", kind: Kind::Interpolate, content: Content::Any, scale: None, quality: 9.1, speed: 1, mb_per_mp: 1400.0,
        desc: "Previous heavy model, biggest network. Sometimes better on real footage with large motion.",
        license: "MIT", source: "https://github.com/hzwer/Practical-RIFE", url: url!(VSMLRT, "/external-models/rife_v4.25_heavy.7z"), inner: Some("rife_v2/rife_v4.25_heavy.onnx"),
        download_size: 80_440_268, size: 86_685_613, sha256: "8c2643c13a9ddca1e6b475322cbaafd0e6903e054e000c9193c18bccddce6626", recommended: false },
    Entry { id: "rife_v2/rife_v4.26.onnx", name: "RIFE 4.26", kind: Kind::Interpolate, content: Content::Any, scale: None, quality: 8.8, speed: 3, mb_per_mp: 850.0,
        desc: "Very good quality, noticeably faster than Heavy.",
        license: "MIT", source: "https://github.com/hzwer/Practical-RIFE", url: url!(VSMLRT, "/external-models/rife_v4.26.7z"), inner: Some("rife_v2/rife_v4.26.onnx"),
        download_size: 19_591_599, size: 22_748_049, sha256: "af25762dfec02a4bbb949decea63988b01fa56c46c0ff9dc66ac8e2f12cbb661", recommended: true },
    Entry { id: "rife_v2/rife_v4.25_lite.onnx", name: "RIFE 4.25 Lite", kind: Kind::Interpolate, content: Content::Any, scale: None, quality: 7.8, speed: 5, mb_per_mp: 500.0,
        desc: "Fast. For previews, weak GPUs, or 8K and above.",
        license: "MIT", source: "https://github.com/hzwer/Practical-RIFE", url: url!(VSMLRT, "/external-models/rife_v4.25_lite.7z"), inner: Some("rife_v2/rife_v4.25_lite.onnx"),
        download_size: 20_936_472, size: 22_538_831, sha256: "610b5de57cdcfbcce9914c23e60a1cd357779a6f9582a1bcfcb035f8eb38509b", recommended: false },
    // ---- anime upscaling ----
    Entry { id: "RealESRGANv2/animejanaiV3-HD-L2.onnx", name: "AnimeJaNai V3 HD L2", kind: Kind::Upscale, content: Content::Anime, scale: Some(2), quality: 8.8, speed: 4, mb_per_mp: 800.0,
        desc: "Anime 1080p to 4K. Balanced cleanup and sharpening. The best all-round anime choice.",
        license: "CC BY-NC-SA 4.0", source: "https://github.com/the-database/mpv-AnimeJaNai", url: url!(VSMLRT, "/contrib-models/AnimeJaNai_v3.7z"), inner: Some("RealESRGANv2/animejanaiV3-HD-L2.onnx"),
        download_size: 3_524_861, size: 1_224_302, sha256: "5efe1a8d65e02e09b5d408202477f009a6653e386ee3757105e541774879bdc1", recommended: true },
    Entry { id: "RealESRGANv2/Ani4Kv2-G6i2-Compact.onnx", name: "Ani4K v2 Compact", kind: Kind::Upscale, content: Content::Anime, scale: Some(2), quality: 8.7, speed: 3, mb_per_mp: 800.0,
        desc: "Anime 2x with crisper lines than AnimeJaNai. Best on clean Blu-ray sources.",
        license: "CC BY-NC 4.0", source: "https://openmodeldb.info/models/2x-Ani4Kv2-G6i2-Compact", url: url!(VSMLRT, "/contrib-models/ani4k_v2_v2.7z"), inner: Some("RealESRGANv2/Ani4Kv2-G6i2-Compact.onnx"),
        download_size: 2_831_401, size: 2_412_908, sha256: "82e533a8c534d37ee19600a1661d59dfb57f911d809539418cfa4329920f7085", recommended: false },
    Entry { id: "RealESRGANv2/animejanaiV3-HD-L3.onnx", name: "AnimeJaNai V3 HD L3", kind: Kind::Upscale, content: Content::Anime, scale: Some(2), quality: 8.6, speed: 3, mb_per_mp: 800.0,
        desc: "Anime 1080p to 4K. Strongest cleanup - for noisy or heavily compressed sources.",
        license: "CC BY-NC-SA 4.0", source: "https://github.com/the-database/mpv-AnimeJaNai", url: url!(VSMLRT, "/contrib-models/AnimeJaNai_v3.7z"), inner: Some("RealESRGANv2/animejanaiV3-HD-L3.onnx"),
        download_size: 3_524_861, size: 2_412_148, sha256: "babd3dd2904d74d0d24f7468f25dd39fc65fa825d4ea43b2cb30e13b8d39cc31", recommended: false },
    Entry { id: "cugan/pro-conservative-up2x.onnx", name: "Real-CUGAN Pro 2x", kind: Kind::Upscale, content: Content::Anime, scale: Some(2), quality: 8.4, speed: 2, mb_per_mp: 2500.0,
        desc: "Anime 2x, very faithful lines, gentle on detail. Good for older anime. (Part of a large 850 MB pack.)",
        license: "MIT", source: "https://github.com/bilibili/ailab/tree/main/Real-CUGAN", url: PACK, inner: Some("models/cugan/pro-conservative-up2x.onnx"),
        download_size: PACK_SIZE, size: 5_148_695, sha256: "391a30605ca4101b54ff968728512b344ef277d8dbd1f686b12f0bf6c0c2d9e8", recommended: false },
    Entry { id: "RealESRGANv2/animejanaiV3-HD-L1.onnx", name: "AnimeJaNai V3 HD L1", kind: Kind::Upscale, content: Content::Anime, scale: Some(2), quality: 8.3, speed: 5, mb_per_mp: 500.0,
        desc: "Anime 1080p to 4K. Mildest cleanup and fastest, keeps the most original detail.",
        license: "CC BY-NC-SA 4.0", source: "https://github.com/the-database/mpv-AnimeJaNai", url: url!(VSMLRT, "/contrib-models/AnimeJaNai_v3.7z"), inner: Some("RealESRGANv2/animejanaiV3-HD-L1.onnx"),
        download_size: 3_524_861, size: 186_004, sha256: "d328ff0b2fc36145af167093d951ac6fd577e8be26fe0e48764557ac94e03877", recommended: false },
    Entry { id: "cugan/up2x-latest-conservative.onnx", name: "Real-CUGAN 2x", kind: Kind::Upscale, content: Content::Anime, scale: Some(2), quality: 8.2, speed: 2, mb_per_mp: 2500.0,
        desc: "Anime 2x, conservative. (Part of a large 850 MB pack.)",
        license: "MIT", source: "https://github.com/bilibili/ailab/tree/main/Real-CUGAN", url: PACK, inner: Some("models/cugan/up2x-latest-conservative.onnx"),
        download_size: PACK_SIZE, size: 5_148_559, sha256: "555bca3eb90caa37c7e1a02aec9cda3ca8479f252746c1885d382f87312f651c", recommended: false },
    Entry { id: "RealESRGANv2/Ani4Kv2-G6i2-UltraCompact.onnx", name: "Ani4K v2 UltraCompact", kind: Kind::Upscale, content: Content::Anime, scale: Some(2), quality: 8.1, speed: 4, mb_per_mp: 600.0,
        desc: "Anime 2x, fast version of Ani4K.",
        license: "CC BY-NC 4.0", source: "https://openmodeldb.info/models/2x-Ani4Kv2-G6i2-UltraCompact", url: url!(VSMLRT, "/contrib-models/ani4k_v2_v2.7z"), inner: Some("RealESRGANv2/Ani4Kv2-G6i2-UltraCompact.onnx"),
        download_size: 2_831_401, size: 1_224_535, sha256: "7bcc365d2c3a474402eecdd0f98c861e4dcbe5b08cdb7300e53283b7bdf61b5a", recommended: false },
    Entry { id: "cugan/up2x-latest-no-denoise.onnx", name: "Real-CUGAN 2x no-denoise", kind: Kind::Upscale, content: Content::Anime, scale: Some(2), quality: 8.1, speed: 2, mb_per_mp: 2500.0,
        desc: "Anime 2x without denoising, for very clean sources. (Part of a large 850 MB pack.)",
        license: "MIT", source: "https://github.com/bilibili/ailab/tree/main/Real-CUGAN", url: PACK, inner: Some("models/cugan/up2x-latest-no-denoise.onnx"),
        download_size: PACK_SIZE, size: 5_148_559, sha256: "3587278c3a7e62bbcb00a23b4de291ff906f62a88856ee457cbe4211cc593574", recommended: false },
    Entry { id: "cugan/up4x-latest-conservative.onnx", name: "Real-CUGAN 4x", kind: Kind::Upscale, content: Content::Anime, scale: Some(4), quality: 7.9, speed: 1, mb_per_mp: 5000.0,
        desc: "Anime 4x (480p/720p to 4K). (Part of a large 850 MB pack.)",
        license: "MIT", source: "https://github.com/bilibili/ailab/tree/main/Real-CUGAN", url: PACK, inner: Some("models/cugan/up4x-latest-conservative.onnx"),
        download_size: PACK_SIZE, size: 5_638_021, sha256: "7c109b9ccac88044a129ef6065be3efd1c45b73c0815ff208da79383af67507a", recommended: false },
    Entry { id: "cugan/up2x-latest-denoise3x.onnx", name: "Real-CUGAN 2x denoise", kind: Kind::Upscale, content: Content::Anime, scale: Some(2), quality: 7.8, speed: 2, mb_per_mp: 2500.0,
        desc: "Anime 2x with strong denoising for noisy sources. (Part of a large 850 MB pack.)",
        license: "MIT", source: "https://github.com/bilibili/ailab/tree/main/Real-CUGAN", url: PACK, inner: Some("models/cugan/up2x-latest-denoise3x.onnx"),
        download_size: PACK_SIZE, size: 5_148_559, sha256: "7bcb0510f9f989e681a51d39b7170883d3d5e75f1ec23ef5146e8ea50c3cc845", recommended: false },
    Entry { id: "RealESRGANv2/realesr-animevideov3.onnx", name: "Real-ESRGAN AnimeVideo v3", kind: Kind::Upscale, content: Content::Anime, scale: Some(4), quality: 7.0, speed: 5, mb_per_mp: 600.0,
        desc: "Anime 4x, very fast, but smooths textures (the video2x default). (Part of a large 850 MB pack.)",
        license: "BSD-3-Clause", source: "https://github.com/xinntao/Real-ESRGAN", url: PACK, inner: Some("models/RealESRGANv2/realesr-animevideov3.onnx"),
        download_size: PACK_SIZE, size: 2_490_781, sha256: "58425bdf2a28df7109aeefdc94d1b7366eac85414f6cd6f2fba41259f9d3307f", recommended: false },
    // ---- real-life upscaling ----
    Entry { id: "real/2xPublic_realplksr_dysample_layernorm_real_fp32_op17.onnx", name: "RealPLKSR 2x Real", kind: Kind::Upscale, content: Content::RealLife, scale: Some(2), quality: 8.7, speed: 1, mb_per_mp: 2000.0,
        desc: "Real footage 2x, newest model here (2025). Natural look without invented detail. Very slow for video: it only accepts 256 px tiles, and on DirectML (Windows) it runs about 2x slower again to avoid a driver stripe defect.",
        license: "Apache-2.0", source: "https://github.com/Phhofm/models/releases/tag/2xPublic_realplksr_dysample_layernorm_real", url: url!(PHH, "/2xPublic_realplksr_dysample_layernorm_real/2xPublic_realplksr_dysample_layernorm_real_fp32_op17.onnx"), inner: None,
        download_size: 29_792_727, size: 29_792_727, sha256: "4c5c658893c927af11238d4aa767a7cb0bfcae773b98a7da3a6c486efa024f5f", recommended: false },
    Entry { id: "real/4xNomos2_otf_esrgan_fp16_opset17.onnx", name: "Nomos2 OTF ESRGAN 4x", kind: Kind::Upscale, content: Content::RealLife, scale: Some(4), quality: 8.5, speed: 1, mb_per_mp: 7000.0,
        desc: "Real footage 4x, robust against noise, blur and compression. Heavy.",
        license: "CC BY 4.0", source: "https://github.com/Phhofm/models/releases/tag/4xNomos2_otf_esrgan", url: url!(PHH, "/4xNomos2_otf_esrgan/4xNomos2_otf_esrgan_fp16_opset17.onnx"), inner: None,
        download_size: 33_606_054, size: 33_606_054, sha256: "b28be99ae7b924d5625f5a57e0ba974b872daf4add186477fad983828a8a3cc4", recommended: false },
    Entry { id: "real/4xNomos2_hq_mosr_fp32.onnx", name: "Nomos2 HQ MoSR 4x", kind: Kind::Upscale, content: Content::RealLife, scale: Some(4), quality: 8.0, speed: 1, mb_per_mp: 5000.0,
        desc: "Real footage 4x for good-quality sources. Heavy at video sizes (about 1 fps at 720p).",
        license: "CC BY 4.0", source: "https://github.com/Phhofm/models/releases/tag/4xNomos2_hq_mosr", url: url!(PHH, "/4xNomos2_hq_mosr/4xNomos2_hq_mosr_fp32.onnx"), inner: None,
        download_size: 17_288_863, size: 17_288_863, sha256: "f31fde6bd0e3475759aa5677d37b43b4e660d75e3629cd096bbc590feb746808", recommended: true },
];

/// Licences that forbid commercial use of the model.
pub fn non_commercial(license: &str) -> bool {
    license.contains("-NC")
}

impl Entry {
    /// Description in the language of the app.
    pub fn about(&self) -> &'static str {
        if crate::i18n::is_en() { self.desc } else { self.czech() }
    }

    fn czech(&self) -> &'static str {
        match self.id.rsplit('/').next().unwrap_or("") {
            "rife_v4.26_heavy.onnx" => "Celkově nejlepší. Nejnovější velký RIFE: čisté linky v anime, stabilní textury v reálných záběrech.",
            "rife_v4.25_heavy.onnx" => "Předchozí velký model, největší síť. Někdy lepší u reálných záběrů s velkým pohybem.",
            "rife_v4.26.onnx" => "Velmi dobrá kvalita, znatelně rychlejší než Heavy.",
            "rife_v4.25_lite.onnx" => "Rychlý. Na náhledy, slabší grafiky nebo 8K a víc.",
            "animejanaiV3-HD-L2.onnx" => "Anime z 1080p do 4K. Vyvážené čištění a ostření, nejlepší univerzální volba pro anime.",
            "Ani4Kv2-G6i2-Compact.onnx" => "Anime 2×, ostřejší linky než AnimeJaNai. Nejlepší na čisté zdroje z Blu-ray.",
            "animejanaiV3-HD-L3.onnx" => "Anime z 1080p do 4K. Nejsilnější čištění, pro zašuměné nebo hodně komprimované zdroje.",
            "pro-conservative-up2x.onnx" => "Anime 2×, velmi věrné linky, šetrný k detailům. Dobrý na starší anime. (Součást velkého balíku 850 MB.)",
            "animejanaiV3-HD-L1.onnx" => "Anime z 1080p do 4K. Nejjemnější čištění a nejrychlejší, nechá nejvíc původních detailů.",
            "up2x-latest-conservative.onnx" => "Anime 2×, opatrný. (Součást velkého balíku 850 MB.)",
            "Ani4Kv2-G6i2-UltraCompact.onnx" => "Anime 2×, rychlá verze Ani4K.",
            "up2x-latest-no-denoise.onnx" => "Anime 2× bez odšumění, pro velmi čisté zdroje. (Součást velkého balíku 850 MB.)",
            "up4x-latest-conservative.onnx" => "Anime 4× (480p a 720p do 4K). (Součást velkého balíku 850 MB.)",
            "up2x-latest-denoise3x.onnx" => "Anime 2× se silným odšuměním pro zašuměné zdroje. (Součást velkého balíku 850 MB.)",
            "realesr-animevideov3.onnx" => "Anime 4×, velmi rychlý, ale vyhlazuje textury. (Součást velkého balíku 850 MB.)",
            "2xPublic_realplksr_dysample_layernorm_real_fp32_op17.onnx" => "Reálné záběry 2×, nejnovější model tady (2025). Přirozený vzhled bez vymyšlených detailů. Na video velmi pomalý, na Windows ještě asi dvakrát pomalejší.",
            "4xNomos2_otf_esrgan_fp16_opset17.onnx" => "Reálné záběry 4×, odolný proti šumu, rozmazání a kompresi. Náročný.",
            "4xNomos2_hq_mosr_fp32.onnx" => "Reálné záběry 4× pro kvalitní zdroje. Na video náročný (asi 1 snímek za sekundu při 720p).",
            _ => self.desc,
        }
    }
}

pub fn entry(id: &str) -> Option<&'static Entry> {
    CATALOG.iter().find(|e| e.id == id)
}

/// A model available on disk (from the catalog or dropped in by the user).
#[derive(Clone, Debug)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub content: Content,
    pub desc: String,
    pub scale_hint: Option<u32>,
    pub path: PathBuf,
    pub size: u64,
    /// None for custom models (no curated score).
    pub quality: Option<f32>,
    pub speed: u8,
    pub mb_per_mp: f32,
    pub license: String,
}

/// Installed models, best quality first within each kind.
/// Where a model file really is: the models folder from the settings, else the default models folder,
/// else a file of the same name anywhere below either of them. The error names every place it looked.
pub fn resolve(models_dir: &Path, id: &str) -> Result<PathBuf> {
    let default = crate::settings::default_models_dir();
    let mut dirs = vec![models_dir.to_path_buf()];
    if default != models_dir {
        dirs.push(default);
    }
    for d in &dirs {
        let p = d.join(id);
        if p.is_file() {
            return Ok(p);
        }
    }
    let file = Path::new(id).file_name().map(|f| f.to_os_string());
    for d in &dirs {
        if let Some(m) = scan(d).into_iter().find(|m| m.path.file_name().map(|f| f.to_os_string()) == file) {
            return Ok(m.path);
        }
    }
    let name = entry(id).map(|e| e.name.to_string()).unwrap_or_else(|| id.to_string());
    let looked: Vec<String> = dirs.iter().map(|d| d.join(id).display().to_string()).collect();
    Err(anyhow!("{name} is not downloaded (looked for {}). Download it in Models.", looked.join(" and ")))
}

/// Models in the folder from the settings plus the default models folder (same places resolve() looks).
pub fn scan_all(models_dir: &Path) -> Vec<ModelInfo> {
    let mut out = scan(models_dir);
    let default = crate::settings::default_models_dir();
    if default != models_dir {
        for m in scan(&default) {
            if !out.iter().any(|o| o.id == m.id) {
                out.push(m);
            }
        }
        out.sort_by(|a, b| b.quality.unwrap_or(-1.0).total_cmp(&a.quality.unwrap_or(-1.0)).then(a.name.cmp(&b.name)));
    }
    out
}

pub fn scan(dir: &Path) -> Vec<ModelInfo> {
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort_by(|a, b| b.quality.unwrap_or(-1.0).total_cmp(&a.quality.unwrap_or(-1.0)).then(a.name.cmp(&b.name)));
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<ModelInfo>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(root, &p, out);
            continue;
        }
        if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("onnx")) {
            continue;
        }
        let id = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        let m = match entry(&id) {
            Some(c) => ModelInfo {
                id,
                name: c.name.into(),
                kind: c.kind,
                content: c.content,
                desc: c.desc.into(),
                scale_hint: c.scale,
                path: p,
                size,
                quality: Some(c.quality),
                speed: c.speed,
                mb_per_mp: c.mb_per_mp,
                license: c.license.into(),
            },
            None => {
                let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
                let interp = stem.to_ascii_lowercase().contains("rife");
                ModelInfo {
                    id,
                    name: stem.replace(['_', '-'], " "),
                    kind: if interp { Kind::Interpolate } else { Kind::Upscale },
                    content: Content::Any,
                    desc: "Custom model found in the models folder.".into(),
                    scale_hint: if interp { None } else { guess_scale(&stem) },
                    path: p,
                    size,
                    quality: None,
                    speed: 3,
                    mb_per_mp: 1500.0,
                    license: "unknown".into(),
                }
            }
        };
        out.push(m);
    }
}

fn guess_scale(name: &str) -> Option<u32> {
    let n = name.to_ascii_lowercase();
    [8u32, 4, 3, 2, 1].into_iter().find(|s| n.starts_with(&format!("{s}x")) || n.contains(&format!("x{s}")) || n.contains(&format!("_{s}x")) || n.contains(&format!("up{s}x")))
}


// ---------- downloading ----------

#[derive(Default)]
pub struct DownloadState {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub cancel: AtomicBool,
    pub current: std::sync::Mutex<String>,
}

pub fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().tls_config(tls).build().into()
}

pub fn sha256_file(p: &Path) -> Result<String> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Download `url` to `to`. Big files come in pieces over several connections at once: a single
/// connection to GitHub's file servers is sometimes throttled to ~1-2 MB/s, several are not.
pub fn fetch(url: &str, to: &Path, st: &DownloadState) -> Result<()> {
    fetch_with(url, to, st, 8)
}

const PIECE: u64 = 16 << 20;

pub fn fetch_with(url: &str, to: &Path, st: &DownloadState, connections: usize) -> Result<()> {
    let agent = agent();
    match remote_size(&agent, url) {
        Some(size) if connections > 1 && size > PIECE => fetch_parallel(&agent, url, to, st, size, connections),
        _ => fetch_single(&agent, url, to, st),
    }
}

/// Total size, if the server supports byte ranges (it answers a one-byte range with 206).
fn remote_size(agent: &ureq::Agent, url: &str) -> Option<u64> {
    let resp = agent.get(url).header("User-Agent", "TomasekLibreAIFrames").header("Range", "bytes=0-0").call().ok()?;
    if resp.status().as_u16() != 206 {
        return None;
    }
    let cr = resp.headers().get("content-range")?.to_str().ok()?;
    cr.rsplit('/').next()?.trim().parse().ok()
}

fn fetch_single(agent: &ureq::Agent, url: &str, to: &Path, st: &DownloadState) -> Result<()> {
    let mut resp = agent.get(url).header("User-Agent", "TomasekLibreAIFrames").call().with_context(|| format!("download failed: {url}"))?;
    let mut r = resp.body_mut().as_reader();
    let mut f = std::fs::File::create(to)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if st.cancel.load(Ordering::Relaxed) {
            return Err(anyhow!("cancelled"));
        }
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n])?;
        st.done.fetch_add(n as u64, Ordering::Relaxed);
    }
    Ok(())
}

/// Workers take 16 MB pieces from a shared counter, so a slow connection never holds up the end
/// for long. A failed piece is retried from where it stopped.
fn fetch_parallel(agent: &ureq::Agent, url: &str, to: &Path, st: &DownloadState, size: u64, connections: usize) -> Result<()> {
    use std::io::{Seek, SeekFrom};
    let f = std::fs::File::create(to)?;
    f.set_len(size)?;
    drop(f);
    let pieces = size.div_ceil(PIECE);
    let next = AtomicU64::new(0);
    let failed: std::sync::Mutex<Option<anyhow::Error>> = std::sync::Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..connections.min(pieces as usize) {
            scope.spawn(|| {
                let run = || -> Result<()> {
                    let mut f = std::fs::OpenOptions::new().write(true).open(to)?;
                    let mut buf = vec![0u8; 1 << 20];
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= pieces || failed.lock().unwrap().is_some() {
                            return Ok(());
                        }
                        let end = ((i + 1) * PIECE).min(size); // exclusive
                        let mut pos = i * PIECE;
                        let mut tries = 0;
                        while pos < end {
                            if st.cancel.load(Ordering::Relaxed) {
                                return Err(anyhow!("cancelled"));
                            }
                            let got = (|| -> Result<()> {
                                let mut resp = agent
                                    .get(url)
                                    .header("User-Agent", "TomasekLibreAIFrames")
                                    .header("Range", &format!("bytes={pos}-{}", end - 1))
                                    .call()?;
                                if resp.status().as_u16() != 206 {
                                    return Err(anyhow!("server ignored the byte range"));
                                }
                                let mut r = resp.body_mut().as_reader();
                                f.seek(SeekFrom::Start(pos))?;
                                while pos < end {
                                    if st.cancel.load(Ordering::Relaxed) {
                                        return Err(anyhow!("cancelled"));
                                    }
                                    let n = r.read(&mut buf[..((end - pos) as usize).min(1 << 20)])?;
                                    if n == 0 {
                                        return Err(anyhow!("connection closed early"));
                                    }
                                    f.write_all(&buf[..n])?;
                                    pos += n as u64;
                                    st.done.fetch_add(n as u64, Ordering::Relaxed);
                                }
                                Ok(())
                            })();
                            if let Err(e) = got {
                                tries += 1;
                                if tries > 5 || st.cancel.load(Ordering::Relaxed) {
                                    return Err(e.context(format!("download failed: {url}")));
                                }
                                std::thread::sleep(std::time::Duration::from_secs(tries));
                            }
                        }
                    }
                };
                if let Err(e) = run() {
                    failed.lock().unwrap().get_or_insert(e);
                }
            });
        }
    });
    match failed.into_inner().unwrap() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Download the given catalog entries into `dir`. Entries sharing one archive are fetched once.
pub fn download(ids: &[&str], dir: &Path, st: Arc<DownloadState>) -> Result<Vec<String>> {
    let entries: Vec<&Entry> = ids.iter().filter_map(|id| entry(id)).collect();
    let mut urls: Vec<&str> = entries.iter().map(|e| e.url).collect();
    urls.dedup();
    urls.sort();
    urls.dedup();
    let total: u64 = urls.iter().map(|u| entries.iter().find(|e| e.url == *u).map(|e| e.download_size).unwrap_or(0)).sum();
    st.total.store(total, Ordering::Relaxed);
    let tmp = dir.join(".download");
    std::fs::create_dir_all(&tmp)?;
    let mut installed = Vec::new();
    for url in urls {
        let group: Vec<&Entry> = entries.iter().copied().filter(|e| e.url == url).collect();
        *st.current.lock().unwrap() = group.iter().map(|e| e.name).collect::<Vec<_>>().join(", ");
        let file = tmp.join(url.rsplit('/').next().unwrap_or("download"));
        fetch(url, &file, &st)?;
        for e in &group {
            let dest = dir.join(e.id);
            std::fs::create_dir_all(dest.parent().unwrap())?;
            let part = dest.with_extension("onnx.part");
            match e.inner {
                None => {
                    std::fs::copy(&file, &part)?;
                }
                Some(inner) => extract_one(&file, inner, &part)?,
            }
            let got = sha256_file(&part)?;
            if got != e.sha256 {
                let _ = std::fs::remove_file(&part);
                return Err(anyhow!("{}: checksum mismatch - the download is damaged or the source changed", e.name));
            }
            std::fs::rename(&part, &dest)?;
            installed.push(e.id.to_string());
        }
        let _ = std::fs::remove_file(&file);
    }
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(installed)
}

fn extract_one(archive: &Path, inner: &str, to: &Path) -> Result<()> {
    let mut r = sevenz_rust2::ArchiveReader::open(archive, sevenz_rust2::Password::empty()).map_err(|e| anyhow!("cannot open archive: {e}"))?;
    let want = inner.replace('/', "\\");
    let mut found = false;
    r.for_each_entries(|entry, reader| {
        let name = entry.name().replace('/', "\\");
        if !found && name == want {
            let mut f = std::fs::File::create(to)?;
            std::io::copy(reader, &mut f)?;
            found = true;
            return Ok(false);
        }
        // Solid archives must be read through to reach later entries.
        std::io::copy(reader, &mut std::io::sink())?;
        Ok(true)
    })
    .map_err(|e| anyhow!("cannot extract {inner}: {e}"))?;
    if !found {
        return Err(anyhow!("{inner} is missing in the archive"));
    }
    Ok(())
}

pub fn delete(dir: &Path, id: &str) -> Result<()> {
    let p = dir.join(id);
    std::fs::remove_file(&p).with_context(|| format!("cannot delete {}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_has_a_licence_and_a_czech_text() {
        for e in CATALOG {
            assert_ne!(e.czech(), e.desc, "{} has no Czech description", e.id);
            assert!(!e.license.contains("see"), "{} has no licence", e.id);
        }
        assert!(non_commercial("CC BY-NC-SA 4.0") && !non_commercial("CC BY 4.0") && !non_commercial("MIT"));
    }
}
