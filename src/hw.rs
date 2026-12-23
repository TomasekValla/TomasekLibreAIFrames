// System detection (GPUs, CPU features, memory) and live memory usage, on Windows, Linux and macOS.
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Gpu {
    /// Device index as the AI backends count them (DXGI order on Windows).
    pub index: i32,
    pub name: String,
    /// Dedicated VRAM in bytes (0 = unknown; on Apple Silicon it is shared with RAM).
    pub vram: u64,
    /// Graphics inside the processor; `vram` then includes the RAM it may borrow. Known on Linux with AMD only.
    pub integrated: bool,
}

#[derive(Clone, Debug, Default)]
pub struct System {
    pub gpus: Vec<Gpu>,
    pub avx512: bool,
    pub avx2: bool,
    pub threads: usize,
    pub ram: u64,
    pub cpu_name: String,
    /// "Windows 11 Pro", "macOS 15.1 Sequoia", ...
    pub os: String,
    /// Apple Silicon: GPU and CPU share one memory pool.
    pub unified_memory: bool,
}

pub fn detect() -> System {
    let mut s = sysinfo::System::new();
    s.refresh_memory();
    s.refresh_cpu_all();
    let cpu_name = s.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default();
    let ram = s.total_memory();
    let unified = cfg!(all(target_os = "macos", target_arch = "aarch64"));
    let mut gpus = gpus();
    if unified && gpus.is_empty() {
        gpus.push(Gpu { index: 0, name: "Apple GPU".into(), vram: ram, integrated: false });
    }
    System {
        gpus,
        avx512: cpu_has("avx512f"),
        avx2: cpu_has("avx2"),
        threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4),
        ram,
        cpu_name,
        os: {
            // Linux reports "Linux (Name version)"
            let os = sysinfo::System::long_os_version().unwrap_or_default();
            os.strip_prefix("Linux (").and_then(|o| o.strip_suffix(')')).unwrap_or(os.trim_start_matches("Linux ")).to_string()
        },
        unified_memory: unified,
    }
}

fn cpu_has(feature: &str) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        match feature {
            "avx512f" => std::arch::is_x86_feature_detected!("avx512f"),
            "avx2" => std::arch::is_x86_feature_detected!("avx2"),
            _ => false,
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = feature;
        false
    }
}

impl System {
    /// The GPU index to use for a settings value (-1 = the one with the most VRAM).
    pub fn resolve_device(&self, wanted: i32) -> i32 {
        if wanted >= 0 {
            return wanted;
        }
        self.gpus.iter().max_by_key(|g| (!g.integrated, g.vram)).map(|g| g.index).unwrap_or(0)
    }

    pub fn gpu(&self, index: i32) -> Option<&Gpu> {
        self.gpus.iter().find(|g| g.index == index)
    }

    /// Graphics and processor in as few letters as possible, for the top bar.
    pub fn short_names(&self, device: i32) -> (String, String) {
        let cpu = short_name(&self.cpu_name);
        let gpu = match self.gpu(device) {
            Some(_) if self.unified_memory => format!("{cpu} GPU"),
            Some(g) => short_name(&g.name),
            None => crate::tr!("žádná grafika", "no GPU").into(),
        };
        (gpu, cpu)
    }

    pub fn gpu_name(&self, index: i32) -> String {
        self.gpu(index).map(|g| g.name.clone()).unwrap_or_else(|| format!("GPU {index}"))
    }
}

/// "AMD Ryzen 7 5800X 8-Core Processor" -> "Ryzen 7 5800X".
fn short_name(n: &str) -> String {
    let n = n.replace("(R)", "").replace("(TM)", "").replace("(tm)", "");
    let n = n.split(" @ ").next().unwrap_or("").split(" with ").next().unwrap_or("");
    let drop = |w: &&str| !matches!(*w, "AMD" | "NVIDIA" | "GeForce" | "Processor" | "CPU" | "Graphics") && !w.ends_with("-Core");
    let short = n.split_whitespace().filter(drop).collect::<Vec<_>>().join(" ");
    // "AMD Radeon Graphics" and the like would lose too much.
    if short.split(' ').count() < 2 { n.split_whitespace().collect::<Vec<_>>().join(" ") } else { short }
}

