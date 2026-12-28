//! Resource library behaviour through the same public interfaces used by setup flow/adapters.
use lizzie_core::{
    engine::{gtp::split_command, profile::EngineProfile},
    resources::*,
};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    fs::{self, File},
    io::{self, Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tempfile::TempDir;

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}
fn cancelled(value: bool) -> AtomicBool {
    AtomicBool::new(value)
}
fn facts(os: &str, name: Option<&str>, driver: &str) -> MachineFacts {
    let nvidia_gpus = name
        .map(|name| parse_nvidia_smi(&format!("{name}, N/A, {driver}, N/A"), true))
        .unwrap_or_default();
    MachineFacts {
        os: os.into(),
        arch: "x86_64".into(),
        cuda_compatibility: cuda_compatibility(Some(driver)),
        nvidia_status: if name.is_some() {
            NvidiaQueryStatus::Found
        } else {
            NvidiaQueryStatus::None
        },
        nvidia_gpus,
        opencl_icd: Some(false),
        ..Default::default()
    }
}
fn recommended(recommendation: &Recommendation) -> Option<&str> {
    recommendation
        .packages
        .iter()
        .find(|p| p.recommended)
        .map(|p| p.asset_id.as_str())
}

#[test]
fn embedded_catalog_has_per_asset_sources_and_capabilities() {
    let c = catalog();
    c.validate().unwrap();
    assert_eq!(c.schema_version, 3);
    assert_eq!(c.models.len(), 4);
    assert_eq!(c.assets.len(), 19);
    assert_eq!(c.default_model_id, "b11-flagship");
    for asset in c.assets.values() {
        assert!(asset.analysis);
        assert!(matches!(
            asset.contribution,
            CapabilityStatus::Unsupported | CapabilityStatus::Unverified
        ));
        assert_eq!(asset.focus, CapabilityStatus::Unsupported);
        assert!(!asset.license_texts.is_empty());
        assert!(c.asset_url(asset).unwrap().ends_with(&asset.asset_name));
        assert_eq!(asset.executable_sha256.len(), 64);
    }
    assert!(c
        .model_url(c.model("b11-flagship").unwrap())
        .starts_with(OFFICIAL_MODEL_PREFIX));
    assert!(c
        .model_url(c.model("b10-balanced").unwrap())
        .contains("lightvector/KataGo/releases/download/v1.17.1/"));
    let human = c.model("humansl-b18c384nbt-v0").unwrap();
    assert!(!human.analysis && !human.contribution);
    assert_eq!(human.size_bytes, 99_066_230);
    assert_eq!(human.sha256, "637746e44f0efe00ad1245a50aa9bbf0716efe364c43965ead97bd6835d84ab5");
    assert_eq!(c.model_url(human), "https://media.katagotraining.org/uploaded/networks/models_extra/b18c384nbt-humanv0.bin.gz");
    assert_eq!(c.assets_for_platform("windows-x64").count(), 11);
}
#[test]
fn catalog_rejects_untrusted_names_digests_urls_and_source_identity() {
    let original = serde_json::to_value(catalog()).unwrap();
    for (pointer, value) in [
        ("/assets/linux-cpu/assetName", "../engine.zip"),
        ("/assets/linux-cpu/assetName", "C:\\evil.zip"),
        ("/assets/linux-cpu/sha256", "abcd"),
        ("/assets/linux-cpu/executableSha256", "xyz"),
        (
            "/models/b11-flagship/downloadUrl",
            "https://evil.example/network.bin.gz",
        ),
        ("/models/humansl-b18c384nbt-v0/downloadUrl", "https://evil.example/b18c384nbt-humanv0.bin.gz"),
        ("/assets/linux-cpu/releaseRepository", "attacker/engines"),
        ("/assets/linux-cpu/sourceCommit", "bad"),
        ("/assets/linux-cpu/releaseTag", "latest"),
        ("/assets/linux-cpu/assetName", "katago-v1.18.1-eigen+bs50-linux-x64.zip"),
        ("/assets/linux-cpu/requiredFiles/0", "other"),
        ("/assets/windows-directml/contribution", "unverified"),
        ("/assets/windows-nvidia/cuda", "13.2"),
        ("/assets/windows-tensorrt/tensorrt", "10.8.0"),
    ] {
        let mut json = original.clone();
        *json.pointer_mut(pointer).unwrap() = value.into();
        assert!(Catalog::from_json(&json.to_string()).is_err(), "{pointer}: {value}");
    }
    let c = catalog();
    let mut forged = c.assets["linux-cpu"].clone();
    forged.size_bytes += 1;
    assert!(c.asset_url(&forged).is_err());
}
#[test]
fn windows_recommendation_follows_driver_and_compute_rules() {
    let c = catalog();
    let r = recommend(&facts("windows", Some("NVIDIA GeForce RTX 4070"), "580.88"), &c);
    assert_eq!(recommended(&r), Some("windows-nvidia"));
    assert!(
        !r.packages
            .iter()
            .find(|p| p.asset_id == "windows-tensorrt")
            .unwrap()
            .eligible
    );
    let r = recommend(&facts("windows", Some("RTX 3060"), "580.88"), &c);
    let trt = r.packages.iter().find(|p| p.asset_id == "windows-tensorrt").unwrap();
    assert!(trt.eligible);
    assert!(!trt.recommended);
    assert!(trt.reasons.contains(&RecommendationReason::TensorRtAllowed));
    let r = recommend(&facts("windows", Some("RTX 3060"), "550.10"), &c);
    let cuda = r.packages.iter().find(|p| p.asset_id == "windows-nvidia").unwrap();
    assert!(cuda.recommended);
    assert!(cuda.reasons.contains(&RecommendationReason::DriverProbeRequired));
    assert!(cuda
        .missing_dependencies
        .contains(&MissingDependency::WindowsNvidiaRuntime));
    let r = recommend(&facts("windows", Some("RTX 3060"), "520.61"), &c);
    assert!(
        !r.packages
            .iter()
            .find(|p| p.asset_id == "windows-nvidia")
            .unwrap()
            .eligible
    );
    assert_eq!(recommended(&r), Some("windows-cpu"));
    for p in r.packages {
        if p.tier != SupportTier::Stable {
            assert!(!p.recommended);
        }
    }
}
#[test]
fn fallback_linux_dependencies_and_unknown_vram_are_explicit() {
    let c = catalog();
    let mut f = facts("windows", None, "N/A");
    f.opencl_icd = Some(true);
    assert_eq!(recommended(&recommend(&f, &c)), Some("windows-opencl"));
    f.opencl_icd = Some(false);
    assert_eq!(recommended(&recommend(&f, &c)), Some("windows-cpu"));
    let mut f = facts("linux", Some("RTX 4070"), "580.88");
    assert_eq!(f.best_gpu().unwrap().memory_mib, None);
    f.loader_libraries = Some(vec![
        "libcuda.so.1".into(),
        "libcublas.so.12".into(),
        "libcublasLt.so.12".into(),
        "libssl.so.3".into(),
        "libcrypto.so.3".into(),
    ]);
    let r = recommend(&f, &c);
    let cuda = r.packages.iter().find(|p| p.asset_id == "linux-nvidia-cu128").unwrap();
    assert!(!cuda.eligible);
    assert!(!cuda.recommended);
    assert!(cuda
        .missing_dependencies
        .contains(&MissingDependency::LinuxLibrary("libcudnn.so.9".into())));
    assert_eq!(recommended(&r), Some("linux-cpu"));
    f.loader_libraries.as_mut().unwrap().push("libcudnn.so.9".into());
    f.loader_libraries.as_mut().unwrap().push("libnvrtc.so.12".into());
    assert_eq!(recommended(&recommend(&f, &c)), Some("linux-nvidia-cu128"));
}
#[test]
fn experimental_backends_state_their_requirements_without_reporting_them_missing() {
    let c = catalog();
    let mut f = facts("windows", Some("NVIDIA GeForce RTX 5070 Ti"), "580.88");
    f.opencl_icd = Some(false);
    let r = recommend(&f, &c);
    let option = |id: &str| r.packages.iter().find(|p| p.asset_id == id).unwrap();
    let directml = option("windows-directml");
    assert_eq!(directml.unchecked_requirements, vec![UncheckedRequirement::DirectX12]);
    assert!(directml.missing_dependencies.is_empty());
    assert!(directml.eligible);
    assert_eq!(option("windows-openvino").unchecked_requirements, vec![UncheckedRequirement::OpenVinoDevice]);
    for p in r.packages.iter().filter(|p| c.assets[&p.asset_id].backend == "rocm") {
        assert_eq!(
            p.unchecked_requirements,
            vec![UncheckedRequirement::RocmFamily(c.assets[&p.asset_id].gpu_family.clone())]
        );
        assert!(p.missing_dependencies.is_empty(), "{}", p.asset_id);
    }
    // A dependency detection found absent is still reported missing.
    assert_eq!(option("windows-opencl").missing_dependencies, vec![MissingDependency::OpenclIcd]);
    assert!(option("windows-opencl").unchecked_requirements.is_empty());
}
#[test]
fn mac_arch_rosetta_and_model_default() {
    let c = catalog();
    for (arch, rosetta, expected) in [
        ("aarch64", false, "macos-arm64"),
        ("x86_64", false, "macos-amd64"),
        ("x86_64", true, "macos-arm64"),
    ] {
        let f = MachineFacts {
            os: "macos".into(),
            arch: arch.into(),
            rosetta: Some(rosetta),
            ..Default::default()
        };
        let r = recommend(&f, &c);
        assert_eq!(recommended(&r), Some(expected));
        assert_eq!(r.models.len(), 3);
        assert_eq!(r.models.iter().find(|m| m.is_default).unwrap().id, "b11-flagship");
        if rosetta {
            assert!(r.packages[0].reasons.contains(&RecommendationReason::RosettaUseArm64));
        }
    }
}
#[test]
fn the_recommended_card_follows_the_catalog_default_model() {
    // The recommended-weight update may point the default at another tier's entry.
    let mut c = catalog();
    c.default_model_id = "b10-balanced".into();
    let r = recommend(&MachineFacts::default(), &c);
    let defaults: Vec<&str> = r.models.iter().filter(|m| m.is_default).map(|m| m.id.as_str()).collect();
    assert_eq!(defaults, ["b10-balanced"]);
    assert_eq!(r.models.iter().find(|m| m.id == "b10-balanced").unwrap().tier, "balanced");
}
#[test]
fn nvidia_csv_fallback_best_gpu_and_driver_boundaries() {
    let gpus = parse_nvidia_smi(
        "\"NVIDIA, RTX 3060\", 8.6, 580.88, 12288\nRTX 4070, N/A, 580.88, N/A\nMystery, N/A, N/A, N/A",
        true,
    );
    assert_eq!(gpus.len(), 3);
    assert!(!gpus[0].compute.as_ref().unwrap().inferred);
    assert!(gpus[1].compute.as_ref().unwrap().inferred);
    assert_eq!(gpus[1].memory_mib, None);
    assert_eq!(gpus[2].compute, None);
    assert_eq!(gpus[2].driver, None);
    assert_eq!(best_gpu(&gpus).unwrap().name, "RTX 4070");
    let old = parse_nvidia_smi("RTX 3060, 550.10, 12000\nRTX 3060, 550.10, 16000", false);
    assert_eq!(best_gpu(&old).unwrap().memory_mib, Some(16000));
    assert_eq!(cuda_compatibility(Some("570.65")), CudaCompatibility::Supported);
    assert_eq!(cuda_compatibility(Some("570.64")), CudaCompatibility::ProbeRequired);
    assert_eq!(cuda_compatibility(Some("528.33")), CudaCompatibility::ProbeRequired);
    assert_eq!(cuda_compatibility(Some("528.32")), CudaCompatibility::Unsupported);
    assert_eq!(cuda_compatibility(Some("N/A")), CudaCompatibility::Unknown);
    for (name, rank) in [
        ("RTX 5070", 120),
        ("RTX A5000", 86),
        ("A100", 80),
        ("T4", 75),
        ("GTX 1660", 75),
        ("GTX 1080", 61),
        ("L40S", 89),
    ] {
        assert_eq!(infer_compute(name).unwrap().rank(), rank, "{name}");
    }
}

