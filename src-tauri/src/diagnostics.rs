//! "诊断与日志" support: log status and the diagnostics package (Java `DiagnosticsDialog`,
//! `DiagnosticBundleExporter`), limited to the data this product produces so far: the
//! application and crash logs, the 完整日志 files, versions/runtime, a redacted settings snapshot, and
//! the 棋盘同步 helper's logs, logging state and sync snapshots (`SyncDiagnosticsExporter`).

use std::io::Write;
use std::path::Path;

use lizzie_core::workbench::Workbench;

pub fn default_file_name() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("lizzieyzy-next-diagnostics-{secs}.zip")
}

/// The Windows version with its update level (`10.0.19045.2965`), as `winver` shows it. The
/// update level is only in the registry; the version APIs stop at the build number.
#[cfg(windows)]
fn windows_version() -> Option<String> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, REG_ROUTINE_FLAGS, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};

    fn read<const N: usize>(name: PCWSTR, kind: REG_ROUTINE_FLAGS) -> Option<[u16; N]> {
        let mut value = [0u16; N];
        let mut size = std::mem::size_of_val(&value) as u32;
        let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
        // SAFETY: `value` is writable for the `size` bytes given.
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, name, kind, None, Some(value.as_mut_ptr().cast()), Some(&mut size)) }
            .is_ok()
            .then_some(value)
    }
    let number = |name| read::<2>(name, RRF_RT_REG_DWORD).map(|[low, high]| u32::from(low) | u32::from(high) << 16);
    let build = read::<16>(w!("CurrentBuildNumber"), RRF_RT_REG_SZ)?;
    let build = String::from_utf16_lossy(build.split(|c| *c == 0).next()?);
    let major = number(w!("CurrentMajorVersionNumber"))?;
    let minor = number(w!("CurrentMinorVersionNumber"))?;
    Some(format!("{major}.{minor}.{build}.{}", number(w!("UBR"))?))
}

#[cfg(not(windows))]
fn windows_version() -> Option<String> {
    None
}

pub struct Package {
    entries: Vec<(String, Vec<u8>)>,
}

impl Package {
    /// `version`: the program's display version, which the package records as the app's.
    pub fn collect(wb: &Workbench, version: &str) -> Package {
        let mut entries = Vec::new();
        let logs = &wb.storage().logs_dir;
        // Exported again through the sanitizer (`ExportSanitizer`): crash text and logs written by
        // earlier versions or by the helper are not trusted to be clean. Entry by entry, so one
        // entry the sanitizer cannot handle does not cost the rest of the log.
        let sanitized = |path: std::path::PathBuf| {
            std::fs::read(path).ok().map(|bytes| lizzie_core::sanitize::sanitize_log(&String::from_utf8_lossy(&bytes)))
        };
        let traces = lizzie_core::diagnostics::TraceScope::ALL.map(|scope| scope.file_name());
        for name in ["app.log", "app.log.1", "crash.log"].into_iter().chain(traces) {
            if let Some(text) = sanitized(logs.join(name)) {
                entries.push((format!("logs/lizzie/{name}"), text.into_bytes()));
            }
        }
        // The helper writes its own logs under `<logs>/readboard` (`--log-dir`).
        for name in ["app.log", "crash.log"] {
            if let Some(text) = sanitized(logs.join("readboard").join(name)) {
                entries.push((format!("logs/readboard/{name}"), text.into_bytes()));
            }
        }
        let config = wb.config();
        let redacted = serde_json::json!({
            "record": config.record,
            "ui": config.ui,
            // Paths are personal data; only the count is exported.
            "recentFiles": config.recent_files.len(),
            // Engine command lines name local paths: only their count and the analysis settings.
            "engines": config.engine.engines.len(),
            "engineStartup": config.engine.startup,
            "analysis": config.engine.analysis,
            // Java `ConfigExportProjection`: the diagnostics switches and the running session.
            "logging": config.logging,
            "activeTraceScopes": wb.diagnostics().full_trace(),
        });
        entries.push((
            "snapshots/config.json".into(),
            serde_json::to_vec_pretty(&redacted).unwrap_or_default(),
        ));
        let readboard = wb.readboard_diagnostics(version);
        let versions = serde_json::json!({ "app": version, "readboard": readboard.helper_version });
        entries.push((
            "snapshots/versions.json".into(),
            serde_json::to_vec_pretty(&versions).unwrap_or_default(),
        ));
        entries.push((
            "snapshots/readboard-observed.json".into(),
            lizzie_core::sanitize::sanitize(&readboard.observed).into_bytes(),
        ));
        for (name, text) in readboard.snapshots {
            // The protocol log and the JSON-lines snapshots go entry by entry, like the log files.
            let safe = if name.ends_with(".log") || name.ends_with(".jsonl") {
                lizzie_core::sanitize::sanitize_log(&text)
            } else {
                lizzie_core::sanitize::sanitize(&text)
            };
            entries.push((format!("snapshots/{name}"), safe.into_bytes()));
        }
        let mut runtime = format!("os={}\narch={}\n", std::env::consts::OS, std::env::consts::ARCH);
        if let Some(version) = windows_version() {
            runtime += &format!("osVersion={version}\n");
        }
        entries.push(("snapshots/runtime.txt".into(), runtime.into_bytes()));
        let resources = wb.resource_snapshot();
        let summary = serde_json::json!({
            "machine": resources.machine,
            "packages": resources.inventory.packages.iter().map(|p| serde_json::json!({
                "asset": p.receipt.asset_id, "version": p.receipt.version,
                "source": p.receipt.source, "usable": p.usable,
            })).collect::<Vec<_>>(),
            "weights": resources.inventory.weights.iter().map(|w| serde_json::json!({
                "model": w.model_name, "size": w.size, "catalogModel": w.catalog_model_id,
            })).collect::<Vec<_>>(),
            "acceleration": resources.acceleration,
            "proxyMode": resources.network.proxy_mode,
        });
        let summary = lizzie_core::sanitize::sanitize(&serde_json::to_string_pretty(&summary).unwrap_or_default());
        entries.push(("snapshots/resources.json".into(), summary.into_bytes()));
        let manifest: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
        let manifest = serde_json::to_vec_pretty(&serde_json::json!({ "files": manifest })).unwrap_or_default();
        entries.push(("manifest.json".into(), manifest));
        Package { entries }
    }

    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let tmp = path.with_extension("zip.part");
        {
            let file = std::fs::File::create(&tmp)?;
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (name, bytes) in &self.entries {
                zip.start_file(name.as_str(), options).map_err(std::io::Error::other)?;
                zip.write_all(bytes)?;
            }
            zip.finish().map_err(std::io::Error::other)?;
        }
        std::fs::rename(&tmp, path)
    }
}