#[cfg(windows)]
fn gpus() -> Vec<Gpu> {
    use windows::Win32::Graphics::Dxgi::*;
    let mut out = Vec::new();
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return out };
        let mut i = 0u32;
        while let Ok(a) = factory.EnumAdapters1(i) {
            if let Ok(d) = a.GetDesc1() {
                let software = d.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0;
                let len = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
                let name = String::from_utf16_lossy(&d.Description[..len]);
                if !software && d.DedicatedVideoMemory > 0 {
                    out.push(Gpu { index: i as i32, name, vram: d.DedicatedVideoMemory as u64, integrated: false });
                }
            }
            i += 1;
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn gpus() -> Vec<Gpu> {
    let mut out = Vec::new();
    // NVIDIA: nvidia-smi knows names and memory.
    if let Ok(o) = std::process::Command::new("nvidia-smi").args(["--query-gpu=index,name,memory.total", "--format=csv,noheader,nounits"]).output() {
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            let f: Vec<&str> = line.split(',').map(str::trim).collect();
            if f.len() == 3 {
                out.push(Gpu { index: f[0].parse().unwrap_or(0), name: f[1].into(), vram: f[2].parse::<u64>().unwrap_or(0) << 20, integrated: false });
            }
        }
    }
    // AMD / Intel through sysfs.
    let mut idx = out.len() as i32;
    let mut cards: Vec<_> = std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten().map(|e| e.path()).collect();
    cards.sort();
    for c in cards {
        let name = c.file_name().unwrap_or_default().to_string_lossy().to_string();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let dev = c.join("device");
        let vendor_id = std::fs::read_to_string(dev.join("vendor")).unwrap_or_default();
        let vendor = match vendor_id.trim() {
            "0x1002" => "AMD",
            "0x8086" => "Intel",
            _ => continue,
        };
        let (vram, integrated) = amd_memory(&dev, "total").unwrap_or((0, false));
        let device = std::fs::read_to_string(dev.join("device")).unwrap_or_default();
        let known = || ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"].iter().find_map(|p| pci_name(&String::from_utf8_lossy(&std::fs::read(p).ok()?), vendor_id.trim(), device.trim()));
        let product = std::fs::read_to_string(dev.join("product_name")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        out.push(Gpu { index: idx, name: product.or_else(|| known().map(|n| format!("{vendor} {n}"))).unwrap_or_else(|| format!("{vendor} GPU ({name})")), vram, integrated });
        idx += 1;
    }
    out
}

#[cfg(target_os = "macos")]
fn gpus() -> Vec<Gpu> {
    Vec::new()
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn gpus() -> Vec<Gpu> {
    Vec::new()
}

/// Memory of an AMD card in sysfs (`what`: "total" or "used"), and whether it is graphics inside the processor.
/// Those own only a small piece (up to 2 GB) and take the rest from RAM, so both parts count.
#[cfg(target_os = "linux")]
fn amd_memory(dev: &std::path::Path, what: &str) -> Option<(u64, bool)> {
    let read = |f: String| std::fs::read_to_string(dev.join(f)).ok().and_then(|s| s.trim().parse::<u64>().ok());
    let own = read(format!("mem_info_vram_{what}"))?;
    let small = read("mem_info_vram_total".into())? <= 2 << 30;
    match read(format!("mem_info_gtt_{what}")) {
        Some(shared) if small => Some((own + shared, true)),
        _ => Some((own, false)),
    }
}

/// Name of a PCI device ("0x1002", "0x73bf") from the system's pci.ids list, the marketing name when it has one.
#[cfg(any(target_os = "linux", test))]
fn pci_name(ids: &str, vendor: &str, device: &str) -> Option<String> {
    let (vendor, device) = (vendor.trim_start_matches("0x"), device.trim_start_matches("0x"));
    if vendor.len() != 4 || device.len() != 4 {
        return None;
    }
    let mut lines = ids.lines().skip_while(|l| !l.starts_with(vendor));
    lines.next()?;
    let line = lines.take_while(|l| l.starts_with('\t') || l.starts_with('#') || l.is_empty()).find_map(|l| l.strip_prefix('\t')?.strip_prefix(device))?;
    let name = line.trim();
    Some(name.split_once('[').and_then(|(_, r)| r.rsplit_once(']')).map_or(name, |(n, _)| n).to_string())
}

/// Live memory numbers for the status bar.
#[derive(Clone, Copy, Debug, Default)]
pub struct MemUse {
    /// RAM used by this process.
    pub ram_app: u64,
    pub ram_total: u64,
    pub ram_free: u64,
    /// VRAM in use; `vram_is_process` says whether it is this app only or the whole GPU.
    pub vram: Option<u64>,
    pub vram_is_process: bool,
    /// CPU used by this process, percent of the whole CPU (all cores).
    pub cpu_app: f32,
    /// GPU busy percent; `gpu_is_process` says whether it is this app only or the whole GPU.
    pub gpu: Option<f32>,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub gpu_is_process: bool,
}

/// GPU load and memory out of the "PerformanceStatistics" that `ioreg` prints on a Mac.
#[cfg(any(target_os = "macos", test))]
fn apple_gpu(ioreg: &str) -> (Option<f32>, Option<u64>) {
    let num = |key: &str| {
        let rest = &ioreg[ioreg.find(&format!("\"{key}\"="))? + key.len() + 3..];
        rest.split(|c: char| !c.is_ascii_digit()).next()?.parse::<u64>().ok()
    };
    (num("Device Utilization %").map(|v| v as f32), num("In use system memory"))
}

/// Measures in the background, so a slow counter never makes the window stutter.
pub struct Live {
    now: Arc<Mutex<MemUse>>,
    pub device: Arc<AtomicI32>,
    pub busy: Arc<AtomicBool>,
}

impl Live {
    pub fn start(ctx: egui::Context) -> Self {
        let l = Self { now: Default::default(), device: Default::default(), busy: Default::default() };
        let (now, device, busy) = (l.now.clone(), l.device.clone(), l.busy.clone());
        std::thread::spawn(move || {
            let mut probe = MemProbe::new();
            loop {
                *now.lock().unwrap() = probe.sample(device.load(Ordering::Relaxed));
                ctx.request_repaint();
                // Every second while working, every 3 seconds otherwise.
                for i in 0..12 {
                    if i >= 4 && busy.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
        });
        l
    }

    pub fn now(&self) -> MemUse {
        *self.now.lock().unwrap()
    }
}

pub struct MemProbe {
    sys: sysinfo::System,
    pid: Option<sysinfo::Pid>,
    #[cfg(windows)]
    gpu: Option<GpuCounter>,
}

impl MemProbe {
    pub fn new() -> Self {
        let pid = sysinfo::get_current_pid().ok();
        Self {
            sys: sysinfo::System::new(),
            pid,
            #[cfg(windows)]
            gpu: pid.and_then(|p| GpuCounter::new(p.as_u32())),
        }
    }

    pub fn sample(&mut self, device: i32) -> MemUse {
        self.sys.refresh_memory();
        let mut m = MemUse { ram_total: self.sys.total_memory(), ram_free: self.sys.available_memory(), ..Default::default() };
        if let Some(pid) = self.pid {
            self.sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
            if let Some(p) = self.sys.process(pid) {
                m.ram_app = p.memory();
                let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f32;
                m.cpu_app = (p.cpu_usage() / cores).clamp(0.0, 100.0);
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            (m.vram, m.vram_is_process) = vram_used(device);
        }
        #[cfg(windows)]
        {
            m.gpu = self.gpu.as_mut().and_then(|g| g.sample());
            m.gpu_is_process = true;
        }
        #[cfg(target_os = "macos")]
        {
            let _ = device;
            if let Ok(o) = std::process::Command::new("/usr/sbin/ioreg").args(["-r", "-d", "1", "-w", "0", "-c", "IOAccelerator"]).output() {
                (m.gpu, m.vram) = apple_gpu(&String::from_utf8_lossy(&o.stdout));
            }
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            m.gpu = gpu_busy(device);
        }
        m
    }
}

/// "GPU Engine" performance counters for this process - the numbers Task Manager shows.
#[cfg(windows)]
struct GpuCounter {
    query: windows::Win32::System::Performance::PDH_HQUERY,
    counter: windows::Win32::System::Performance::PDH_HCOUNTER,
}

#[cfg(windows)]
impl GpuCounter {
    fn new(pid: u32) -> Option<Self> {
        use windows::core::PCWSTR;
        use windows::Win32::System::Performance::*;
        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            let path: Vec<u16> = format!("\\GPU Engine(pid_{pid}_*)\\Utilization Percentage\0").encode_utf16().collect();
            let mut counter = PDH_HCOUNTER::default();
            if PdhAddEnglishCounterW(query, PCWSTR(path.as_ptr()), 0, &mut counter) != 0 {
                let _ = PdhCloseQuery(query);
                return None;
            }
            let _ = PdhCollectQueryData(query);
            Some(Self { query, counter })
        }
    }

    /// Busiest engine type (3D, Compute, ...) in percent since the last call.
    fn sample(&mut self) -> Option<f32> {
        use windows::Win32::System::Performance::*;
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let (mut size, mut count) = (0u32, 0u32);
            let _ = PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            if size == 0 {
                return Some(0.0);
            }
            let mut buf = vec![0u64; (size as usize).div_ceil(8) + 1];
            let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) != 0 {
                return None;
            }
            let mut per_type: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
            for it in std::slice::from_raw_parts(items, count as usize) {
                let name = it.szName.to_string().unwrap_or_default();
                let ty = name.rsplit("engtype_").next().unwrap_or("").to_string();
                *per_type.entry(ty).or_default() += it.FmtValue.Anonymous.doubleValue;
            }
            Some(per_type.values().copied().fold(0.0, f64::max).min(100.0) as f32)
        }
    }
}

#[cfg(windows)]
impl Drop for GpuCounter {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::System::Performance::PdhCloseQuery(self.query);
        }
    }
}

