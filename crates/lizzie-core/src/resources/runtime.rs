//! Java `KataGoRuntimeHelper` NVIDIA redistributable metadata and DLL/license selection.
use super::{invalid, validate_sha256, DownloadSpec, ResourceResult};
use serde::{Deserialize, Serialize};

pub const CUDA_VERSION: &str = "12.8";
pub const CUDNN_VERSION: &str = "9.8.0";
pub const TENSORRT_VERSION: &str = "10.9.0";
pub const CUDA_MANIFEST_URL: &str = "https://developer.download.nvidia.com/compute/cuda/redist/redistrib_12.8.0.json";
pub const CUDNN_MANIFEST_URL: &str = "https://developer.download.nvidia.com/compute/cudnn/redist/redistrib_9.8.0.json";
/// Java `NvidiaRuntimePins`: the CUDA 12.8 and cuDNN 9.8 packages, as key, version and SHA-256.
/// NVIDIA's redistrib JSON only says where to find them; a version or digest read from it at
/// install time would trust whatever it said that day.
const NVIDIA_PINS: [(&str, &str, &str); 5] = [
    (
        "cuda_cudart",
        "12.8.57",
        "2c7aa62a195d79229d4381c8bd0174a30502cf3d8124c6e94ee50a7fc8a1e9f4",
    ),
    (
        "libcublas",
        "12.8.3.14",
        "a2f990cf61f0086d942632f2455727240baa9378c2e9fa2bdda56ef81f6cf8ad",
    ),
    (
        "libnvjitlink",
        "12.8.61",
        "8258afaadbd9744d87070525067c497041dd52c6b22d11ba7297421fc8f6f39d",
    ),
    (
        "cuda_nvrtc",
        "12.8.61",
        "e43603b09f8a52d681ceb814c00b655af19da53692ab91671dabbf8071c8f93d",
    ),
    (
        "cudnn",
        "9.8.0.87",
        "d8a23705e3884b137b7e05449fb2b61bfa524e7cfc3fda80743d633f423c6ce4",
    ),
];
pub const TENSORRT_URL: &str = "https://developer.download.nvidia.com/compute/machine-learning/tensorrt/10.9.0/zip/TensorRT-10.9.0.34.Windows.win10.cuda-12.8.zip";
pub const TENSORRT_SHA256: &str = "c2758eb60191f01a47b24f54700e5463f577ebe129cd18fe835d0aa9f1e1a16d";
pub const TENSORRT_SIZE: u64 = 1_845_842_538;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct RuntimePackage {
    pub key: String,
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}
impl RuntimePackage {
    pub fn download_spec(&self) -> ResourceResult<DownloadSpec> {
        let file_name = self
            .url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid("Runtime URL has no archive name"))?;
        Ok(DownloadSpec {
            url: self.url.clone(),
            file_name: file_name.into(),
            size: Some(self.size),
            sha256: Some(self.sha256.clone()),
        })
    }
}
pub fn runtime_component_keys(backend: &str) -> &'static [&'static str] {
    match backend {
        "cuda" => &["cuda_cudart", "libcublas", "libnvjitlink", "cuda_nvrtc", "cudnn"],
        "tensorrt" => &[
            "cuda_cudart",
            "libcublas",
            "libnvjitlink",
            "cuda_nvrtc",
            "cudnn",
            "tensorrt",
        ],
        _ => &[],
    }
}
/// The DLLs a packaged Windows CUDA or TensorRT KataGo loads from outside its package, as
/// lowercase file names, `nvjitlink` for any `nvjitlink*.dll` (Java
/// `REQUIRED_NVIDIA_CUDA12_8_RUNTIME_DLL_GROUPS` and `REQUIRED_NVIDIA_TRT10_9_RUNTIME_DLL_GROUPS`,
/// less the zlib the package carries, with the ONNX parser the TensorRT package loads). The names
/// pin the major versions; `nvrtc64_120_0` and `nvrtc-builtins64_128` pin CUDA 12.8. Other
/// backends need none.
pub fn windows_nvidia_runtime_files(backend: &str) -> &'static [&'static str] {
    const CUDA: [&str; 7] = [
        "cudart64_12.dll",
        "cublas64_12.dll",
        "cublaslt64_12.dll",
        "cudnn64_9.dll",
        "nvjitlink",
        "nvrtc64_120_0.dll",
        "nvrtc-builtins64_128.dll",
    ];
    const TENSORRT: [&str; 10] = [
        "cudart64_12.dll",
        "cublas64_12.dll",
        "cublaslt64_12.dll",
        "cudnn64_9.dll",
        "nvjitlink",
        "nvrtc64_120_0.dll",
        "nvrtc-builtins64_128.dll",
        "nvinfer_10.dll",
        "nvinfer_plugin_10.dll",
        "nvonnxparser_10.dll",
    ];
    match backend {
        "cuda" => &CUDA,
        "tensorrt" => &TENSORRT,
        _ => &[],
    }
}
/// `backend`'s runtime files (`windows_nvidia_runtime_files`) that none of `dirs` holds as a file
/// of that name in any case (Java `hasFile`): the Windows loader finds them in the engine's folder
/// or on its `PATH`, so files from a system-wide install count as well as this app's. A backup,
/// an import library or a folder of a similar name is not the DLL. Unreadable directories hold
/// none.
pub fn missing_windows_nvidia_runtime(backend: &str, dirs: &[std::path::PathBuf]) -> Vec<&'static str> {
    let named = |name: &str, file: &str| {
        if file.ends_with(".dll") {
            name == file
        } else {
            name.starts_with(file) && name.ends_with(".dll")
        }
    };
    let mut missing = windows_nvidia_runtime_files(backend).to_vec();
    for dir in dirs {
        if missing.is_empty() {
            break;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            // Only a name that matches is looked at on disk: PATH folders such as System32 are large.
            if missing.iter().any(|file| named(&name, file)) && entry.path().is_file() {
                missing.retain(|file| !named(&name, file));
            }
        }
    }
    missing
}
/// `windows-x86_64`, with `cuda12` nested under cuDNN. The metadata must name the pinned version
/// and SHA-256 (`NVIDIA_PINS`); it only supplies where to download and the size.
pub fn parse_runtime_manifest(body: &str, manifest_url: &str, key: &str) -> ResourceResult<RuntimePackage> {
    if !matches!(manifest_url, CUDA_MANIFEST_URL | CUDNN_MANIFEST_URL) {
        return Err(invalid("Untrusted NVIDIA manifest URL"));
    }
    let root: serde_json::Value = serde_json::from_str(body)?;
    let package = root
        .get(key)
        .ok_or_else(|| invalid(format!("Missing NVIDIA package metadata: {key}")))?;
    let platform = package
        .get("windows-x86_64")
        .ok_or_else(|| invalid("Missing NVIDIA windows-x86_64 metadata"))?;
    let platform = if key == "cudnn" {
        platform
            .get("cuda12")
            .ok_or_else(|| invalid("Missing cuDNN cuda12 metadata"))?
    } else {
        platform
    };
    let text =
        |value: &serde_json::Value, key: &str| value.get(key).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let relative = text(platform, "relative_path");
    let version = text(package, "version");
    let sha256 = text(platform, "sha256").to_lowercase();
    validate_sha256(&sha256)?;
    let size = platform
        .get("size")
        .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .filter(|n| *n > 0)
        .ok_or_else(|| invalid("Missing NVIDIA package size"))?;
    if relative.is_empty() || version.is_empty() || relative.contains("..") || relative.contains(['\\', '?', '#']) {
        return Err(invalid("Incomplete or unsafe NVIDIA metadata"));
    }
    let url = if relative.starts_with("https://") {
        relative
    } else {
        format!(
            "{}/{}",
            manifest_url.rsplit_once('/').expect("manifest directory").0,
            relative.trim_start_matches('/')
        )
    };
    if !url.starts_with("https://developer.download.nvidia.com/")
        && !url.starts_with("https://developer.download.nvidia.cn/")
    {
        return Err(invalid("Untrusted NVIDIA package URL"));
    }
    let pin = NVIDIA_PINS.iter().find(|(pinned, ..)| *pinned == key);
    if !pin.is_some_and(|(_, pinned_version, pinned_sha256)| version == *pinned_version && sha256 == *pinned_sha256) {
        let (expected_version, expected_sha256) = pin.map_or(("?", "?"), |(_, v, s)| (*v, *s));
        return Err(invalid(format!(
            "Unexpected NVIDIA {key} metadata; expected version {expected_version} and SHA-256 {expected_sha256}"
        )));
    }
    Ok(RuntimePackage {
        key: key.into(),
        version,
        url,
        sha256,
        size,
    })
}
pub fn nvidia_runtime_packages(
    cuda_manifest: &str,
    cudnn_manifest: &str,
    backend: &str,
) -> ResourceResult<Vec<RuntimePackage>> {
    runtime_component_keys(backend)
        .iter()
        .map(|key| match *key {
            "tensorrt" => Ok(tensorrt_package()),
            "cudnn" => parse_runtime_manifest(cudnn_manifest, CUDNN_MANIFEST_URL, key),
            _ => parse_runtime_manifest(cuda_manifest, CUDA_MANIFEST_URL, key),
        })
        .collect()
}
pub fn tensorrt_package() -> RuntimePackage {
    RuntimePackage {
        key: "tensorrt".into(),
        version: "10.9.0.34".into(),
        url: TENSORRT_URL.into(),
        sha256: TENSORRT_SHA256.into(),
        size: TENSORRT_SIZE,
    }
}
pub fn should_extract_runtime_dll(key: &str, file_name: &str) -> bool {
    let lower = file_name.to_lowercase();
    lower.ends_with(".dll")
        && (key != "tensorrt"
            || ["nvinfer", "nvonnxparser", "onnx_proto", "myelin"]
                .iter()
                .any(|p| lower.starts_with(p)))
}
pub fn is_runtime_license(entry: &str) -> bool {
    let lower = entry.replace('\\', "/").to_lowercase();
    lower.rsplit('/').next() == Some("license.txt") || lower.contains("/license")
}
