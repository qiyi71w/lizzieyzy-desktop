//! Java `validateLocalEngine` and `buildCudaCompatibilityProbeCommand`.
use super::{Probe, ProbeOutput};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ValidationStatus {
    Active,
    Valid,
    TimedOut,
    WrongArchitecture,
    MissingDependency,
    StartFailed,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct EngineValidation {
    pub status: ValidationStatus,
    pub version: Option<String>,
    pub detail: String,
    /// The check refused the engine before starting it: a packaged engine too new for this
    /// macOS, with the status [`ValidationStatus::StartFailed`], or a packaged Windows NVIDIA
    /// engine without its runtime, with the status [`ValidationStatus::MissingDependency`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub diagnosis: Option<crate::engine::diagnosis::StartupDiagnosis>,
}

pub fn parse_katago_version(output: &str) -> Option<String> {
    static VERSION_PATTERN: std::sync::LazyLock<fancy_regex::Regex> = std::sync::LazyLock::new(|| {
        fancy_regex::Regex::new(r"(?i)\bKataGo\s+v(\d+)\.(\d+)(?:\.(\d+))?\b").expect("version pattern")
    });
    let c = VERSION_PATTERN.captures(output).ok()??;
    Some(format!(
        "{}.{}.{}",
        c.get(1)?.as_str(),
        c.get(2)?.as_str(),
        c.get(3).map_or("0", |m| m.as_str())
    ))
}
pub fn classify_version(result: std::io::Result<ProbeOutput>, active: bool) -> EngineValidation {
    if active {
        return EngineValidation {
            status: ValidationStatus::Active,
            version: None,
            detail: String::new(),
            diagnosis: None,
        };
    }
    let (detail, timed_out, success, exit) = match result {
        Ok(output) => (output.combined(), output.timed_out, output.success(), output.exit_code),
        Err(error) => (error.to_string(), false, false, None),
    };
    // The Windows loader's exit status when it could not start the process: a DLL or one of its
    // entry points not found, or a DLL built for another architecture. It prints nothing; after
    // the system's error box is closed, the status is all the check sees.
    const STATUS_DLL_NOT_FOUND: u32 = 0xC000_0135;
    const STATUS_ENTRYPOINT_NOT_FOUND: u32 = 0xC000_0139;
    const STATUS_INVALID_IMAGE_FORMAT: u32 = 0xC000_007B;
    let loader = exit.map(|code| code as u32);
    let normalized = detail.to_lowercase();
    let status = if timed_out {
        ValidationStatus::TimedOut
    } else if normalized.contains("fuse") || normalized.contains("cannot mount appimage") {
        ValidationStatus::MissingDependency
    } else if success {
        ValidationStatus::Valid
    } else if loader == Some(STATUS_INVALID_IMAGE_FORMAT)
        || ["error=193", "bad cpu type", "exec format", "not a valid win32"]
            .iter()
            .any(|s| normalized.contains(s))
    {
        ValidationStatus::WrongArchitecture
    } else if matches!(loader, Some(STATUS_DLL_NOT_FOUND | STATUS_ENTRYPOINT_NOT_FOUND))
        || ["error=126", "dll", "shared librar", "library not loaded"]
            .iter()
            .any(|s| normalized.contains(s))
    {
        ValidationStatus::MissingDependency
    } else {
        ValidationStatus::StartFailed
    };
    let version = parse_katago_version(&detail);
    EngineValidation {
        status,
        version,
        detail,
        diagnosis: None,
    }
}
/// No process is launched for an already active engine. NVIDIA packages get Java's 20s budget.
///
/// A run classified [`ValidationStatus::StartFailed`] (no answer that names a cause, such as an
/// unrecognised exit or a launch error) or [`ValidationStatus::TimedOut`] is followed, after
/// Java's 250 ms pause, by one more run whose answer stands; a recognised wrong architecture or
/// missing dependency is not repeated. Java (`validateEngineWithActiveSession`) repeats only
/// START_FAILED; a timeout is repeated too because a newly installed KataGo's first run can
/// spend 6–8 s in the system's first-launch check (macOS), which is not repeated for the second
/// run. A cancelled check is not repeated, and a check cancelled before its second run keeps
/// the first run's answer. Only an interruption before any answer returns `Err`.
pub fn verify_engine(
    probe: &dyn Probe, executable: &Path, nvidia_package: bool, active: bool,
) -> std::io::Result<EngineValidation> {
    if active {
        return Ok(classify_version(Ok(ProbeOutput::default()), true));
    }
    let run = || {
        probe.run(
            &executable.to_string_lossy(),
            &["version".into()],
            Duration::from_secs(if nvidia_package { 20 } else { 8 }),
        )
    };
    let first = match run() {
        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => return Err(e),
        answer => classify_version(answer, false),
    };
    if !matches!(first.status, ValidationStatus::StartFailed | ValidationStatus::TimedOut) {
        return Ok(first);
    }
    std::thread::sleep(Duration::from_millis(250));
    match run() {
        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => Ok(first),
        answer => Ok(classify_version(answer, false)),
    }
}
pub fn cuda_probe_args(config: &Path, model: &Path) -> Vec<String> {
    vec![
        "benchmark".into(),
        "-config".into(),
        config.to_string_lossy().into_owned(),
        "-model".into(),
        model.to_string_lossy().into_owned(),
        "-t".into(),
        "1".into(),
        "-n".into(),
        "1".into(),
        "-v".into(),
        "2".into(),
        "-time".into(),
        "1".into(),
        "-no-server-thread-test".into(),
        "-no-half-batch-size-test".into(),
        "-override-config".into(),
        "numSearchThreads=1,logToStderr=false,logAllGTPCommunication=false,logSearchInfo=false".into(),
    ]
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct CudaProbeResult {
    pub passed: bool,
    pub timed_out: bool,
    pub detail: String,
}
/// Requires both a successful exit and a real throughput observation, not a version banner.
pub fn verify_cuda(probe: &dyn Probe, executable: &Path, config: &Path, model: &Path) -> CudaProbeResult {
    match probe.run(
        &executable.to_string_lossy(),
        &cuda_probe_args(config, model),
        Duration::from_secs(300),
    ) {
        Ok(output) => {
            let detail = output.combined();
            let passed = output.success() && crate::engine::benchmark::probe_passed(&detail);
            CudaProbeResult {
                passed,
                timed_out: output.timed_out,
                detail,
            }
        }
        Err(error) => CudaProbeResult {
            passed: false,
            timed_out: false,
            detail: error.to_string(),
        },
    }
}