/// Whole-GPU busy percent on Linux (AMD sysfs or nvidia-smi); not available on macOS.
#[cfg(not(windows))]
#[cfg(not(target_os = "macos"))]
fn gpu_busy(device: i32) -> Option<f32> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(o) = std::process::Command::new("nvidia-smi").args(["--query-gpu=utilization.gpu", "--format=csv,noheader,nounits", &format!("--id={}", device.max(0))]).output() {
            if let Ok(v) = String::from_utf8_lossy(&o.stdout).trim().parse::<f32>() {
                return Some(v);
            }
        }
        let mut cards: Vec<_> = std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten().map(|e| e.path().join("device/gpu_busy_percent")).filter(|p| p.exists()).collect();
        cards.sort();
        cards.first().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| s.trim().parse().ok())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = device;
        None // Windows counts per process, macOS reads load and memory together
    }
}

/// VRAM this process may still use right now: the OS budget (which shrinks when other programs
/// use the GPU) minus what this process already holds. Windows only; None elsewhere.
pub fn vram_free_for_app(device: i32) -> Option<u64> {
    #[cfg(windows)]
    {
        use windows::core::Interface;
        use windows::Win32::Graphics::Dxgi::*;
        unsafe {
            (|| {
                let factory = CreateDXGIFactory1::<IDXGIFactory1>().ok()?;
                let a = factory.EnumAdapters1(device.max(0) as u32).ok()?;
                let a3: IDXGIAdapter3 = a.cast().ok()?;
                let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                a3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info).ok()?;
                Some(info.Budget.saturating_sub(info.CurrentUsage))
            })()
        }
    }
    #[cfg(not(windows))]
    {
        let _ = device;
        None
    }
}

