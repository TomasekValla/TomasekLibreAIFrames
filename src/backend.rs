// AI compute backends (ONNX Runtime execution providers) and which ones this build contains.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Ai {
    DirectMl,
    CoreMl,
    /// Apple Neural Engine for the models that fit it; everything else on the GPU.
    AppleNpu,
    WebGpu,
    TensorRt,
    Cuda,
    MiGraphX,
    Cpu,
}

impl Ai {
    pub fn label(self) -> &'static str {
        match self {
            Ai::DirectMl => "DirectML (GPU)",
            Ai::CoreMl => "CoreML (Apple GPU)",
            Ai::AppleNpu => crate::tr!("Neural Engine (NPU) + grafika", "Neural Engine (NPU) + GPU"),
            Ai::WebGpu => "WebGPU (GPU via Vulkan / Metal)",
            Ai::TensorRt => "TensorRT (NVIDIA)",
            Ai::Cuda => "CUDA (NVIDIA)",
            Ai::MiGraphX => "MIGraphX (AMD ROCm)",
            Ai::Cpu => "CPU",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Ai::DirectMl => "DirectML",
            Ai::CoreMl => "CoreML",
            Ai::AppleNpu => "Apple NPU",
            Ai::WebGpu => "WebGPU",
            Ai::TensorRt => "TensorRT",
            Ai::Cuda => "CUDA",
            Ai::MiGraphX => "MIGraphX",
            Ai::Cpu => "CPU",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Ai::DirectMl => crate::tr!("Jakákoli DirectX 12 grafika na Windows (AMD, NVIDIA, Intel).", "Any DirectX 12 GPU on Windows (AMD, NVIDIA, Intel)."),
            Ai::CoreMl => crate::tr!("Grafika v Apple Silicon.", "The GPU in Apple Silicon."),
            Ai::AppleNpu => crate::tr!(
                "Zkušební. AnimeJaNai, Ani4K a Real-ESRGAN AnimeVideo běží na NPU, ostatní modely (i RIFE) na grafice. První spuštění modelu může trvat déle.",
                "Experimental. AnimeJaNai, Ani4K and Real-ESRGAN AnimeVideo run on the NPU, other models (RIFE too) on the GPU. The first start of a model can take longer."
            ),
            Ai::WebGpu => crate::tr!("Jakákoli moderní grafika. Novější backend; když model selže, appka přepne na CPU.", "Any modern GPU. Newer backend; if a model fails, the app falls back to the CPU."),
            Ai::TensorRt => crate::tr!("Nejrychlejší na NVIDIA, ale první běh každého modelu a velikosti kompiluje engine (může trvat minuty).", "Fastest on NVIDIA, but the first run of each model and size compiles an engine (can take minutes)."),
            Ai::Cuda => crate::tr!("Grafiky NVIDIA. Potřebuje nainstalovanou CUDA 13 a cuDNN.", "NVIDIA GPUs. Needs CUDA 13 and cuDNN installed."),
            Ai::MiGraphX => crate::tr!("AMD grafiky na Linuxu. Potřebuje nainstalovaný ROCm.", "AMD GPUs on Linux. Needs ROCm installed."),
            Ai::Cpu => crate::tr!("Funguje všude, ale 10-100× pomaleji než GPU.", "Works everywhere, but 10-100x slower than a GPU."),
        }
    }

    pub fn is_gpu(self) -> bool {
        self != Ai::Cpu
    }
}

/// Backends compiled into this build, best first. The CPU is always last.
pub fn available() -> Vec<Ai> {
    let mut v = Vec::new();
    #[cfg(windows)]
    v.push(Ai::DirectMl);
    #[cfg(feature = "cuda")]
    v.extend([Ai::TensorRt, Ai::Cuda]);
    #[cfg(feature = "migraphx")]
    v.push(Ai::MiGraphX);
    // On a Mac WebGPU (Metal) comes first: measured on an M4, RIFE 4.26 Heavy ran 1.42 fps at 1080p with
    // 151 MB/MP, while CoreML spent minutes compiling and fell back to the CPU (0.01 fps).
    #[cfg(any(feature = "webgpu", target_os = "macos"))]
    v.push(Ai::WebGpu);
    #[cfg(target_os = "macos")]
    v.extend([Ai::CoreMl, Ai::AppleNpu]);
    v.push(Ai::Cpu);
    v
}

/// What "Auto" means on this build. TensorRT is not picked automatically because of its long first-run compile.
pub fn auto() -> Ai {
    available().into_iter().find(|a| *a != Ai::TensorRt).unwrap_or(Ai::Cpu)
}