#[derive(Default)]
struct FixtureProbe {
    outputs: BTreeMap<String, ProbeOutput>,
    files: BTreeMap<PathBuf, Vec<u8>>,
    dirs: BTreeMap<PathBuf, Vec<PathBuf>>,
    env: BTreeMap<String, String>,
    links: BTreeMap<PathBuf, PathBuf>,
    calls: RefCell<Vec<(String, Vec<String>, Duration)>>,
}
impl Probe for FixtureProbe {
    fn cpu_avx2_fma(&self) -> Option<bool> {
        Some(true)
    }
    fn run(&self, program: &str, args: &[String], timeout: Duration) -> io::Result<ProbeOutput> {
        self.calls.borrow_mut().push((program.into(), args.to_vec(), timeout));
        self.outputs
            .get(&format!("{program} {}", args.join(" ")))
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "fixture command unavailable"))
    }
    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "fixture file absent"))
    }
    fn list_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        self.dirs
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "fixture dir absent"))
    }
    fn env_var(&self, key: &str) -> Option<String> {
        self.env.get(key).cloned()
    }
    fn logical_cpus(&self) -> Option<u32> {
        Some(8)
    }
    fn read_link(&self, path: &Path) -> io::Result<PathBuf> {
        self.links
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "fixture path is not a link"))
    }
}
fn success(stdout: &str) -> ProbeOutput {
    ProbeOutput {
        stdout: stdout.into(),
        exit_code: Some(0),
        ..Default::default()
    }
}
#[test]
fn machine_probe_is_bounded_and_platform_paths_are_testable() {
    let mut p = FixtureProbe::default();
    p.outputs.insert("/usr/lib/wsl/lib/nvidia-smi --query-gpu=name,compute_cap,driver_version,memory.total --format=csv,noheader,nounits".into(), success("RTX 5070 Ti, 12.0, 580.88, N/A"));
    p.outputs.insert(
        "/sbin/ldconfig -p".into(),
        success(
            "libcudnn.so.9 (libc6,x86-64) => /lib/libcudnn.so.9\nlibOpenCL.so.1 (libc6,x86-64) => /lib/libOpenCL.so.1",
        ),
    );
    p.files
        .insert("/proc/meminfo".into(), b"MemTotal: 1048576 kB\n".to_vec());
    p.files
        .insert("/proc/cpuinfo".into(), b"model name : Fixture CPU\n".to_vec());
    p.dirs.insert(
        "/etc/OpenCL/vendors".into(),
        vec!["/etc/OpenCL/vendors/vendor.icd".into()],
    );
    let f = detect_machine(&p, "linux", "x86_64");
    assert_eq!(f.total_memory_bytes, Some(1024 * 1024 * 1024));
    assert_eq!(f.cpu_name.as_deref(), Some("Fixture CPU"));
    assert_eq!(f.nvidia_status, NvidiaQueryStatus::Found);
    assert_eq!(f.best_gpu().unwrap().memory_mib, None);
    assert_eq!(f.opencl_icd, Some(true));
    assert!(p
        .calls
        .borrow()
        .iter()
        .filter(|(cmd, _, _)| cmd.contains("nvidia-smi"))
        .all(|(_, _, timeout)| *timeout == Duration::from_secs(8)));
    let mut p = FixtureProbe::default();
    p.env.insert("SystemRoot".into(), "C:\\Windows".into());
    p.files.insert("C:\\Windows\\System32\\OpenCL.dll".into(), vec![1]);
    let identifier = "AMD64 Family 26 Model 68 Stepping 0, AuthenticAMD";
    p.env.insert("PROCESSOR_IDENTIFIER".into(), identifier.into());
    let cpu_query = "reg.exe query HKLM\\HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0 /v ProcessorNameString";
    p.outputs.insert(
        cpu_query.into(),
        success("\r\nHKEY_LOCAL_MACHINE\\HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0\r\n    ProcessorNameString    REG_SZ    AMD Ryzen 9 9955HX3D 16-Core Processor   \r\n\r\n"),
    );
    let f = detect_machine(&p, "windows", "x86_64");
    assert_eq!(f.opencl_icd, Some(true));
    assert_eq!(f.cpu_name.as_deref(), Some("AMD Ryzen 9 9955HX3D 16-Core Processor"));
    assert_eq!(
        p.calls
            .borrow()
            .iter()
            .find(|(cmd, _, _)| cmd.contains("nvidia-smi"))
            .unwrap()
            .0,
        "C:\\Windows\\System32\\nvidia-smi.exe"
    );
    // Without the model name, the CPUID description is still true.
    p.outputs.remove(cpu_query);
    assert_eq!(detect_machine(&p, "windows", "x86_64").cpu_name.as_deref(), Some(identifier));
    p.outputs.insert(
        cpu_query.into(),
        ProbeOutput {
            exit_code: Some(1),
            ..Default::default()
        },
    );
    assert_eq!(detect_machine(&p, "windows", "x86_64").cpu_name.as_deref(), Some(identifier));
    let mut p = FixtureProbe::default();
    for (key, value) in [
        ("hw.model", "Mac14,6"),
        ("machdep.cpu.brand_string", "Apple M2 Max"),
        ("hw.machine", "x86_64"),
        ("hw.logicalcpu", "12"),
        ("hw.memsize", "34359738368"),
        ("sysctl.proc_translated", "1"),
    ] {
        p.outputs.insert(format!("/usr/sbin/sysctl -n {key}"), success(value));
    }
    p.outputs
        .insert("/usr/bin/sw_vers -buildVersion".into(), success("24G90"));
    let f = detect_machine(&p, "macos", "x86_64");
    assert_eq!(f.platform(), Some("macos-arm64"));
    assert_eq!(f.logical_cpus, Some(12));
    let apple = f.apple.unwrap();
    assert_eq!(apple.build.as_deref(), Some("24G90"));
    // Apple silicon (here under Rosetta): its chip is the GPU the 显卡 row shows.
    assert_eq!(apple.chip.as_deref(), Some("Apple M2 Max"));
    assert!(f.gpu_names.is_empty());
}
#[test]
fn non_nvidia_gpus_are_named_for_display_without_changing_the_recommendation() {
    let c = catalog();
    let windows_script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-CimInstance Win32_VideoController | ForEach-Object { \"$($_.PNPDeviceID)`t$($_.Name)\" }";
    let windows = |opencl: bool| {
        let mut p = FixtureProbe::default();
        p.env.insert("SystemRoot".into(), "C:\\Windows".into());
        if opencl {
            p.files.insert("C:\\Windows\\System32\\OpenCL.dll".into(), vec![1]);
        }
        p.outputs.insert(
            format!("powershell.exe -NoProfile -NonInteractive -Command {windows_script}"),
            success("ROOT\\DISPLAY\\0000\tMuMu Virtual Display Adapter\r\nPCI\\VEN_1002&DEV_13C0\\4&1\tAMD Radeon(TM) 610M\r\nSWD\\REMOTEDISPLAYENUM\\1\tMicrosoft Remote Display Adapter\r\nPCI\\VEN_8086&DEV_46A6\\3&2\tIntel(R) Iris(R) Xe Graphics\r\n"),
        );
        detect_machine(&p, "windows", "x86_64")
    };
    // Software display adapters are not graphics cards; OpenCL alone decides between OpenCL and CPU.
    let f = windows(true);
    assert_eq!(f.gpu_names, ["AMD Radeon(TM) 610M", "Intel(R) Iris(R) Xe Graphics"]);
    assert_eq!(f.nvidia_status, NvidiaQueryStatus::Failed);
    assert_eq!(recommended(&recommend(&f, &c)), Some("windows-opencl"));
    assert_eq!(recommended(&recommend(&windows(false), &c)), Some("windows-cpu-avx2"));

    // Linux: DRM cards named from pci.ids; a device the database does not list yet as lspci shows it.
    let mut p = FixtureProbe::default();
    p.dirs.insert(
        "/sys/class/drm".into(),
        ["card1", "card0-Virtual-1", "renderD128", "version", "card0"]
            .map(|n| PathBuf::from(format!("/sys/class/drm/{n}")))
            .to_vec(),
    );
    for (card, vendor, device) in [("card0", "0x15ad", "0x0405"), ("card1", "0x1002", "0x7fff")] {
        p.files.insert(format!("/sys/class/drm/{card}/device/vendor").into(), format!("{vendor}\n").into_bytes());
        p.files.insert(format!("/sys/class/drm/{card}/device/device").into(), format!("{device}\n").into_bytes());
    }
    p.files.insert(
        "/usr/share/misc/pci.ids".into(),
        b"# pci.ids\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t7480  Navi 33 [Radeon RX 7600]\n15ad  VMware\n\t0405  SVGA II Adapter\n\t\t15ad 0405  SVGA II Adapter\n\t0710  SVGA Adapter\n1af4  Red Hat, Inc.\n\t0405  Not it\nC 03  Display controller\n".to_vec(),
    );
    p.outputs.insert(
        "/sbin/ldconfig -p".into(),
        success("libssl.so.3 (libc6,x86-64) => /lib/libssl.so.3\nlibcrypto.so.3 (libc6,x86-64) => /lib/libcrypto.so.3"),
    );
    let f = detect_machine(&p, "linux", "x86_64");
    assert_eq!(f.gpu_names, ["VMware SVGA II Adapter", "Advanced Micro Devices, Inc. [AMD/ATI] Device 7fff"]);
    assert_eq!(recommended(&recommend(&f, &c)), Some("linux-cpu-avx2"));
    // OpenCL needs both the loader and an ICD (an AMD or Intel driver's); either alone stays CPU.
    p.dirs.insert("/etc/OpenCL/vendors".into(), vec!["/etc/OpenCL/vendors/amdocl64.icd".into()]);
    assert_eq!(recommended(&recommend(&detect_machine(&p, "linux", "x86_64"), &c)), Some("linux-cpu-avx2"));
    p.outputs.insert(
        "/sbin/ldconfig -p".into(),
        success("libssl.so.3 (libc6,x86-64) => /lib/libssl.so.3\nlibcrypto.so.3 (libc6,x86-64) => /lib/libcrypto.so.3\nlibOpenCL.so.1 (libc6,x86-64) => /lib/libOpenCL.so.1"),
    );
    assert_eq!(recommended(&recommend(&detect_machine(&p, "linux", "x86_64"), &c)), Some("linux-opencl"));
    p.dirs.remove(Path::new("/etc/OpenCL/vendors"));
    assert_eq!(recommended(&recommend(&detect_machine(&p, "linux", "x86_64"), &c)), Some("linux-cpu-avx2"));
    // A found NVIDIA GPU keeps its own row: the same cards are not looked up.
    p.outputs.insert("nvidia-smi --query-gpu=name,compute_cap,driver_version,memory.total --format=csv,noheader,nounits".into(), success("RTX 4070, 8.9, 580.88, 12282"));
    assert!(detect_machine(&p, "linux", "x86_64").gpu_names.is_empty());

    // Intel Mac: system_profiler's adapters; the CPU is not shown as the GPU; the recommendation
    // stays the Intel Metal package.
    let mut p = FixtureProbe::default();
    for (key, value) in [("machdep.cpu.brand_string", "Intel(R) Core(TM) i7-8559U"), ("hw.machine", "x86_64"), ("sysctl.proc_translated", "0")] {
        p.outputs.insert(format!("/usr/sbin/sysctl -n {key}"), success(value));
    }
    let f = detect_machine(&p, "macos", "x86_64");
    assert!(f.gpu_names.is_empty() && f.apple.as_ref().unwrap().chip.is_none(), "{f:?}");
    assert_eq!(f.cpu_name.as_deref(), Some("Intel(R) Core(TM) i7-8559U"));
    p.outputs.insert(
        "/usr/sbin/system_profiler SPDisplaysDataType -json".into(),
        success(r#"{"SPDisplaysDataType":[{"_name":"kHW_IntelIrisPlusGraphics655Item","sppci_model":"Intel Iris Plus Graphics 655"}]}"#),
    );
    let f = detect_machine(&p, "macos", "x86_64");
    assert_eq!(f.gpu_names, ["Intel Iris Plus Graphics 655"]);
    assert_eq!(recommended(&recommend(&f, &c)), Some("macos-amd64"));
}

/// A queued response: status, total length, body.
type Response = (u16, Option<u64>, Vec<u8>);

struct MemoryFetch {
    /// Failures returned, in order, before any queued response.
    errors: RefCell<VecDeque<ResourceError>>,
    responses: RefCell<VecDeque<Response>>,
    offsets: RefCell<Vec<Option<u64>>>,
}
impl MemoryFetch {
    fn new(responses: Vec<Response>) -> Self {
        Self {
            errors: RefCell::new(VecDeque::new()),
            responses: RefCell::new(responses.into()),
            offsets: RefCell::new(Vec::new()),
        }
    }
    fn failing_first(self, errors: Vec<ResourceError>) -> Self {
        *self.errors.borrow_mut() = errors.into();
        self
    }
}
impl Fetch for MemoryFetch {
    fn get(&self, _: &str, offset: Option<u64>) -> ResourceResult<FetchResponse> {
        self.offsets.borrow_mut().push(offset);
        if let Some(error) = self.errors.borrow_mut().pop_front() {
            return Err(error);
        }
        let (status, total_length, data) = self.responses.borrow_mut().pop_front().expect("unexpected GET");
        Ok(FetchResponse {
            status,
            total_length,
            content_type: None,
            content_range: (status == 206).then(|| ContentRange {
                start: offset.unwrap_or(0),
                end: offset.unwrap_or(0) + data.len() as u64 - 1,
                total: total_length.unwrap(),
            }),
            body: Box::new(Cursor::new(data)),
        })
    }
}
fn spec(data: &[u8]) -> DownloadSpec {
    DownloadSpec {
        urls: vec!["https://fixture.invalid/resource".into()],
        file_name: "resource.zip".into(),
        size: Some(data.len() as u64),
        sha256: Some(digest(data)),
    }
}
#[test]
fn download_resumes_and_reuses_verified_target() {
    let dir = TempDir::new().unwrap();
    let data = b"a verified package";
    fs::write(dir.path().join("resource.zip.part"), &data[..5]).unwrap();
    let fetch = MemoryFetch::new(vec![(206, Some(data.len() as u64), data[5..].to_vec())]);
    let result = download(&fetch, dir.path(), &spec(data), &cancelled(false), |_| {}, |_, _| {}).unwrap();
    assert_eq!(fetch.offsets.borrow().as_slice(), &[Some(5)]);
    assert_eq!(fs::read(&result.path).unwrap(), data);
    let reused = download(&fetch, dir.path(), &spec(data), &cancelled(false), |_| {}, |_, _| {}).unwrap();
    assert!(reused.reused);
    assert_eq!(fetch.offsets.borrow().len(), 1);
}
#[test]
fn complete_partial_moves_without_network_and_416_restarts_invalid_partial() {
    let dir = TempDir::new().unwrap();
    let data = b"whole package";
    fs::write(dir.path().join("resource.zip.part"), data).unwrap();
    let fetch = MemoryFetch::new(vec![]);
    download(&fetch, dir.path(), &spec(data), &cancelled(false), |_| {}, |_, _| {}).unwrap();
    assert!(fetch.offsets.borrow().is_empty());
    fs::remove_file(dir.path().join("resource.zip")).unwrap();
    fs::write(dir.path().join("resource.zip.part"), b"stale").unwrap();
    let fetch = MemoryFetch::new(vec![
        (416, Some(3), Vec::new()),
        (200, Some(data.len() as u64), data.to_vec()),
    ]);
    download(&fetch, dir.path(), &spec(data), &cancelled(false), |_| {}, |_, _| {}).unwrap();
    assert_eq!(fetch.offsets.borrow().as_slice(), &[Some(5), None]);
}

#[test]
fn ignored_range_checks_the_prefix_across_short_reads_before_overwriting() {
    struct SplitBody(RefCell<Option<Box<dyn Read + Send>>>);
    impl Fetch for SplitBody {
        fn get(&self, _: &str, offset: Option<u64>) -> ResourceResult<FetchResponse> {
            assert_eq!(offset, Some(5));
            Ok(FetchResponse {
                status: 200,
                total_length: None,
                content_type: Some("application/octet-stream".into()),
                content_range: None,
                body: self.0.take().expect("only one request"),
            })
        }
    }
    struct Disconnect;
    impl Read for Disconnect {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::ConnectionReset.into())
        }
    }

    let dir = TempDir::new().unwrap();
    let part = dir.path().join("resource.zip.part");
    let target = dir.path().join("resource.zip");
    let data = b"valid short file!!";
    fs::write(&part, &data[..5]).unwrap();
    fs::write(&target, b"old").unwrap();
    let run = |body: Box<dyn Read + Send>| {
        let fetch = SplitBody(RefCell::new(Some(body)));
        download(&fetch, dir.path(), &spec(data), &cancelled(false), |_| {}, |_, _| {})
    };
    for page in ["<html>error</html>", r#"{"error":"failed"}"#] {
        let bytes = page.as_bytes();
        let err = run(Box::new((&bytes[..1]).chain(&bytes[1..]))).unwrap_err();
        assert!(matches!(err, ResourceError::UnexpectedContent(_)), "{err:?}");
        assert_eq!(fs::read(&part).unwrap(), data[..5]);
        assert_eq!(fs::read(&target).unwrap(), b"old");
    }
    let err = run(Box::new((&data[..1]).chain(Disconnect))).unwrap_err();
    assert!(matches!(err, ResourceError::Interrupted(_)));
    assert_eq!(fs::read(&part).unwrap(), data[..5]);
    assert_eq!(fs::read(&target).unwrap(), b"old");
    run(Box::new((&data[..1]).chain(&data[1..]))).unwrap();
    assert_eq!(fs::read(target).unwrap(), data);
    assert!(!part.exists());
}

