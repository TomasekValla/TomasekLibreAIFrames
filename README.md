<img src="assets/icon.png" width="96" alt="TomasekLibreAIFrames logo">

# TomasekLibreAIFrames

[![Vibecoded with Claude](https://img.shields.io/badge/vibecoded%20with-Claude-D97757?style=flat-square)](https://claude.ai)

AI video **frame interpolation** (RIFE 4.x) and **upscaling** (AnimeJaNai, Ani4K, Real-CUGAN, RealPLKSR, Nomos2, ...) for **Windows, Linux and macOS**, with a simple desktop UI.

![Main window](docs/screenshot.jpg)

*Video in the picture: Sintel, (c) Blender Foundation, [durian.blender.org](https://durian.blender.org), CC BY 3.0.*

Drop videos in, pick how smooth and how sharp they should be, press Start.

- **See it before you wait**: play 2 seconds before and after, or compare a single frame (split, side by side, flip, zoom).
- **Only the part you need**: drag the two amber edges of the timeline and just that part is processed, with its sound.
- Three one-click presets (anime, real life, fast); every detailed option is one click deeper.

- Any frame rate (x2, x3 ... or a target like 60 / 120 / 240 fps, no upper limit) and any output size - large frames are processed in tiles.
- Scene cuts are detected, so no smeared frames between two shots.
- Runs on the GPU through ONNX Runtime: **DirectML** (Windows, any GPU), **WebGPU / CoreML** (Apple Silicon, with an experimental Neural Engine mode), **WebGPU / CUDA / ROCm** (Linux). Falls back to the CPU if the GPU fails.
- Encodes with the GPU (NVENC, AMF, Quick Sync, VA-API, VideoToolbox) or the CPU (x264, x265, SVT-AV1 - AVX-512 aware), plus lossless FFV1 and ProRes. If an encoder cannot handle a video, the next one is used automatically.
- Model ranking by quality, measured speed and memory on your machine (speed test), memory estimate before each job.
- Live GPU, VRAM, CPU and RAM use in the top bar, next to the hardware and the AI backend really in use - one screenshot is enough to see what is going on.
- **One-click setup**: downloads FFmpeg (if missing) and the recommended models from their original authors, checked by SHA-256.
- Duplicate (held) anime frames are skipped so motion stays even; scene cuts never get blended.
- English and Czech UI, light and dark theme, automatic updates from GitHub Releases (checksum-verified),
  Start menu / right-click "Process with" entries, single window (new files go to the open window), tray while processing.

How it works and why it is built this way: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## System requirements

<table>
<tr><th width="50%" align="left">MINIMUM</th><th width="50%" align="left">RECOMMENDED</th></tr>
<tr valign="top"><td>

**OS:** Windows 10 (1903) 64-bit, macOS 13.4, or Linux with glibc 2.38 (Ubuntu 24.04, Fedora 39, Debian 13)<br>
**Processor:** 64-bit, 4 cores; on a Mac Apple M1<br>
**Memory:** 8 GB RAM<br>
**Graphics:** any with DirectX 12 (Windows) or Vulkan (Linux), also the one built into the processor<br>
**Storage:** 1 GB, plus room for your videos<br>
**Network:** once, to download the AI models

*Good for: short clips up to 1080p, with patience*

</td><td>

**OS:** Windows 11, macOS 15, or a current Linux with up-to-date graphics drivers<br>
**Processor:** 8 cores; on a Mac Apple M2 Pro or better<br>
**Memory:** 16 GB RAM, 32 GB for 4K<br>
**Graphics:** 8 GB of VRAM, such as GeForce RTX 3060 Ti, Radeon RX 6700 XT or Arc A750; 12 GB or more for 4K<br>
**Storage:** SSD, 2 GB, plus room for your videos<br>
**Network:** once, to download the AI models

*Good for: whole episodes in 1080p, shorter videos in 4K*

</td></tr>
</table>

These are estimates based on measured memory use; the named cards are examples and have not been tested one by one. What the speed test showed for making new 1080p frames:

| Computer | AI model | New frames per second |
|---|---|---|
| Fast desktop graphics card, 16 GB | RIFE 4.26 | 16 |
| Fast desktop graphics card, 16 GB | RIFE 4.26 Heavy | 13 |
| Apple M4, 16 GB | RIFE 4.26 Heavy | 1.4 |
| Laptop graphics built into the processor | RIFE 4.26 | 0.7 |

Without a usable graphics card everything still runs on the processor, but many times slower. **Test speed** in the app measures your own computer.

## Install

One command per system. It downloads the newest release, checks its SHA-256 and installs it for your user, no administrator rights needed. Run it again to update; the app also updates itself.

**Windows** (PowerShell):

```powershell
irm https://raw.githubusercontent.com/TomasekValla/TomasekLibreAIFrames/main/install/windows.ps1 | iex
```

**macOS** (Apple Silicon, 13.4 or newer):

```bash
curl -fsSL https://raw.githubusercontent.com/TomasekValla/TomasekLibreAIFrames/main/install/macos.sh | sh
```

**Linux** (x64, any graphics card through Vulkan):

```bash
curl -fsSL https://raw.githubusercontent.com/TomasekValla/TomasekLibreAIFrames/main/install/linux.sh | sh
```

Then press **Get everything ready** in the window: it downloads the AI models (and FFmpeg if it is missing). That's it.

<details>
<summary>Other builds, pre-releases, notes</summary>

Linux with NVIDIA CUDA (needs CUDA 13 and cuDNN), AMD ROCm, or on the processor only:

```bash
curl -fsSL https://raw.githubusercontent.com/TomasekValla/TomasekLibreAIFrames/main/install/linux.sh | sh -s -- --cuda
curl -fsSL https://raw.githubusercontent.com/TomasekValla/TomasekLibreAIFrames/main/install/linux.sh | sh -s -- --rocm
curl -fsSL https://raw.githubusercontent.com/TomasekValla/TomasekLibreAIFrames/main/install/linux.sh | sh -s -- --cpu
```

The newest pre-release instead of the newest stable release:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/TomasekValla/TomasekLibreAIFrames/main/install/windows.ps1))) -Pre
```

```bash
curl -fsSL https://raw.githubusercontent.com/TomasekValla/TomasekLibreAIFrames/main/install/macos.sh | sh -s -- --pre
curl -fsSL https://raw.githubusercontent.com/TomasekValla/TomasekLibreAIFrames/main/install/linux.sh | sh -s -- --pre
```

- Linux builds need glibc 2.38 or newer (Ubuntu 24.04, Fedora 39, Debian 13 or newer).
- macOS: the app is not signed with a paid Apple certificate. With the command above (or the in-app update) nothing extra is needed. A zip downloaded in a browser gets a quarantine flag; if macOS refuses to open the app, allow it in System Settings → Privacy & Security → Open Anyway, or run `xattr -dr com.apple.quarantine TomasekLibreAIFrames.app`.

</details>

Or download a build from [Releases](../../releases):

| System | File |
|---|---|
| Windows 10/11 x64 | `windows-x64.zip` |
| macOS 13.4+ on Apple Silicon (M1 or newer) | `macos-apple-silicon.zip` |
| Linux x64, any GPU (Vulkan) | `linux-x64-webgpu.tar.gz` |
| Linux x64, NVIDIA (needs CUDA 13 + cuDNN) | `linux-x64-cuda.tar.gz` |
| Linux x64, AMD (needs ROCm) | `linux-x64-rocm.tar.gz` |
| Linux x64, CPU only | `linux-x64-cpu.tar.gz` |

## Command line

The same program works without a window, for scripts:

```
TomasekLibreAIFrames --process video.mp4                    # with the settings saved in the app
TomasekLibreAIFrames --process video.mp4 --part 75-90       # only from 1:15 to 1:30
```

## Build from source

```
cargo build --release                      # Windows (DirectML) / macOS (CoreML + WebGPU)
cargo build --release --features webgpu    # Linux, any GPU
cargo build --release --features cuda      # Linux, NVIDIA
cargo build --release --features migraphx  # Linux, AMD ROCm
```

The ONNX Runtime library for the chosen backend is downloaded and linked at build time.

## Models and licenses

Models are **not** part of this repository or the app. The app downloads them from their authors' releases on request, and shows each model's license and source. AnimeJaNai and Ani4K are licensed for **non-commercial use only** (CC BY-NC-SA 4.0 and CC BY-NC 4.0); the app marks them. For commercial work pick a model under MIT, BSD, Apache or CC BY.

## License

GPL-3.0-or-later. Third-party components: see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