pub fn resolve(wanted: Option<Ai>) -> Ai {
    match wanted {
        Some(a) if available().contains(&a) => a,
        _ => auto(),
    }
}

/// Models that run on the Neural Engine as a whole. The others use operations Core ML does not have in the
/// format the Neural Engine accepts (RIFE: GridSample), so they would be cut into pieces and get slower.
pub fn fits_npu(model: &std::path::Path) -> bool {
    let name = model.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    ["animejanai", "ani4k", "realesr-animevideo"].iter().any(|n| name.starts_with(n))
}

/// The Neural Engine only computes in 16-bit floats. An ML Program keeps the 32-bit types of our models and
/// would silently stay on the CPU or GPU; the older NeuralNetwork format lets Core ML pick the precision.
#[cfg(target_os = "macos")]
fn npu_provider(cache_dir: &std::path::Path) -> ort::ep::ExecutionProviderDispatch {
    ort::ep::CoreML::default()
        .with_model_format(ort::ep::coreml::ModelFormat::NeuralNetwork)
        .with_compute_units(ort::ep::coreml::ComputeUnits::CPUAndNeuralEngine)
        .with_model_cache_dir(cache_dir.join("coreml-npu").to_string_lossy())
        .build()
        .error_on_failure()
}

/// Execution providers for a session. `error_on_failure` so a broken GPU setup is reported instead of silently
/// running on the CPU - the caller decides about the CPU fallback.
/// `nchw`: WebGPU with the NCHW layout. Its default NHWC convolution computes wrong results for some
/// shapes (3x3 stride-2 convolutions with input channels not divisible by 4: RIFE 4.26 Heavy melted);
/// NCHW is correct but slower, so it is only used when the self-check finds a problem.
pub fn providers(ai: Ai, device: i32, cache_dir: &std::path::Path, nchw: bool) -> Vec<ort::ep::ExecutionProviderDispatch> {
    let _ = (device, cache_dir, nchw);
    match ai {
        #[cfg(windows)]
        Ai::DirectMl => vec![ort::ep::DirectML::default().with_device_id(device.max(0)).build().error_on_failure()],
        #[cfg(target_os = "macos")]
        Ai::CoreMl => vec![ort::ep::CoreML::default()
            .with_model_format(ort::ep::coreml::ModelFormat::MLProgram)
            // TLAF_COREML_UNITS=all|ane|gpu|cpu to experiment. The Neural Engine has its own backend below.
            .with_compute_units(match std::env::var("TLAF_COREML_UNITS").ok().as_deref() {
                Some("all") => ort::ep::coreml::ComputeUnits::All,
                Some("ane") => ort::ep::coreml::ComputeUnits::CPUAndNeuralEngine,
                Some("cpu") => ort::ep::coreml::ComputeUnits::CPUOnly,
                _ => ort::ep::coreml::ComputeUnits::CPUAndGPU,
            })
            .with_model_cache_dir(cache_dir.join("coreml").to_string_lossy())
            .build()
            .error_on_failure()],
        #[cfg(target_os = "macos")]
        Ai::AppleNpu => vec![npu_provider(cache_dir)],
        #[cfg(any(feature = "webgpu", target_os = "macos"))]
        Ai::WebGpu => {
            let ep = ort::ep::WebGPU::default();
            let ep = if nchw { ep.with_preferred_layout(ort::ep::webgpu::PreferredLayout::NCHW) } else { ep };
            vec![ep.build().error_on_failure()]
        }
        #[cfg(feature = "cuda")]
        Ai::TensorRt => vec![
            ort::ep::TensorRT::default()
                .with_device_id(device.max(0))
                .with_fp16(true)
                .with_engine_cache(true)
                .with_engine_cache_path(cache_dir.join("tensorrt").to_string_lossy())
                .build()
                .error_on_failure(),
            ort::ep::CUDA::default().with_device_id(device.max(0)).build(),
        ],
        #[cfg(feature = "cuda")]
        Ai::Cuda => vec![ort::ep::CUDA::default().with_device_id(device.max(0)).build().error_on_failure()],
        #[cfg(feature = "migraphx")]
        Ai::MiGraphX => vec![ort::ep::MIGraphX::default().with_device_id(device.max(0)).build().error_on_failure()],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_simple_upscalers_go_to_the_neural_engine() {
        let fits = |m: &str| fits_npu(std::path::Path::new(m));
        assert!(fits("RealESRGANv2/animejanaiV3-HD-L2.onnx") && fits("RealESRGANv2/Ani4Kv2-G6i2-Compact.onnx"));
        assert!(!fits("rife_v2/rife_v4.26_heavy.onnx") && !fits("cugan/pro-conservative-up2x.onnx"));
    }
}