#[test]
fn range_ignored_restarts_and_integrity_failure_discards_only_partial() {
    let dir = TempDir::new().unwrap();
    let data = b"whole package";
    fs::write(dir.path().join("resource.zip.part"), b"old").unwrap();
    let fetch = MemoryFetch::new(vec![(200, Some(data.len() as u64), data.to_vec())]);
    download(&fetch, dir.path(), &spec(data), &cancelled(false), |_| {}, |_, _| {}).unwrap();
    assert_eq!(fetch.offsets.borrow().as_slice(), &[Some(3)]);
    assert_eq!(fs::read(dir.path().join("resource.zip")).unwrap(), data);
    fs::write(dir.path().join("resource.zip"), b"previous target").unwrap();
    let fetch = MemoryFetch::new(vec![(200, Some(data.len() as u64), vec![b'X'; data.len()])]);
    let error = download(&fetch, dir.path(), &spec(data), &cancelled(false), |_| {}, |_, _| {}).unwrap_err();
    assert!(matches!(error, ResourceError::Integrity { .. }));
    assert!(!dir.path().join("resource.zip.part").exists());
    assert_eq!(fs::read(dir.path().join("resource.zip")).unwrap(), b"previous target");
}
#[test]
fn download_cancel_keeps_partial_and_remote_unhashed_weights_need_over_one_mib() {
    let dir = TempDir::new().unwrap();
    let data = vec![7; 200_000];
    let token = cancelled(false);
    let fetch = MemoryFetch::new(vec![(200, Some(data.len() as u64), data.clone())]);
    let error = download(
        &fetch,
        dir.path(),
        &spec(&data),
        &token,
        |_| token.store(true, Ordering::Relaxed),
        |_, _| {},
    )
    .unwrap_err();
    assert!(matches!(error, ResourceError::Cancelled));
    assert!(dir.path().join("resource.zip.part").is_file());
    assert!(!dir.path().join("resource.zip").exists());
    fs::remove_file(dir.path().join("resource.zip.part")).unwrap();
    let mut nohash = spec(b"tiny");
    nohash.size = None;
    nohash.sha256 = None;
    let fetch = MemoryFetch::new(vec![(200, Some(4), b"tiny".to_vec())]);
    assert!(matches!(
        download(&fetch, dir.path(), &nohash, &cancelled(false), |_| {}, |_, _| {}),
        Err(ResourceError::Integrity { .. })
    ));
}
/// Through [`RetryingFetch`], a request that got no response (refused, or an HTTPS filter
/// answering without TLS) is made again from the partial file, three requests at most;
/// cancelling stops the wait. A plain download makes it once.
#[test]
fn retrying_fetch_tries_again_after_no_response_from_the_partial_three_requests_at_most() {
    let dir = TempDir::new().unwrap();
    let data = b"a verified package";
    let token = cancelled(false);
    fs::write(dir.path().join("resource.zip.part"), &data[..5]).unwrap();
    let fetch = MemoryFetch::new(vec![(206, Some(data.len() as u64), data[5..].to_vec())]).failing_first(vec![
        ResourceError::Unreachable("tcp connect error: Connection refused".into()),
        ResourceError::Intercepted("received corrupt message of type InvalidContentType".into()),
    ]);
    let result = download(&RetryingFetch::new(&fetch, &token), dir.path(), &spec(data), &token, |_| {}, |_, _| {}).unwrap();
    assert_eq!(fetch.offsets.borrow().as_slice(), &[Some(5); 3]);
    assert_eq!(fs::read(&result.path).unwrap(), data);

    // Every request intercepted: the third failure is the download's, the partial kept.
    fs::remove_file(&result.path).unwrap();
    fs::write(dir.path().join("resource.zip.part"), &data[..5]).unwrap();
    let intercepted = || ResourceError::Intercepted("InvalidContentType".into());
    let fetch = MemoryFetch::new(vec![]).failing_first((0..10).map(|_| intercepted()).collect());
    let error = download(&RetryingFetch::new(&fetch, &token), dir.path(), &spec(data), &token, |_| {}, |_, _| {}).unwrap_err();
    assert!(matches!(error, ResourceError::Intercepted(_)), "{error:?}");
    assert_eq!(fetch.offsets.borrow().len(), 3);
    assert_eq!(fs::read(dir.path().join("resource.zip.part")).unwrap(), &data[..5]);

    // Without the wrapper the first failure of the one address is final.
    let fetch = MemoryFetch::new(vec![]).failing_first(vec![intercepted()]);
    let error = download(&fetch, dir.path(), &spec(data), &token, |_| {}, |_, _| {}).unwrap_err();
    assert!(matches!(error, ResourceError::Intercepted(_)), "{error:?}");
    assert_eq!(fetch.offsets.borrow().len(), 1);

    // Cancelled while it waits to try again: no further request.
    struct CancelOnFailure<'a>(&'a AtomicBool, RefCell<u32>);
    impl Fetch for CancelOnFailure<'_> {
        fn get(&self, _: &str, _: Option<u64>) -> ResourceResult<FetchResponse> {
            *self.1.borrow_mut() += 1;
            self.0.store(true, Ordering::Relaxed);
            Err(ResourceError::Unreachable("tcp connect error: Connection refused".into()))
        }
    }
    let token = cancelled(false);
    let fetch = CancelOnFailure(&token, RefCell::new(0));
    let error = download(&RetryingFetch::new(&fetch, &token), dir.path(), &spec(data), &token, |_| {}, |_, _| {}).unwrap_err();
    assert!(matches!(error, ResourceError::Cancelled), "{error:?}");
    assert_eq!(*fetch.1.borrow(), 1);
}