/// VRAM in use: per process where the OS tells us (Windows), else the whole GPU.
#[cfg(not(target_os = "macos"))]
fn vram_used(device: i32) -> (Option<u64>, bool) {
    #[cfg(windows)]
    {
        use windows::core::Interface;
        use windows::Win32::Graphics::Dxgi::*;
        let v = unsafe {
            (|| {
                let factory = CreateDXGIFactory1::<IDXGIFactory1>().ok()?;
                let a = factory.EnumAdapters1(device.max(0) as u32).ok()?;
                let a3: IDXGIAdapter3 = a.cast().ok()?;
                let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                a3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info).ok()?;
                Some(info.CurrentUsage)
            })()
        };
        (v, true)
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(o) = std::process::Command::new("nvidia-smi").args(["--query-gpu=memory.used", "--format=csv,noheader,nounits", &format!("--id={}", device.max(0))]).output() {
            if let Ok(mb) = String::from_utf8_lossy(&o.stdout).trim().parse::<u64>() {
                return (Some(mb << 20), false);
            }
        }
        let mut cards: Vec<_> = std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten().map(|e| e.path().join("device")).filter(|p| p.join("mem_info_vram_used").exists()).collect();
        cards.sort();
        let v = cards.first().and_then(|p| amd_memory(p, "used")).map(|m| m.0);
        (v, false)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = device;
        (None, false) // macOS: apple_gpu
    }
}

pub fn fmt_bytes(b: u64) -> String {
    let gb = b as f64 / (1u64 << 30) as f64;
    if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{:.0} MB", b as f64 / (1u64 << 20) as f64)
    }
}

/// The user's Downloads folder, also when it was moved to another drive or has a translated name.
pub fn downloads_dir() -> std::path::PathBuf {
    #[cfg(windows)]
    let found = {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
        unsafe {
            SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok().and_then(|p| {
                let s = p.to_string().ok();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            })
        }
    };
    #[cfg(target_os = "linux")]
    let found = {
        let home = std::env::var("HOME").unwrap_or_default();
        let conf = std::env::var("XDG_CONFIG_HOME").unwrap_or(format!("{home}/.config"));
        std::fs::read_to_string(format!("{conf}/user-dirs.dirs")).ok().and_then(|t| xdg_download(&t, &home))
    };
    #[cfg(not(any(windows, target_os = "linux")))]
    let found: Option<String> = None;
    found.map(std::path::PathBuf::from).unwrap_or_else(|| {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
        std::path::Path::new(&home).join("Downloads")
    })
}

/// XDG_DOWNLOAD_DIR="$HOME/Stažené" from the desktop's user-dirs.dirs.
#[cfg(any(target_os = "linux", test))]
fn xdg_download(conf: &str, home: &str) -> Option<String> {
    let v = conf.lines().find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR="))?.trim_matches('"').replace("$HOME", home);
    // Pointing at the home folder itself means "not set".
    (!v.is_empty() && v.trim_end_matches('/') != home).then_some(v)
}

/// Open a file manager at a file (selected) or folder.
pub fn reveal(path: &std::path::Path) {
    // Explorer wants the path in quotes right after "/select," (/select,"C:/dir with spaces/file");
    // the normal argument quoting ("/select,C:/...") makes it open the Documents folder instead.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let arg = if path.is_file() { format!("/select,\"{}\"", path.display()) } else { format!("\"{}\"", path.display()) };
        let _ = std::process::Command::new("explorer").raw_arg(arg).spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").args(if path.is_file() { vec!["-R"] } else { vec![] }).arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(if path.is_file() { path.parent().unwrap_or(path) } else { path }).spawn();
}

/// Open a web page in the default browser.
pub fn open_url(url: &str) {
    #[cfg(windows)]
    let _ = crate::ffmpeg::command("explorer").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pci_names() {
        let ids = "# list\n1001  Other\n\t164c  Wrong\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t164c  Lucienne\n\t\t1043 73bf  Board\n\t73bf  Navi 21 [Radeon RX 6800/6800 XT]\n10de  NVIDIA\n\t9999  Card\n";
        assert_eq!(pci_name(ids, "0x1002", "0x164c").as_deref(), Some("Lucienne"));
        assert_eq!(pci_name(ids, "0x1002", "0x73bf").as_deref(), Some("Radeon RX 6800/6800 XT"));
        assert_eq!(pci_name(ids, "0x1002", "0x9999"), None);
        assert_eq!(pci_name(ids, "0x1002", ""), None);
    }

    #[test]
    fn names_get_short() {
        assert_eq!(short_name("AMD Ryzen 7 5800X 8-Core Processor"), "Ryzen 7 5800X");
        assert_eq!(short_name("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"), "Intel Core i7-9700K");
        assert_eq!(short_name("NVIDIA GeForce RTX 3060"), "RTX 3060");
        assert_eq!(short_name("AMD Radeon(TM) Graphics"), "AMD Radeon Graphics");
        assert_eq!(short_name("Apple M4"), "Apple M4");
    }

    #[test]
    fn linux_downloads_folder() {
        let t = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Plocha\"\nXDG_DOWNLOAD_DIR=\"$HOME/Stažené\"\n";
        assert_eq!(xdg_download(t, "/home/me").as_deref(), Some("/home/me/Stažené"));
        assert_eq!(xdg_download("XDG_DOWNLOAD_DIR=\"$HOME/\"", "/home/me"), None);
    }

    #[test]
    fn mac_gpu_statistics() {
        let t = r#"  "PerformanceStatistics" = {"In use system memory (driver)"=0,"Device Utilization %"=37,"In use system memory"=812351488,"Renderer Utilization %"=36}"#;
        assert_eq!(apple_gpu(t), (Some(37.0), Some(812351488)));
        assert_eq!(apple_gpu("nothing"), (None, None));
    }
}