fn archive(path: &Path, entries: &[(&str, &[u8])]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    for (name, bytes) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}
fn fixture_package(dir: &Path, bytes: &[u8], extra: Option<(&str, &[u8])>) -> (Catalog, PathBuf) {
    let path = dir.join("engine.zip");
    let mut entries: Vec<(&str, &[u8])> = vec![
        ("katago", bytes),
        ("default_gtp.cfg", b"numSearchThreads = 8\n"),
        (
            "analysis_example.cfg",
            b"numAnalysisThreads = 2\nnumSearchThreadsPerAnalysisThread = 16\n",
        ),
    ];
    if let Some(extra) = extra {
        entries.push(extra);
    }
    archive(&path, &entries);
    let mut c = catalog();
    let asset = c.assets.get_mut("linux-cpu").unwrap();
    asset.sha256 = sha256_file(&path).unwrap();
    asset.size_bytes = fs::metadata(&path).unwrap().len();
    asset.executable_sha256 = digest(bytes);
    asset.executable_size_bytes = bytes.len() as u64;
    (c, path)
}
#[test]
fn package_install_receipt_inventory_configs_and_repair() {
    let temp = TempDir::new().unwrap();
    let (c, zip) = fixture_package(temp.path(), b"engine one", None);
    let store = ResourceStore::new(temp.path().join("resources"));
    let installed = store
        .install_package(&c, "linux-cpu", &zip, ResourceSource::Download, None, &cancelled(false))
        .unwrap();
    assert_eq!(fs::read(&installed.executable).unwrap(), b"engine one");
    assert_eq!(installed.receipt.archive_sha256, c.assets["linux-cpu"].sha256);
    assert!(installed.directory.join("resource.json").is_file());
    assert!(!installed.directory.join("licenses").exists());
    assert!(!installed.directory.join("source-package.json").exists());
    assert!(installed.is_current(&c.assets["linux-cpu"]));
    fs::write(store.gtp_config(), "user edits\n").unwrap();
    store
        .install_package(&c, "linux-cpu", &zip, ResourceSource::Download, None, &cancelled(false))
        .unwrap();
    assert_eq!(fs::read_to_string(store.gtp_config()).unwrap(), "user edits\n");
    fs::remove_file(store.analysis_config()).unwrap();
    store.repair_analysis_config().unwrap();
    assert!(fs::read_to_string(store.analysis_config())
        .unwrap()
        .contains("numAnalysisThreads = 2"));
    let inventory = store.inventory().unwrap();
    assert_eq!(inventory.packages.len(), 1);
    assert!(inventory.packages[0].usable);
    fs::write(&installed.executable, "changed size").unwrap();
    assert!(!store.inventory().unwrap().packages[0].usable);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_ne!(
            fs::metadata(&installed.executable).unwrap().permissions().mode() & 0o111,
            0
        );
    }
}
#[test]
fn failed_install_restores_previous_package_and_preserves_config_obstacle() {
    let temp = TempDir::new().unwrap();
    let (c, zip) = fixture_package(temp.path(), b"old engine", None);
    let store = ResourceStore::new(temp.path().join("resources"));
    let first = store
        .install_package(&c, "linux-cpu", &zip, ResourceSource::Download, None, &cancelled(false))
        .unwrap();
    let receipt = fs::read(first.directory.join("resource.json")).unwrap();
    fs::rename(store.root().join("configs"), store.root().join("saved-configs")).unwrap();
    fs::write(store.root().join("configs"), "keep me").unwrap();
    let (new_catalog, zip) = fixture_package(temp.path(), b"replacement engine", None);
    assert!(store
        .install_package(
            &new_catalog,
            "linux-cpu",
            &zip,
            ResourceSource::Import,
            None,
            &cancelled(false)
        )
        .is_err());
    assert_eq!(fs::read(&first.executable).unwrap(), b"old engine");
    assert_eq!(fs::read(first.directory.join("resource.json")).unwrap(), receipt);
    assert_eq!(fs::read_to_string(store.root().join("configs")).unwrap(), "keep me");
}
/// A config file location that holds a folder or a link (even one to a regular file) is no
/// config: the install fails naming the location, the folder, the link and its target stay as
/// they are, and the package is not installed. A regular file there is the user's config, kept.
#[test]
fn a_config_location_that_is_not_a_regular_file_fails_the_install_and_stays() {
    let temp = TempDir::new().unwrap();
    let (c, zip) = fixture_package(temp.path(), b"engine one", None);
    let store = ResourceStore::new(temp.path().join("resources"));
    let install = || store.install_package(&c, "linux-cpu", &zip, ResourceSource::Download, None, &cancelled(false));
    let named = |error: ResourceError| {
        let text = error.to_string();
        assert!(text.contains(&store.gtp_config().display().to_string()), "{text}");
    };
    fs::create_dir_all(store.gtp_config().join("mine")).unwrap();
    named(install().unwrap_err());
    assert!(store.gtp_config().join("mine").is_dir());
    assert!(!store.analysis_config().exists());
    assert!(store.inventory().unwrap().packages.is_empty());

    #[cfg(unix)]
    {
        fs::remove_dir_all(store.gtp_config()).unwrap();
        let elsewhere = temp.path().join("elsewhere.cfg");
        fs::write(&elsewhere, "numSearchThreads = 2\n").unwrap();
        std::os::unix::fs::symlink(&elsewhere, store.gtp_config()).unwrap();
        named(install().unwrap_err());
        assert!(fs::symlink_metadata(store.gtp_config()).unwrap().file_type().is_symlink());
        assert_eq!(fs::read_link(store.gtp_config()).unwrap(), elsewhere);
        assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "numSearchThreads = 2\n");
        assert!(!store.analysis_config().exists());
        assert!(store.inventory().unwrap().packages.is_empty());
        fs::remove_file(store.gtp_config()).unwrap();
    }

    #[cfg(not(unix))]
    fs::remove_dir_all(store.gtp_config()).unwrap();
    fs::write(store.gtp_config(), "user edits\n").unwrap();
    install().unwrap();
    assert_eq!(fs::read_to_string(store.gtp_config()).unwrap(), "user edits\n");
    assert_eq!(store.inventory().unwrap().packages.len(), 1);
}
/// A folder that appears at a config file's location after the install looked there, before it
/// puts the file in place, fails the install the same way. The package's large analysis config
/// gives the folder time to appear while it is copied.
#[test]
fn a_folder_appearing_at_a_config_location_during_the_install_fails_it() {
    use std::sync::Arc;
    let large = vec![b'#'; 32 << 20];
    for _ in 0..5 {
        let temp = TempDir::new().unwrap();
        let zip = temp.path().join("engine.zip");
        archive(
            &zip,
            &[("katago", b"engine one"), ("default_gtp.cfg", b"numSearchThreads = 8\n"), ("analysis_example.cfg", &large)],
        );
        let mut c = catalog();
        let asset = c.assets.get_mut("linux-cpu").unwrap();
        asset.sha256 = sha256_file(&zip).unwrap();
        asset.size_bytes = fs::metadata(&zip).unwrap().len();
        asset.executable_sha256 = digest(b"engine one");
        asset.executable_size_bytes = 10;
        let store = ResourceStore::new(temp.path().join("resources"));
        let ended = Arc::new(AtomicBool::new(false));
        // Once the gtp config is staged, the folder takes its place: true when it got there first.
        let watcher = {
            let (root, gtp, ended) = (store.root().to_path_buf(), store.gtp_config(), ended.clone());
            std::thread::spawn(move || {
                while !ended.load(Ordering::Acquire) {
                    let staged = fs::read_dir(&root).into_iter().flatten().flatten().any(|e| {
                        e.file_name().to_string_lossy().starts_with("configs.installing-") && e.path().join("gtp.cfg").exists()
                    });
                    if staged {
                        fs::create_dir_all(gtp.parent().unwrap()).unwrap();
                        return fs::create_dir(&gtp).is_ok();
                    }
                    std::thread::yield_now();
                }
                false
            })
        };
        let result = store.install_package(&c, "linux-cpu", &zip, ResourceSource::Download, None, &cancelled(false));
        ended.store(true, Ordering::Release);
        if !watcher.join().unwrap() {
            continue;
        }
        let error = result.unwrap_err().to_string();
        assert!(error.contains(&store.gtp_config().display().to_string()), "{error}");
        assert!(store.gtp_config().is_dir());
        assert_eq!(fs::read_dir(store.gtp_config()).unwrap().count(), 0);
        assert!(!store.analysis_config().exists());
        assert!(store.inventory().unwrap().packages.is_empty());
        return;
    }
    panic!("the folder never appeared between the install's look and its commit");
}
/// A folder that comes and goes at a config file's location while the install puts the file in
/// place: the install may fail (the folder was there) or succeed, but it never succeeds without
/// the config as a regular file, even when the folder that made the place taken is gone when the
/// install looks again.
#[test]
fn an_install_that_succeeds_has_both_configs_even_when_an_obstacle_comes_and_goes() {
    use std::sync::Arc;
    let large = vec![b'#'; 4 << 20];
    let temp = TempDir::new().unwrap();
    let zip = temp.path().join("engine.zip");
    archive(
        &zip,
        &[("katago", b"engine one"), ("default_gtp.cfg", b"numSearchThreads = 8\n"), ("analysis_example.cfg", &large)],
    );
    let mut c = catalog();
    let asset = c.assets.get_mut("linux-cpu").unwrap();
    asset.sha256 = sha256_file(&zip).unwrap();
    asset.size_bytes = fs::metadata(&zip).unwrap().len();
    asset.executable_sha256 = digest(b"engine one");
    asset.executable_size_bytes = 10;
    let mut outcomes = (0, 0);
    for round in 0..60 {
        let store = ResourceStore::new(temp.path().join(format!("resources-{round}")));
        let ended = Arc::new(AtomicBool::new(false));
        // Once the gtp config is staged, a folder keeps appearing at its place and going again.
        let watcher = {
            let (root, gtp, ended) = (store.root().to_path_buf(), store.gtp_config(), ended.clone());
            std::thread::spawn(move || {
                while !ended.load(Ordering::Acquire) {
                    let staged = fs::read_dir(&root).into_iter().flatten().flatten().any(|e| {
                        e.file_name().to_string_lossy().starts_with("configs.installing-") && e.path().join("gtp.cfg").exists()
                    });
                    if staged {
                        fs::create_dir_all(gtp.parent().unwrap()).unwrap();
                        while !ended.load(Ordering::Acquire) {
                            let _ = fs::create_dir(&gtp);
                            let _ = fs::remove_dir(&gtp);
                        }
                        return;
                    }
                    std::thread::yield_now();
                }
            })
        };
        let result = store.install_package(&c, "linux-cpu", &zip, ResourceSource::Download, None, &cancelled(false));
        ended.store(true, Ordering::Release);
        watcher.join().unwrap();
        match result {
            Ok(_) => {
                outcomes.0 += 1;
                for config in [store.gtp_config(), store.analysis_config()] {
                    assert!(
                        fs::symlink_metadata(&config).is_ok_and(|m| m.file_type().is_file()),
                        "round {round}: installed without {}",
                        config.display()
                    );
                }
                assert_eq!(fs::read_to_string(store.gtp_config()).unwrap(), "numSearchThreads = 8\n");
                assert_eq!(store.inventory().unwrap().packages.len(), 1);
            }
            Err(_) => {
                outcomes.1 += 1;
                assert!(store.inventory().unwrap().packages.is_empty(), "round {round}");
            }
        }
    }
    println!("installed {}, failed {}", outcomes.0, outcomes.1);
}
#[test]
fn package_checksums_zip_slip_and_unknown_offline_import_leave_install_unchanged() {
    let temp = TempDir::new().unwrap();
    let (c, zip) = fixture_package(temp.path(), b"old engine", None);
    let store = ResourceStore::new(temp.path().join("resources"));
    let first = store
        .import_package(&c, "linux-x64", &zip, None, &cancelled(false))
        .unwrap();
    assert_eq!(first.receipt.source, ResourceSource::Import);
    let (bad, zip) = fixture_package(temp.path(), b"new engine", Some(("../../escaped.txt", b"escape")));
    assert!(store
        .install_package(&bad, "linux-cpu", &zip, ResourceSource::Import, None, &cancelled(false))
        .is_err());
    assert!(!temp.path().join("escaped.txt").exists());
    assert_eq!(fs::read(&first.executable).unwrap(), b"old engine");
    let (mut wrong, zip) = fixture_package(temp.path(), b"new engine", None);
    wrong.assets.get_mut("linux-cpu").unwrap().executable_sha256 = "0".repeat(64);
    assert!(store
        .install_package(
            &wrong,
            "linux-cpu",
            &zip,
            ResourceSource::Download,
            None,
            &cancelled(false)
        )
        .is_err());
    fs::write(&zip, "not a trusted archive").unwrap();
    let error = store
        .import_package(&c, "linux-x64", &zip, None, &cancelled(false))
        .unwrap_err();
    assert!(matches!(error, ResourceError::ImportMismatch));
    assert!(error.to_string().contains("nothing changed"));
    assert_eq!(fs::read(&first.executable).unwrap(), b"old engine");
}
#[test]
fn weight_import_identifies_header_uniquely_and_inventory_uses_recorded_digest() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("renamed.bin.gz");
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all(b"kata1-tf3-b11c768-s12002M-d6304M\n16\n19\n19\nrest")
        .unwrap();
    let data = encoder.finish().unwrap();
    fs::write(&source, &data).unwrap();
    let mut c = catalog();
    let model = c.models.get_mut("b11-flagship").unwrap();
    model.size_bytes = data.len() as u64;
    model.sha256 = digest(&data);
    let store = ResourceStore::new(temp.path().join("resources"));
    let first = store.import_weight(&c, &source, &cancelled(false)).unwrap();
    let second = store.import_weight(&c, &source, &cancelled(false)).unwrap();
    assert_eq!(first.model_name.as_deref(), Some("kata1-tf3-b11c768-s12002M-d6304M"));
    assert_eq!(first.catalog_model_id.as_deref(), Some("b11-flagship"));
    assert_ne!(first.path, second.path);
    assert_eq!(second.path.file_name().unwrap(), "renamed-1.bin.gz");
    assert_eq!(store.inventory().unwrap().weights.len(), 2);
    fs::write(&first.path, b"changed").unwrap();
    assert_eq!(
        store
            .inventory()
            .unwrap()
            .weights
            .iter()
            .find(|w| w.path == first.path)
            .unwrap()
            .sha256,
        None
    );
    assert!(!weight_compatibility(first.model_name.as_ref().unwrap(), Some("1.16.4")).compatible);
    assert!(weight_compatibility(first.model_name.as_ref().unwrap(), Some("1.17.0")).compatible);
    // A running KataGo reports its GTP identity as `<version>+<model>`.
    assert!(weight_compatibility(first.model_name.as_ref().unwrap(), Some("1.18.2+b10c384h6nbttflrs")).compatible);
    assert!(!weight_compatibility(first.model_name.as_ref().unwrap(), Some("1.16.4+b18c384nbt")).compatible);
    assert!(!weight_compatibility(first.model_name.as_ref().unwrap(), None).compatible);
    assert!(weight_compatibility("kata1-b18c384-s123-d456", None).compatible);
    // Java B11ModelNotice.isB11: official catalog name or header only.
    assert!(is_b11_model("kata1-tf3-b11c768-s12002M-d6304M.bin.gz"));
    assert!(is_b11_model("b11c768h12nbt3tflrs-s12002M"));
    assert!(!is_b11_model("my-b11-weights.bin.gz"));
    assert!(!is_b11_model("kata1-b18c384nbt-s9996604416-d4316597426.bin.gz"));
    assert_eq!(
        parse_weight_header(b"renamed\n16\n19\n19\nrest"),
        Some("renamed".into())
    );
    assert_eq!(parse_weight_header(b"garbage"), None);
    assert_eq!(parse_weight_header(b"net 0 19 19 \n"), None);
}
#[test]
fn weight_import_takes_onnx_by_extension_only() {
    let temp = TempDir::new().unwrap();
    let c = catalog();
    let store = ResourceStore::new(temp.path().join("resources"));
    // Not a gzip file and no KataGo header: only the name decides.
    let source = temp.path().join("gomoku 15x15.onnx");
    fs::write(&source, b"onnx bytes").unwrap();
    let first = store.import_weight(&c, &source, &cancelled(false)).unwrap();
    let second = store.import_weight(&c, &source, &cancelled(false)).unwrap();
    assert_eq!(first.path, store.weights_dir().join("gomoku 15x15.onnx"));
    assert_eq!(second.path, store.weights_dir().join("gomoku 15x15-1.onnx"));
    assert_eq!(fs::read(&second.path).unwrap(), b"onnx bytes");
    assert_eq!(first.model_name, None);
    let listed: Vec<PathBuf> = store.inventory().unwrap().weights.into_iter().map(|w| w.path).collect();
    assert_eq!(listed.len(), 2);
    assert!(listed.contains(&first.path) && listed.contains(&second.path));
    for name in ["model.onnx.gz", "model.zip", "model.onnx.bak", "model.bin", "model"] {
        let rejected = temp.path().join(name);
        fs::write(&rejected, b"bytes").unwrap();
        assert!(
            matches!(store.import_weight(&c, &rejected, &cancelled(false)), Err(ResourceError::UnsupportedWeight)),
            "{name}"
        );
    }
    assert_eq!(store.inventory().unwrap().weights.len(), 2, "a refused file is not copied");
    // HumanSL models stay KataGo weights.
    let human = c.model("humansl-b18c384nbt-v0").unwrap();
    assert!(matches!(
        store.import_human_sl_model(human, &source, &cancelled(false)),
        Err(ResourceError::Invalid(key)) if key == "AutoSetup.importHumanSlModelInvalid"
    ));
}
/// A HumanSL model of the user's own comes in with its bytes; importing it again keeps the first.
#[test]
fn a_human_sl_model_of_ones_own_is_imported_beside_earlier_ones() {
    let temp = TempDir::new().unwrap();
    let c = catalog();
    let store = ResourceStore::new(temp.path().join("resources"));
    let source = temp.path().join("my human.bin.gz");
    let bytes: Vec<u8> = (0..1_200_000u32).map(|i| (i % 251) as u8).collect();
    fs::write(&source, &bytes).unwrap();
    let human = c.model("humansl-b18c384nbt-v0").unwrap();
    let first = store.import_human_sl_model(human, &source, &cancelled(false)).unwrap();
    let second = store.import_human_sl_model(human, &source, &cancelled(false)).unwrap();
    assert_ne!(first, second);
    for path in [&first, &second] {
        assert!(path.starts_with(store.human_sl_models_dir()), "{path:?}");
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}
/// Where hard links cannot be made (exFAT, FAT; here the config folder on another file system
/// than its staging), installing a package still creates the missing default configs, copied,
/// and keeps the user's.
#[cfg(target_os = "linux")]
#[test]
fn without_hard_links_a_package_install_still_creates_the_missing_configs() {
    use std::os::unix::fs::MetadataExt;
    let temp = TempDir::new().unwrap();
    let device = |p: &Path| fs::metadata(p).unwrap().dev();
    let elsewhere = [Path::new("/dev/shm"), Path::new(env!("CARGO_TARGET_TMPDIR"))]
        .into_iter()
        .find(|p| p.is_dir() && device(p) != device(temp.path()))
        .expect("a file system other than the temporary folder's");
    let other = tempfile::tempdir_in(elsewhere).unwrap();
    let (c, zip) = fixture_package(temp.path(), b"engine one", None);
    let store = ResourceStore::new(temp.path().join("resources"));
    fs::create_dir_all(store.root()).unwrap();
    std::os::unix::fs::symlink(other.path(), store.root().join("configs")).unwrap();
    fs::write(store.gtp_config(), "user edits\n").unwrap();
    let installed = store
        .install_package(&c, "linux-cpu", &zip, ResourceSource::Download, None, &cancelled(false))
        .unwrap();
    assert_eq!(fs::read(&installed.executable).unwrap(), b"engine one");
    assert_eq!(fs::read_to_string(store.gtp_config()).unwrap(), "user edits\n");
    assert_eq!(
        fs::read_to_string(store.analysis_config()).unwrap(),
        "numAnalysisThreads = 2\nnumSearchThreadsPerAnalysisThread = 16\n"
    );
    let left: Vec<_> = fs::read_dir(store.root()).unwrap().map(|e| e.unwrap().file_name()).filter(|n| n.to_string_lossy().contains("installing")).collect();
    assert!(left.is_empty(), "{left:?}");
}
#[test]
fn official_strongest_and_html_table_preserve_integrity_and_metadata() {
    let name = "kata1-tf3-b11c768-s12002M-d6304M";
    let json = serde_json::json!({"name": name, "model_file": format!("{OFFICIAL_MODEL_PREFIX}{name}.bin.gz"), "model_file_sha256": "a".repeat(64), "model_file_bytes": 262017809, "created_at": "2026-09-25T00:00:00Z"});
    let weight = parse_official_strongest(&json.to_string()).unwrap();
    assert!(weight.transformer);
    assert!(weight.recommended);
    assert_eq!(weight.size_bytes, Some(262017809));
    assert_eq!(weight.published_at, "2026-09-25");
    let mut bad = json.clone();
    bad["model_file"] = "https://evil.example/model.bin.gz".into();
    assert!(parse_official_strongest(&bad.to_string()).is_err());
    // A date written in other digits (Arabic-Indic, full-width) is no creation date.
    for date in ["٢٠٢٦-٠٩-٢٥T00:00:00Z", "２０２６-０９-２５T00:00:00Z", "2026-9-25"] {
        let mut bad = json.clone();
        bad["created_at"] = date.into();
        assert!(parse_official_strongest(&bad.to_string()).is_err(), "{date}");
    }
    let mut bad = json;
    bad["model_file_sha256"] = "bad".into();
    assert!(parse_official_strongest(&bad.to_string()).is_err());
    let html = format!(
        r#"Strongest confidently-rated network:</span><a href="{OFFICIAL_MODEL_PREFIX}{name}.bin.gz">{name}</a><table class="table mt-3"><tr><th>Name</th></tr><tr><td>{name}</td><td>2026-09-25</td><td>+1234 &plusmn; 5</td><td><a href="{OFFICIAL_MODEL_PREFIX}{name}.bin.gz">download</a></td></tr><tr><td>{name}</td><td>duplicate</td><td>0</td><td><a href="/duplicate">x</a></td></tr></table>"#
    );
    let rows = parse_official_weight_table(&html).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].recommended);
    assert_eq!(rows[0].elo, "+1234 ± 5");
    assert_eq!(rows[0].sha256, None);
    assert_eq!(rows[0].size_bytes, None);
    assert!(parse_official_weight_table("maintenance page").is_err());
}
#[test]
fn the_online_weight_list_keeps_only_https_links_to_katagotraining_with_plain_file_names() {
    const MEDIA: &str = "https://media.katagotraining.org/uploaded/networks/models/";
    // Java `KataGoWeightFileTest.onlyHttpsLinksToTheTrainingSiteWithPlainNamesAreTrusted`, as rows.
    let links = [
        (
            "kept-media",
            format!("{MEDIA}kata1/kata1-b28c512nbt-s1-d1.bin.gz"),
            true,
        ),
        (
            "kept-site",
            "https://katagotraining.org/m/g170e.txt.gz".to_string(),
            true,
        ),
        ("kept-relative", "/m/kata1-relative.bin.gz".to_string(), true),
        (
            "plain-http",
            "http://media.katagotraining.org/a.bin.gz".to_string(),
            false,
        ),
        ("other-host", "https://example.com/a.bin.gz".to_string(), false),
        (
            "lookalike",
            "https://katagotraining.org.example.com/a.bin.gz".to_string(),
            false,
        ),
        ("suffix", "https://evilkatagotraining.org/a.bin.gz".to_string(), false),
        ("protocol-relative", "//example.com/a.bin.gz".to_string(), false),
        ("escaped-backslash", format!("{MEDIA}..%5C..%5Cevil.bin.gz"), false),
        ("raw-backslash", format!("{MEDIA}a\\..\\evil.bin.gz"), false),
        ("parent", format!("{MEDIA}kata1/.."), false),
        (
            "parent-backslash",
            format!("{MEDIA}..\\kata1-b28c512nbt-s1-d1.bin.gz"),
            false,
        ),
        ("not-a-weight", format!("{MEDIA}kata1/installer.exe"), false),
        ("no-file", format!("{MEDIA}kata1/"), false),
        ("not-a-url", "not a url.bin.gz".to_string(), false),
    ];
    let rows: String = links
        .iter()
        .map(|(name, href, _)| {
            format!(r#"<tr><td>{name}</td><td>2026-09-25</td><td>0</td><td><a href="{href}">download</a></td></tr>"#)
        })
        .collect();
    // A refused row does not hide a later trusted row of the same name (Java checks the link first).
    let html = format!(
        r#"<table class="table mt-3"><tr><th>Name</th></tr>{rows}<tr><td>plain-http</td><td>2026-09-26</td><td>0</td><td><a href="{MEDIA}kata1/plain-http.bin.gz">download</a></td></tr></table>"#
    );
    let kept: Vec<(String, String)> = parse_official_weight_table(&html)
        .unwrap()
        .into_iter()
        .map(|w| (w.name, w.download_url))
        .collect();
    let mut expected: Vec<(String, String)> = links
        .iter()
        .filter(|(.., trusted)| *trusted)
        .map(|(name, href, _)| {
            (
                name.to_string(),
                href.replace("/m/kata1-relative", "https://katagotraining.org/m/kata1-relative"),
            )
        })
        .collect();
    expected.push(("plain-http".into(), format!("{MEDIA}kata1/plain-http.bin.gz")));
    assert_eq!(kept, expected);
}
#[test]
fn verification_classifies_java_markers_and_uses_exact_probe_arguments() {
    let valid = classify_version(Ok(success("KataGo v1.18.2\nCUDA")), false);
    assert_eq!(valid.status, ValidationStatus::Valid);
    assert_eq!(valid.version.as_deref(), Some("1.18.2"));
    assert_eq!(parse_katago_version("KataGo v1.17"), Some("1.17.0".into()));
    for (message, expected) in [
        ("error=193", ValidationStatus::WrongArchitecture),
        ("bad cpu type", ValidationStatus::WrongArchitecture),
        ("exec format error", ValidationStatus::WrongArchitecture),
        ("not a valid Win32 application", ValidationStatus::WrongArchitecture),
        ("error=126", ValidationStatus::MissingDependency),
        ("missing CUDNN DLL", ValidationStatus::MissingDependency),
        ("error loading shared libraries", ValidationStatus::MissingDependency),
        ("library not loaded", ValidationStatus::MissingDependency),
        (
            "No suitable fusermount binary found; Cannot mount AppImage",
            ValidationStatus::MissingDependency,
        ),
        ("crashed", ValidationStatus::StartFailed),
    ] {
        let output = ProbeOutput {
            exit_code: Some(1),
            stderr: message.into(),
            ..Default::default()
        };
        assert_eq!(classify_version(Ok(output), false).status, expected);
    }
    assert_eq!(
        classify_version(
            Ok(ProbeOutput {
                timed_out: true,
                ..Default::default()
            }),
            false
        )
        .status,
        ValidationStatus::TimedOut
    );
    let p = FixtureProbe::default();
    assert_eq!(
        verify_engine(&p, Path::new("engine"), true, true).unwrap().status,
        ValidationStatus::Active
    );
    assert!(p.calls.borrow().is_empty());
    verify_engine(&p, Path::new("engine"), true, false).unwrap();
    assert_eq!(p.calls.borrow()[0].2, Duration::from_secs(20));
    let args = cuda_probe_args(Path::new("gtp.cfg"), Path::new("weight.bin.gz"));
    assert_eq!(args.join(" "), "benchmark -config gtp.cfg -model weight.bin.gz -t 1 -n 1 -v 2 -time 1 -no-server-thread-test -no-half-batch-size-test -override-config numSearchThreads=1,logToStderr=false,logAllGTPCommunication=false,logSearchInfo=false");
    let result = verify_cuda(
        &p,
        Path::new("engine"),
        Path::new("gtp.cfg"),
        Path::new("weight.bin.gz"),
    );
    assert!(!result.passed);
    assert_eq!(p.calls.borrow().last().unwrap().2, Duration::from_secs(300));
}
#[test]
fn a_windows_loader_failure_reads_as_a_missing_dependency_and_is_not_repeated() {
    // The status a process the loader could not start ends with, once the system's error box is
    // closed; it prints nothing.
    let exit = |status: u32| -> io::Result<ProbeOutput> {
        Ok(ProbeOutput {
            exit_code: Some(status as i32),
            ..Default::default()
        })
    };
    let p = ScriptedProbe::new(vec![exit(0xC000_0135), exit(0)]);
    assert_eq!(
        verify_engine(&p, Path::new("katago.exe"), true, false).unwrap().status,
        ValidationStatus::MissingDependency
    );
    assert_eq!(p.calls.borrow().len(), 1, "a recognised cause is not run again");
    for (status, expected) in [
        (0xC000_0139, ValidationStatus::MissingDependency),
        (0xC000_007B, ValidationStatus::WrongArchitecture),
        (0xC000_0005, ValidationStatus::StartFailed),
    ] {
        assert_eq!(classify_version(exit(status), false).status, expected, "{status:#x}");
    }
}
/// Answers each `run` with the next scripted result, recording the budget it was given.
struct ScriptedProbe {
    replies: RefCell<VecDeque<io::Result<ProbeOutput>>>,
    calls: RefCell<Vec<Duration>>,
}
impl ScriptedProbe {
    fn new(replies: Vec<io::Result<ProbeOutput>>) -> Self {
        Self {
            replies: RefCell::new(replies.into()),
            calls: RefCell::new(Vec::new()),
        }
    }
}
impl Probe for ScriptedProbe {
    fn run(&self, _: &str, _: &[String], timeout: Duration) -> io::Result<ProbeOutput> {
        self.calls.borrow_mut().push(timeout);
        self.replies.borrow_mut().pop_front().expect("unexpected run")
    }
    fn read_file(&self, _: &Path) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::NotFound.into())
    }
    fn list_dir(&self, _: &Path) -> io::Result<Vec<PathBuf>> {
        Err(io::ErrorKind::NotFound.into())
    }
    fn env_var(&self, _: &str) -> Option<String> {
        None
    }
}
fn timed_out() -> io::Result<ProbeOutput> {
    Ok(ProbeOutput {
        timed_out: true,
        ..Default::default()
    })
}
/// A newly installed KataGo can spend its first run in the system's first-launch check (about
/// 6–8 s on macOS) or fail to start once; the check answers from a second run, as Java's
/// `validateEngineWithActiveSession` does for a start failure.
#[test]
fn a_version_check_that_times_out_or_fails_to_start_is_answered_by_one_more_run() {
    let banner = || Ok(success("KataGo v1.18.2\nUsing Metal backend"));
    let p = ScriptedProbe::new(vec![timed_out(), banner()]);
    let v = verify_engine(&p, Path::new("katago"), false, false).unwrap();
    assert_eq!((v.status, v.version.as_deref()), (ValidationStatus::Valid, Some("1.18.2")));
    assert_eq!(*p.calls.borrow(), [Duration::from_secs(8); 2]);

    let p = ScriptedProbe::new(vec![Err(io::ErrorKind::PermissionDenied.into()), banner()]);
    assert_eq!(verify_engine(&p, Path::new("katago"), true, false).unwrap().status, ValidationStatus::Valid);
    assert_eq!(*p.calls.borrow(), [Duration::from_secs(20); 2]);

    // Only one more run: an engine that never answers is reported after the second.
    let p = ScriptedProbe::new(vec![timed_out(), timed_out()]);
    assert_eq!(verify_engine(&p, Path::new("katago"), false, false).unwrap().status, ValidationStatus::TimedOut);
    assert_eq!(p.calls.borrow().len(), 2);

    // A check stopped before the second run keeps the first run's answer.
    let p = ScriptedProbe::new(vec![timed_out(), Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"))]);
    assert_eq!(verify_engine(&p, Path::new("katago"), false, false).unwrap().status, ValidationStatus::TimedOut);

    // Answers that another run would not change, and a cancelled check, are not repeated.
    let missing = ProbeOutput {
        exit_code: Some(1),
        stderr: "error while loading shared libraries: libzip.so.5".into(),
        ..Default::default()
    };
    for reply in [banner(), Ok(missing)] {
        let p = ScriptedProbe::new(vec![reply]);
        verify_engine(&p, Path::new("katago"), false, false).unwrap();
        assert_eq!(p.calls.borrow().len(), 1);
    }
    let p = ScriptedProbe::new(vec![Err(io::ErrorKind::Interrupted.into())]);
    assert_eq!(verify_engine(&p, Path::new("katago"), false, false).unwrap_err().kind(), io::ErrorKind::Interrupted);
    assert_eq!(p.calls.borrow().len(), 1);
}
#[test]
fn managed_setup_plan_roundtrips_paths_and_updates_only_setup_targets() {
    let temp = TempDir::new().unwrap();
    let choice = SetupChoice {
        asset_id: "windows-openvino".into(),
        executable: PathBuf::from("C:\\engine folder\\katago.exe"),
        weight: PathBuf::from("C:\\weights\\model.bin.gz"),
        config: PathBuf::from("C:\\config folder\\gtp.cfg"),
        model_display_name: "Transformer 11B".into(),
        model_name: Some("kata1-tf3-b11c768-s12002M-d6304M".into()),
        engine_version: Some("1.18.2".into()),
        experimental_backend: Some(ExperimentalBackend::OpenVinoNpu),
        update_profile_id: None,
        scope: SetupScope::Engine,
        set_as_default: true,
        switch_now: true,
    };
    let plan = plan_setup(&[], &choice, temp.path()).unwrap();
    assert!(is_managed(&plan.profile));
    assert!(plan.profile.thread_policy.as_ref().unwrap().initial_setup);
    assert_eq!(plan.profile.name, "KataGo (Transformer 11B)");
    let command = split_command(&plan.profile.command);
    assert_eq!(command[0], choice.executable.to_string_lossy());
    assert_eq!(command[3], choice.weight.to_string_lossy());
    assert_eq!(command[5], choice.config.to_string_lossy());
    assert!(command[7].contains("onnxOpenVINODeviceType=NPU"));
    let mut choice = choice;
    choice.update_profile_id = Some(plan.profile.id.clone());
    choice.engine_version = Some("1.16.4".into());
    assert_eq!(
        plan_setup(std::slice::from_ref(&plan.profile), &choice, temp.path()).unwrap_err(),
        SetupRefusal::NeedsKataGo117
    );
    choice.engine_version = None;
    // 使用此配置… runs the chosen engine, which has not been checked; 使用此权重 keeps the profile's
    // program, whose version is not known.
    assert_eq!(
        plan_setup(std::slice::from_ref(&plan.profile), &choice, temp.path()).unwrap_err(),
        SetupRefusal::EngineUnchecked
    );
    choice.scope = SetupScope::Weight;
    assert_eq!(
        plan_setup(std::slice::from_ref(&plan.profile), &choice, temp.path()).unwrap_err(),
        SetupRefusal::VersionUnknown
    );
    choice.scope = SetupScope::Engine;
    choice.engine_version = Some("1.18.2".into());
    assert_eq!(
        plan_setup(std::slice::from_ref(&plan.profile), &choice, temp.path())
            .unwrap()
            .profile
            .id,
        plan.profile.id
    );
    // Ownership is the marker's asset: a package setup regenerates an edited managed command.
    let mut edited = plan.profile.clone();
    edited.command.push_str(" -custom");
    assert!(!is_managed(&edited));
    let regenerated = plan_setup(std::slice::from_ref(&edited), &choice, temp.path()).unwrap();
    assert_eq!(regenerated.profile.command, plan.profile.command);
    assert_eq!(regenerated.previous_command.as_deref(), Some(edited.command.as_str()));
    assert!(is_managed(&regenerated.profile));
    let manual = EngineProfile {
        id: "manual".into(),
        command: "custom engine".into(),
        ..Default::default()
    };
    choice.update_profile_id = Some("manual".into());
    assert_eq!(plan_setup(&[manual], &choice, temp.path()).unwrap_err(), SetupRefusal::NotATarget);
}
/// Java `NvidiaRuntimePins` at the reference commit: key, version and SHA-256.
const JAVA_NVIDIA_PINS: [(&str, &str, &str); 5] = [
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
/// A redistrib manifest listing one package (cuDNN nests its archive under `cuda12`).
fn nvidia_manifest(key: &str, version: &str, sha256: &str) -> String {
    let archive = serde_json::json!({"relative_path": format!("{key}/windows-x86_64/{key}-archive.zip"), "sha256": sha256, "size": "12345"});
    let platform = if key == "cudnn" {
        serde_json::json!({ "cuda12": archive })
    } else {
        archive
    };
    serde_json::json!({ key: { "version": version, "windows-x86_64": platform } }).to_string()
}
#[test]
fn nvidia_manifests_must_name_the_built_in_versions_and_digests() {
    for (key, version, sha256) in JAVA_NVIDIA_PINS {
        let manifest_url = if key == "cudnn" {
            CUDNN_MANIFEST_URL
        } else {
            CUDA_MANIFEST_URL
        };
        let spec = parse_runtime_manifest(
            &nvidia_manifest(key, version, &sha256.to_uppercase()),
            manifest_url,
            key,
        )
        .unwrap();
        assert_eq!(
            (spec.version.as_str(), spec.sha256.as_str(), spec.size),
            (version, sha256, 12345)
        );
        assert!(
            spec.url.starts_with("https://developer.download.nvidia.com/compute/"),
            "{}",
            spec.url
        );
        // NVIDIA's live metadata naming another version or digest is not trusted.
        for (other_version, other_sha256) in [
            (format!("{version}.1"), sha256.to_string()),
            (version.to_string(), "0".repeat(64)),
        ] {
            let refused =
                parse_runtime_manifest(&nvidia_manifest(key, &other_version, &other_sha256), manifest_url, key)
                    .unwrap_err()
                    .to_string();
            assert!(
                refused.contains(&format!("expected version {version} and SHA-256 {sha256}")),
                "{refused}"
            );
        }
    }
    assert!(parse_runtime_manifest(
        &nvidia_manifest("libcufft", "1", &"0".repeat(64)),
        CUDA_MANIFEST_URL,
        "libcufft"
    )
    .is_err());
    // KataGoRuntimeHelper's TensorRT archive.
    let tensorrt = tensorrt_package();
    assert_eq!(
        (tensorrt.version.as_str(), tensorrt.url.as_str(), tensorrt.sha256.as_str(), tensorrt.size),
        (
            "10.9.0.34",
            "https://developer.download.nvidia.com/compute/machine-learning/tensorrt/10.9.0/zip/TensorRT-10.9.0.34.Windows.win10.cuda-12.8.zip",
            "c2758eb60191f01a47b24f54700e5463f577ebe129cd18fe835d0aa9f1e1a16d",
            1_845_842_538
        )
    );
}
#[test]
fn runtime_manifests_pins_dll_filter_staged_install_and_cache_cleanup() {
    assert_eq!(runtime_component_keys("cuda").len(), 5);
    assert_eq!(runtime_component_keys("tensorrt").len(), 6);
    assert!(should_extract_runtime_dll("tensorrt", "nvinfer_10.dll"));
    assert!(!should_extract_runtime_dll("tensorrt", "unrelated.dll"));
    assert!(should_extract_runtime_dll("cuda_cudart", "cudart64_12.dll"));
    let temp = TempDir::new().unwrap();
    let zip = temp.path().join("runtime.zip");
    archive(
        &zip,
        &[
            ("pkg/bin/nvinfer_10.dll", b"runtime"),
            ("pkg/bin/unrelated.dll", b"skip"),
            ("pkg/LICENSE.txt", b"license"),
        ],
    );
    let package = RuntimePackage {
        key: "tensorrt".into(),
        version: "fixture".into(),
        url: TENSORRT_URL.into(),
        sha256: sha256_file(&zip).unwrap(),
        size: fs::metadata(&zip).unwrap().len(),
    };
    let store = ResourceStore::new(temp.path().join("resources"));
    fs::create_dir_all(store.runtime_downloads_dir()).unwrap();
    fs::write(store.runtime_downloads_dir().join("done.zip"), b"cache").unwrap();
    fs::write(store.runtime_downloads_dir().join("pending.zip.part"), b"part").unwrap();
    store
        .install_nvidia_runtime(&[(package.clone(), zip.clone())], &cancelled(false))
        .unwrap();
    assert_eq!(
        fs::read(store.runtime_dir().join("nvinfer_10.dll")).unwrap(),
        b"runtime"
    );
    assert!(!store.runtime_dir().join("unrelated.dll").exists());
    assert!(store.runtime_dir().join("licenses/tensorrt-LICENSE.txt").is_file());
    assert_eq!(store.runtime_cache_size().unwrap(), 9);
    let mut bad = package;
    bad.sha256 = "0".repeat(64);
    assert!(store.install_nvidia_runtime(&[(bad, zip)], &cancelled(false)).is_err());
    assert_eq!(
        fs::read(store.runtime_dir().join("nvinfer_10.dll")).unwrap(),
        b"runtime"
    );
    assert_eq!(store.clean_runtime_cache(false).unwrap(), 5);
    assert_eq!(store.runtime_cache_size().unwrap(), 4);
    assert_eq!(store.clean_runtime_cache(true).unwrap(), 4);
}

#[test]
fn header_limits_and_missing_facts_do_not_invent_identity_or_capacity() {
    let mut long_prefix = vec![b' '; 1024];
    long_prefix.extend_from_slice(b"net\n16\n19\n19\n");
    assert_eq!(parse_weight_header(&long_prefix), None);
    assert_eq!(
        parse_weight_header(format!("{}\n16\n19\n19\n", "x".repeat(257)).as_bytes()),
        None
    );
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("model.bin.gz");
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&long_prefix).unwrap();
    fs::write(&path, encoder.finish().unwrap()).unwrap();
    assert_eq!(read_weight_model_name(&path), None);
    let onnx = temp.path().join("model.onnx.gz");
    fs::copy(&path, &onnx).unwrap();
    assert_eq!(read_weight_model_name(&onnx), None);
    let p = FixtureProbe::default();
    let machine = detect_machine(&p, "linux", "x86_64");
    assert_eq!(machine.total_memory_bytes, None);
    assert_eq!(machine.cpu_name, None);
    assert_eq!(machine.nvidia_status, NvidiaQueryStatus::Failed);
    assert_eq!(machine.loader_libraries, None);
    let mut p = FixtureProbe::default();
    p.outputs.insert(
        "nvidia-smi --query-gpu=name,compute_cap,driver_version,memory.total --format=csv,noheader,nounits".into(),
        success(""),
    );
    assert_eq!(
        detect_machine(&p, "linux", "x86_64").nvidia_status,
        NvidiaQueryStatus::None
    );
}

#[test]
fn analysis_repair_uses_java_template_once_without_changing_gtp_config() {
    let temp = TempDir::new().unwrap();
    let store = ResourceStore::new(temp.path().join("resources"));
    assert!(store.repair_analysis_config().is_err());
    fs::create_dir_all(store.root().join("configs")).unwrap();
    fs::write(store.gtp_config(), "numSearchThreads = 999\n").unwrap();
    store.repair_analysis_config().unwrap();
    assert!(fs::read_to_string(store.analysis_config())
        .unwrap()
        .contains("numSearchThreadsPerAnalysisThread = 16"));
    assert_eq!(
        fs::read_to_string(store.gtp_config()).unwrap(),
        "numSearchThreads = 999\n"
    );
    fs::write(store.analysis_config(), "user analysis settings\n").unwrap();
    store.repair_analysis_config().unwrap();
    assert_eq!(
        fs::read_to_string(store.analysis_config()).unwrap(),
        "user analysis settings\n"
    );
}

#[test]
fn cross_platform_archive_escape_and_cancel_are_non_destructive() {
    let temp = TempDir::new().unwrap();
    let store = ResourceStore::new(temp.path().join("resources"));
    for name in ["../outside", "..\\outside", "/absolute", "C:\\absolute\\escape"] {
        let (catalog, zip) = fixture_package(temp.path(), b"engine", Some((name, b"escape")));
        assert!(
            store
                .install_package(
                    &catalog,
                    "linux-cpu",
                    &zip,
                    ResourceSource::Import,
                    None,
                    &cancelled(false)
                )
                .is_err(),
            "{name}"
        );
        assert!(store.inventory().unwrap().packages.is_empty());
    }
    let (catalog, zip) = fixture_package(temp.path(), b"engine", None);
    assert!(matches!(
        store.install_package(
            &catalog,
            "linux-cpu",
            &zip,
            ResourceSource::Import,
            None,
            &cancelled(true)
        ),
        Err(ResourceError::Cancelled)
    ));
    assert!(store.inventory().unwrap().packages.is_empty());
}

#[test]
fn cpu_features_control_optimized_package_selection() {
    let c = catalog();
    let mut f = facts("windows", None, "N/A");
    for (known, expected) in [
        (Some(true), "windows-cpu-avx2"),
        (Some(false), "windows-cpu"),
        (None, "windows-cpu"),
    ] {
        f.cpu_avx2_fma = known;
        let r = recommend(&f, &c);
        assert_eq!(recommended(&r), Some(expected));
        let optimized = r.packages.iter().find(|p| p.asset_id == "windows-cpu-avx2").unwrap();
        match known {
            Some(true) => assert!(optimized.reasons.contains(&RecommendationReason::CpuOptimized)),
            Some(false) => assert!(optimized
                .missing_dependencies
                .contains(&MissingDependency::CpuFeature("AVX2+FMA".into()))),
            None => assert!(optimized.reasons.contains(&RecommendationReason::CpuFeaturesUnknown)),
        }
    }
}

#[test]
fn linux_dependencies_versions_driver_and_fuse_match_each_asset() {
    let c = catalog();
    let mut f = facts("linux", Some("RTX 4070"), "580.88");
    f.fuse = Some(true);
    f.loader_libraries = Some(c.assets["linux-nvidia-cu128"].external_libraries.clone());
    f.library_versions = BTreeMap::from([
        ("libcublas.so.12".into(), "12.7.0".into()),
        ("libnvrtc.so.12".into(), "12.7.0".into()),
        ("libcudnn.so.9".into(), "9.8.0".into()),
    ]);
    let r = recommend(&f, &c);
    assert_eq!(recommended(&r), Some("linux-nvidia-cu121"));
    let cu128 = r.packages.iter().find(|p| p.asset_id == "linux-nvidia-cu128").unwrap();
    assert!(!cu128.eligible);
    assert!(cu128
        .missing_dependencies
        .contains(&MissingDependency::LinuxLibrary("libnvrtc.so.12 ≥ 12.8".into())));
    f.loader_libraries.as_mut().unwrap().retain(|s| s != "libnvrtc.so.12");
    let r = recommend(&f, &c);
    assert!(r
        .packages
        .iter()
        .find(|p| p.asset_id == "linux-nvidia-cu121")
        .unwrap()
        .missing_dependencies
        .contains(&MissingDependency::LinuxLibrary("libnvrtc.so.12".into())));
    f.loader_libraries = Some(c.assets["linux-nvidia-cu132"].external_libraries.clone());
    f.library_versions = BTreeMap::from([
        ("libcublas.so.13".into(), "13.2.0".into()),
        ("libnvrtc.so.13".into(), "13.2.0".into()),
        ("libcudnn.so.9".into(), "9.24.0".into()),
    ]);
    assert_eq!(recommended(&recommend(&f, &c)), Some("linux-nvidia-cu132"));
    f.nvidia_gpus[0].driver = Some("580.65.05".into());
    let r = recommend(&f, &c);
    assert!(r
        .packages
        .iter()
        .find(|p| p.asset_id == "linux-nvidia-cu132")
        .unwrap()
        .missing_dependencies
        .contains(&MissingDependency::MinimumDriver("580.65.06".into())));
    f.fuse = Some(false);
    let r = recommend(&f, &c);
    assert_eq!(recommended(&r), None);
    assert!(r
        .packages
        .iter()
        .all(|p| !p.eligible && p.missing_dependencies.contains(&MissingDependency::AppImageFuse)));
}

#[test]
fn machine_probe_reports_cpu_fuse_and_resolved_library_versions() {
    let mut p = FixtureProbe::default();
    p.outputs.insert("/sbin/ldconfig -p".into(), success("libcublas.so.12 (libc6,x86-64) => /lib/nvidia/libcublas.so.12\nlibcudnn.so.9 (libc6,x86-64) => /lib/nvidia/libcudnn.so.9\nlibssl.so.3 (libc6,x86-64) => /unrelated/libssl.so.3"));
    p.links
        .insert("/lib/nvidia/libcublas.so.12".into(), "libcublas.so.12.8.4.1".into());
    p.links
        .insert("/lib/nvidia/libcudnn.so.9".into(), "libcudnn.so.9.8.0".into());
    p.dirs.insert("/dev".into(), vec!["/dev/fuse".into()]);
    p.env.insert("PATH".into(), "/bin:/usr/bin".into());
    p.dirs.insert("/usr/bin".into(), vec!["/usr/bin/fusermount3".into()]);
    let f = detect_machine(&p, "linux", "x86_64");
    assert_eq!(f.cpu_avx2_fma, Some(true));
    assert_eq!(f.fuse, Some(true));
    assert_eq!(f.library_versions["libcublas.so.12"], "12.8.4.1");
    assert_eq!(f.library_versions["libcudnn.so.9"], "9.8.0");
    p.dirs.insert("/dev".into(), Vec::new());
    assert_eq!(detect_machine(&p, "linux", "x86_64").fuse, Some(false));
    assert_eq!(detect_machine(&p, "linux", "aarch64").cpu_avx2_fma, None);
}

#[test]
fn library_versions_follow_the_loader_selected_file_not_the_newest_neighbour() {
    let mut p = FixtureProbe::default();
    // The loader cache lists the CUDA 12.1 toolkit first; a newer 12.8 copy is only a fallback.
    // In the cuDNN directory, the soname link selects 9.7.0 while a stray 9.8.0 file remains.
    p.outputs.insert(
        "/sbin/ldconfig -p".into(),
        success(
            "libcublas.so.12 (libc6,x86-64) => /opt/cuda-12.1/lib64/libcublas.so.12\n\
             libcublas.so.12 (libc6,x86-64) => /usr/lib/x86_64-linux-gnu/libcublas.so.12\n\
             libcudnn.so.9 (libc6,x86-64) => /opt/cudnn/lib/libcudnn.so.9",
        ),
    );
    p.dirs.insert(
        "/opt/cuda-12.1/lib64".into(),
        vec![
            "/opt/cuda-12.1/lib64/libcublas.so.12".into(),
            "/opt/cuda-12.1/lib64/libcublas.so.12.1.3.1".into(),
        ],
    );
    p.dirs.insert(
        "/usr/lib/x86_64-linux-gnu".into(),
        vec!["/usr/lib/x86_64-linux-gnu/libcublas.so.12.8.4.1".into()],
    );
    p.dirs.insert(
        "/opt/cudnn/lib".into(),
        vec![
            "/opt/cudnn/lib/libcudnn.so.9.7.0".into(),
            "/opt/cudnn/lib/libcudnn.so.9.8.0".into(),
        ],
    );
    p.links.insert(
        "/opt/cuda-12.1/lib64/libcublas.so.12".into(),
        "libcublas.so.12.1.3.1".into(),
    );
    p.links.insert(
        "/usr/lib/x86_64-linux-gnu/libcublas.so.12".into(),
        "libcublas.so.12.8.4.1".into(),
    );
    p.links
        .insert("/opt/cudnn/lib/libcudnn.so.9".into(), "libcudnn.so.9.7.0".into());
    let mut f = detect_machine(&p, "linux", "x86_64");
    assert_eq!(
        f.library_versions.get("libcublas.so.12").map(String::as_str),
        Some("12.1.3.1")
    );
    assert_eq!(
        f.library_versions.get("libcudnn.so.9").map(String::as_str),
        Some("9.7.0")
    );
    let c = catalog();
    f.loader_libraries = Some(c.assets["linux-nvidia-cu128"].external_libraries.clone());
    f.nvidia_gpus = vec![NvidiaGpu {
        name: "NVIDIA GeForce RTX 4070".into(),
        compute: None,
        driver: Some("570.124".into()),
        memory_mib: None,
    }];
    f.fuse = Some(true);
    let cu128 = recommend(&f, &c)
        .packages
        .into_iter()
        .find(|p| p.asset_id == "linux-nvidia-cu128")
        .unwrap();
    assert!(!cu128.eligible, "{cu128:?}");
    assert!(cu128
        .missing_dependencies
        .contains(&MissingDependency::LinuxLibrary("libcublas.so.12 ≥ 12.8".into())));
    assert!(cu128
        .missing_dependencies
        .contains(&MissingDependency::LinuxLibrary("libcudnn.so.9 ≥ 9.8.0".into())));
    // Without a resolvable soname link the version stays unknown instead of guessing a neighbour.
    p.links.clear();
    assert!(detect_machine(&p, "linux", "x86_64").library_versions.is_empty());
}

#[test]
fn layout_failures_leave_no_install_and_new_identity_preserves_old_directories() {
    let temp = TempDir::new().unwrap();
    let store = ResourceStore::new(temp.path().join("resources"));
    for nested in [false, true] {
        let zip = temp.path().join("invalid.zip");
        archive(
            &zip,
            &[
                (if nested { "sub/katago" } else { "katago" }, b"engine"),
                ("default_gtp.cfg", b"config"),
            ],
        );
        let mut c = catalog();
        let a = c.assets.get_mut("linux-cpu").unwrap();
        a.sha256 = sha256_file(&zip).unwrap();
        a.size_bytes = fs::metadata(&zip).unwrap().len();
        a.executable_sha256 = digest(b"engine");
        a.executable_size_bytes = 6;
        let error = store
            .install_package(&c, "linux-cpu", &zip, ResourceSource::Download, None, &cancelled(false))
            .unwrap_err();
        assert!(matches!(error, ResourceError::Invalid(_)));
        assert!(error
            .to_string()
            .contains(if nested { "katago" } else { "analysis_example.cfg" }));
        assert!(store.inventory().unwrap().packages.is_empty());
    }
    let old = store.root().join("engines/linux-cpu");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("katago"), "legacy engine").unwrap();
    let (c1, zip) = fixture_package(temp.path(), b"engine one", None);
    let first = store
        .install_package(
            &c1,
            "linux-cpu",
            &zip,
            ResourceSource::Download,
            None,
            &cancelled(false),
        )
        .unwrap();
    let mut legacy_receipt = first.receipt.clone();
    legacy_receipt.executable_size = b"legacy engine".len() as u64;
    legacy_receipt.executable_sha256 = digest(b"legacy engine");
    fs::write(old.join("resource.json"), serde_json::to_vec(&legacy_receipt).unwrap()).unwrap();
    let (c2, zip) = fixture_package(temp.path(), b"engine two", None);
    let second = store
        .import_package(&c2, "linux-x64", &zip, None, &cancelled(false))
        .unwrap();
    assert_ne!(first.directory, second.directory);
    assert_eq!(fs::read(&first.executable).unwrap(), b"engine one");
    assert_eq!(fs::read(old.join("katago")).unwrap(), b"legacy engine");
    let inventory = store.inventory().unwrap();
    assert_eq!(inventory.packages.len(), 3);
    assert!(inventory.packages.iter().any(|p| p.directory == old && p.usable));
    assert!(!first.is_current(&c2.assets["linux-cpu"]));
    assert!(second.is_current(&c2.assets["linux-cpu"]));
    let mut uppercase = c2.assets["linux-cpu"].clone();
    uppercase.sha256.make_ascii_uppercase();
    assert!(second.is_current(&uppercase));
}
