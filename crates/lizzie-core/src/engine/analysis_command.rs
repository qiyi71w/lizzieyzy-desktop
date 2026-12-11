//! The command line of a KataGo analysis process: made from a GTP engine command (Java
//! `AnalysisEngineCommandHelper`) and tuned for a launch (`KataGoRuntimeHelper
//! .optimizeAnalysisEngineCommand`, `AnalysisEngineLaunchCommand`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::gtp::{join_command, prepare_launch, split_command};
use super::tuning::overrides;

/// An analysis command made from an engine's GTP command.
#[derive(Clone, Debug, PartialEq)]
pub struct Generated {
    pub command: String,
    /// Where the `analysis.cfg` the command names is, when that could be told; the caller creates
    /// it from KataGo's example when it is missing.
    pub config: Option<AnalysisConfig>,
}

/// Where the `analysis.cfg` of a generated command is.
#[derive(Clone, Debug, PartialEq)]
pub enum AnalysisConfig {
    /// A file of this computer, by its absolute path.
    Host(PathBuf),
    /// A Windows engine's file named as Windows does (`E:\…`, `\\server\…`) while this program
    /// does not run on Windows (a Windows KataGo run from WSL): the path as the command writes it,
    /// which reaches a file here only through a conversion such as [`wslpath`].
    Windows(String),
    /// A Windows engine's file named relative to the folder it starts in, while that folder is not
    /// known (a program found on `PATH`): the path as the command writes it.
    Unresolved(String),
}

/// 自动生成 / 选择引擎's analysis command (`Workbench::generate_analysis_command`).
#[derive(Clone, Debug, PartialEq)]
pub struct MadeCommand {
    pub command: String,
    /// The `analysis.cfg` the command names, created because it was missing.
    pub created_config: Option<String>,
    /// The `analysis.cfg` the command names, as it writes it, when it is a Windows engine's file
    /// that could not be reached from here to be checked or created.
    pub unchecked_config: Option<String>,
}

/// WSL's conversion of a Windows path to the path of the same file here (`wslpath -u`). `None`
/// when there is no `wslpath` or it refuses the path (a drive that is not mounted, a network
/// share reached only from Windows).
pub fn wslpath(windows: &str) -> Option<PathBuf> {
    let out = std::process::Command::new("wslpath")
        .arg("-u")
        .arg(windows)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let path = String::from_utf8(out.stdout).ok()?;
    let path = path.strip_suffix('\n').unwrap_or(&path);
    (out.status.success() && !path.is_empty()).then(|| PathBuf::from(path))
}

fn sibling_config(config: &Path) -> PathBuf {
    match config.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(dir) => dir.join("analysis.cfg"),
        None => PathBuf::from("analysis.cfg"),
    }
}

/// `AnalysisEngineCommandHelper.fromSavedEngine`: the standalone `gtp` subcommand becomes
/// `analysis`, the `-config`/`--config` file becomes the `analysis.cfg` beside it, and
/// `-quit-without-waiting` is added. `roots` resolve relative paths like a launch does. The error
/// is the Java message key.
pub fn from_engine_command(command: &str, roots: &[PathBuf]) -> Result<Generated, &'static str> {
    let mut parts = split_command(command.trim());
    if parts.first().is_none_or(String::is_empty) {
        return Err("AnalysisEngineCommandHelper.emptyCommand");
    }
    let gtp = parts
        .iter()
        .position(|t| t.eq_ignore_ascii_case("gtp"))
        .ok_or("AnalysisEngineCommandHelper.missingGtp")?;
    parts[gtp] = "analysis".into();
    let at = parts
        .iter()
        .position(|t| t == "-config" || t == "--config")
        .filter(|&i| i + 1 < parts.len())
        .ok_or("AnalysisEngineCommandHelper.missingConfig")?;
    // The launch resolves the config against the engine's root; its arguments are the command's
    // tokens after the program.
    let launch = prepare_launch(command, roots);
    let host = launch
        .as_ref()
        .and_then(|spec| spec.args.get(at).map(PathBuf::from))
        .filter(|p| p.is_absolute())
        .map(|p| sibling_config(&p));
    // A Windows engine run from WSL (a `.exe` program, or a config named as Windows does: `E:\…`,
    // `\\server\…`) separates the config's folders with `\`, maybe mixed with `/`, which only
    // Windows reads; elsewhere `\` is part of a file name.
    let token = parts[at + 1].clone();
    let windows_path = token.as_bytes().get(1) == Some(&b':') || token.starts_with("\\\\");
    let windows = parts[0].to_ascii_lowercase().ends_with(".exe") || windows_path;
    parts[at + 1] = if cfg!(not(windows)) && windows && token.contains('\\') {
        let dir = token.rfind(['/', '\\']).map_or(0, |end| end + 1);
        format!("{}analysis.cfg", &token[..dir])
    } else {
        sibling_config(Path::new(&token)).to_string_lossy().into_owned()
    };
    let written = &parts[at + 1];
    let config = if let Some(path) = host {
        Some(AnalysisConfig::Host(path))
    } else if cfg!(windows) || !windows {
        None
    } else if windows_path {
        Some(AnalysisConfig::Windows(written.clone()))
    } else if token.starts_with('\\') {
        // Named from the root of the drive the engine runs on (`\tmp\gtp.cfg`), which only
        // Windows knows: no Linux path names it.
        Some(AnalysisConfig::Unresolved(written.clone()))
    } else {
        // A relative config, which the Windows engine reads from the folder it starts in.
        Some(match launch.and_then(|spec| spec.working_dir).filter(|dir| dir.is_absolute()) {
            Some(dir) => AnalysisConfig::Host(dir.join(sibling_config(Path::new(&token.replace('\\', "/"))))),
            None => AnalysisConfig::Unresolved(written.clone()),
        })
    };
    if !parts.iter().any(|t| t == "-quit-without-waiting") {
        parts.push("-quit-without-waiting".into());
    }
    let command = join_command(&parts).ok_or("AnalysisEngineCommandHelper.missingConfig")?;
    Ok(Generated { command, config })
}

fn override_key(entry: &str) -> String {
    entry.split('=').next().unwrap_or("").trim().to_lowercase()
}

fn has_override(parts: &[String], key: &str) -> bool {
    let key = key.to_lowercase();
    parts
        .windows(2)
        .filter(|w| w[0] == "-override-config")
        .any(|w| w[1].split(',').any(|e| !e.trim().is_empty() && override_key(e) == key))
}

/// `appendOverrideConfig`: added to the first `-override-config` unless that names the key.
fn append_override(parts: &mut Vec<String>, entry: &str) {
    let key = override_key(entry);
    if let Some(i) = parts.iter().position(|t| t == "-override-config") {
        match parts.get_mut(i + 1) {
            None => parts.push(entry.into()),
            Some(existing)
                if existing
                    .split(',')
                    .any(|e| !e.trim().is_empty() && override_key(e) == key) => {}
            Some(existing) if existing.trim().is_empty() => *existing = entry.into(),
            Some(existing) => {
                existing.push(',');
                existing.push_str(entry);
            }
        }
        return;
    }
    parts.push("-override-config".into());
    parts.push(entry.into());
}

/// `appendManagedAnalysisSearchThreads`: an empty `numSearchThreads` drops the GTP alias KataGo
/// rejects next to the analysis one.
fn append_search_threads(parts: &mut Vec<String>, threads: u32) {
    append_override(parts, "numSearchThreads=");
    append_override(parts, &format!("numSearchThreadsPerAnalysisThread={threads}"));
}

/// `Utils.getRecommendedKataGoThreads` for `processors` logical processors.
pub fn recommended_threads(processors: u32) -> u32 {
    let processors = processors.max(1);
    if processors <= 4 {
        processors
    } else {
        (processors - 1).clamp(2, 16)
    }
}

/// `resolveAppleSiliconAnalysisProfile` (not batch): analysis threads and search threads per
/// analysis thread.
fn apple_profile(max_visits: u32, recommended: u32) -> (u32, u32) {
    let budget = recommended.clamp(4, 16);
    let visits = max_visits.max(1);
    let (per_thread, parallel) = match visits {
        0..=8 => (1, 8),
        9..=36 => (2, 6),
        37..=100 => (2, 5),
        101..=220 => (3, 4),
        _ => ((budget / 3).clamp(2, 4), 3),
    };
    let mut threads = parallel.min((budget / per_thread).max(1)).max(2);
    if visits <= 12 && budget >= 6 {
        threads = threads.max(budget.min(8));
    }
    (threads, per_thread)
}

/// `optimizeAnalysisEngineCommand` for a launch searching `max_visits` per request: a KataGo
/// command reports variations of `pv_len` moves (`analysisPVLen`, the 分支长度 setting); small
/// searches use few search threads. `apple_threads` is the recommended thread count when the
/// command runs this application's KataGo on Apple Silicon, which gets its own thread profile.
/// Overrides already in the command are kept.
pub fn optimize(command: &str, max_visits: u32, pv_len: u32, apple_threads: Option<u32>) -> String {
    let mut parts = split_command(command.trim());
    if parts.first().is_none_or(String::is_empty) {
        return command.to_string();
    }
    let build = |parts: &[String]| join_command(parts).unwrap_or_else(|| command.to_string());
    let search_override =
        has_override(&parts, "numSearchThreadsPerAnalysisThread") || has_override(&parts, "numSearchThreads");
    let analysis_override = has_override(&parts, "numAnalysisThreads");
    let mut changed = false;
    if command.to_lowercase().contains("katago") && pv_len > 0 && !has_override(&parts, "analysisPVLen") {
        append_override(&mut parts, &format!("analysisPVLen={pv_len}"));
        changed = true;
    }
    if let Some(recommended) = apple_threads.filter(|_| command.to_lowercase().contains(" analysis")) {
        let (threads, per_thread) = apple_profile(max_visits, recommended);
        if !analysis_override {
            append_override(&mut parts, &format!("numAnalysisThreads={threads}"));
        }
        if !search_override {
            append_search_threads(&mut parts, per_thread);
        }
        return build(&parts);
    }
    if max_visits <= 36 && !search_override {
        append_search_threads(&mut parts, (max_visits / 10).max(1));
        return build(&parts);
    }
    if changed {
        build(&parts)
    } else {
        command.to_string()
    }
}

/// `resolveWholeGameAnalysisProfile`: throughput rather than quick-analysis latency. Explicit
/// command overrides stay authoritative, as in Java's wholeGameThroughput branch.
pub fn whole_game(command: &str, pv_len: u32, recommended: u32) -> String {
    let mut parts = split_command(command.trim());
    if parts.first().is_none_or(String::is_empty) || !command.to_lowercase().contains("katago") {
        return command.to_string();
    }
    if pv_len > 0 { append_override(&mut parts, &format!("analysisPVLen={pv_len}")); }
    let budget = recommended.clamp(2, 24);
    let parallel = (budget / 2).clamp(2, 8);
    append_override(&mut parts, &format!("numAnalysisThreads={parallel}"));
    if !has_override(&parts, "numSearchThreads") && !has_override(&parts, "numSearchThreadsPerAnalysisThread") {
        append_search_threads(&mut parts, (budget / parallel).clamp(1, 2));
    }
    join_command(&parts).unwrap_or_else(|| command.to_string())
}

/// `AnalysisEngineLaunchCommand.sizePaddedBatches`: KataGo's ONNX backend pads every batch to
/// `nnMaxBatchSize` on DirectML and on OpenVINO NPUs (and Metal with `metalPadBatch`), so the
/// bundled `analysis.cfg`'s 64 would make a two-thread quick analysis run 64 rows per batch. The
/// size of such a command is lowered to what KataGo picks for a padding backend,
/// `max(2, (analysis threads × search threads + 1) / 2)`. The command stays as it is when it sets
/// `nnMaxBatchSize` itself, its backend batches dynamically, its analysis threads cannot be read,
/// or the size it runs is already that small. `roots` resolve a relative `-config` like a launch.
pub fn size_padded_batches(command: &str, roots: &[PathBuf]) -> String {
    let mut parts = split_command(command.trim());
    if parts.first().is_none_or(String::is_empty) {
        return command.to_string();
    }
    let set = overrides(&parts);
    if set.contains_key("nnmaxbatchsize") || !pads_every_batch(&set) {
        return command.to_string();
    }
    let config = read_config(command, roots);
    let int = |key: &str| {
        let value = match set.get(key) {
            Some(v) => Some(v.as_str()),
            None => config.get(key).map(String::as_str),
        };
        value.and_then(|v| v.trim().parse::<u32>().ok()).filter(|&n| n > 0)
    };
    let Some(analysis_threads) = int("numanalysisthreads") else {
        return command.to_string();
    };
    let search_threads = int("numsearchthreadsperanalysisthread")
        .or_else(|| int("numsearchthreads"))
        .unwrap_or(1);
    // KataGo's `Setup::computeFixedShapeMaxBatchSize` for one device.
    let fitted = (analysis_threads.saturating_mul(search_threads).saturating_add(1) / 2).max(2);
    if int("nnmaxbatchsize").is_some_and(|configured| configured <= fitted) {
        return command.to_string();
    }
    append_override(&mut parts, &format!("nnMaxBatchSize={fitted}"));
    join_command(&parts).unwrap_or_else(|| command.to_string())
}

/// `padsEveryBatch`: the pinned KataGo's `padsBatchForDevice` (ONNX) and `metalPadBatch` for the
/// backend the command's overrides select.
fn pads_every_batch(set: &std::collections::BTreeMap<String, String>) -> bool {
    let value = |key: &str| set.get(key).map(|v| v.trim().to_lowercase()).unwrap_or_default();
    let pad = value("onnxpadbatch");
    if pad == "true" || value("metalpadbatch") == "true" {
        return true;
    }
    if pad == "false" {
        return false;
    }
    match value("onnxprovider").as_str() {
        "directml" => true,
        // Like KataGo, NPU anywhere in the default or a per-thread device type.
        "openvino" => set
            .iter()
            .any(|(k, v)| k.starts_with("onnxopenvinodevicetype") && v.to_uppercase().contains("NPU")),
        _ => false,
    }
}

/// The `key = value` lines of the command's `-config` file, keys in lower case, without includes.
fn read_config(command: &str, roots: &[PathBuf]) -> HashMap<String, String> {
    let path = prepare_launch(command, roots).and_then(|spec| {
        let at = spec.args.iter().position(|t| t == "-config" || t == "--config")?;
        let path = PathBuf::from(spec.args.get(at + 1)?);
        Some(match spec.working_dir {
            Some(dir) if path.is_relative() => dir.join(path),
            _ => path,
        })
    });
    let Some(text) = path.and_then(|p| std::fs::read_to_string(p).ok()) else {
        return HashMap::new();
    };
    text.lines()
        .filter_map(|line| {
            let content = line.split('#').next().unwrap_or("");
            let (key, value) = content.split_once('=')?;
            let key = key.trim();
            (!key.is_empty()).then(|| (key.to_lowercase(), value.trim().to_string()))
        })
        .collect()
}

/// The backend settings of an engine command (its `onnx…` overrides, as the experimental
/// DirectML/OpenVINO setups write them, OpenVINO's cache folder included), comma-joined: what
/// another command running the same KataGo build carries to select the same backend
/// (`experimentalBackendOverrides`).
pub fn backend_overrides(command: &str) -> Option<String> {
    let parts = split_command(command.trim());
    let entries: Vec<&str> = parts
        .windows(2)
        .filter(|w| w[0] == "-override-config" || w[0] == "--override-config")
        .flat_map(|w| w[1].split(','))
        .map(str::trim)
        .filter(|e| e.contains('=') && override_key(e).starts_with("onnx"))
        .collect();
    (!entries.is_empty()).then(|| entries.join(","))
}

/// `AnalysisEngineCommandHelper.isMissingLocalExecutable`: the command starts a program named by a
/// path (it holds a separator) that exists under none of `roots` (relative) or not at all
/// (absolute). Programs looked up on `PATH` and empty commands are not judged.
pub fn missing_local_program(command: &str, roots: &[PathBuf]) -> bool {
    let program = split_command(command.trim()).into_iter().next().unwrap_or_default();
    if !program.contains(['/', '\\']) {
        return false;
    }
    let path = Path::new(&program);
    if path.is_absolute() {
        return !path.exists();
    }
    !roots.iter().any(|root| root.join(path).exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_searches_get_few_threads_and_existing_overrides_stay() {
        assert_eq!(
            optimize("katago analysis -model m.bin.gz -config a.cfg", 2, 15, None),
            "katago analysis -model m.bin.gz -config a.cfg -override-config \
             analysisPVLen=15,numSearchThreads=,numSearchThreadsPerAnalysisThread=1"
        );
        assert_eq!(
            optimize(
                "katago analysis -override-config analysisPVLen=9,numSearchThreads=4",
                2,
                15,
                None
            ),
            "katago analysis -override-config analysisPVLen=9,numSearchThreads=4"
        );
        assert_eq!(
            optimize("katago analysis -config a.cfg", 200, 15, None),
            "katago analysis -config a.cfg -override-config analysisPVLen=15"
        );
        assert_eq!(optimize("other analysis", 200, 15, None), "other analysis");
    }

    #[test]
    fn apple_silicon_launches_follow_java_table_and_keep_existing_overrides() {
        assert_eq!(
            optimize("katago analysis -config a.cfg", 2, 15, Some(recommended_threads(10))),
            "katago analysis -config a.cfg -override-config \
             analysisPVLen=15,numAnalysisThreads=8,numSearchThreads=,numSearchThreadsPerAnalysisThread=1"
        );
        assert_eq!(
            optimize("katago analysis -override-config numAnalysisThreads=2", 30, 0, Some(recommended_threads(8))),
            "katago analysis -override-config numAnalysisThreads=2,numSearchThreads=,numSearchThreadsPerAnalysisThread=2"
        );
        assert_eq!(
            optimize("katago analysis", 500, 15, Some(recommended_threads(16))),
            "katago analysis -override-config \
             analysisPVLen=15,numAnalysisThreads=3,numSearchThreads=,numSearchThreadsPerAnalysisThread=4"
        );
    }

    #[test]
    fn generation_needs_gtp_and_config() {
        let g = from_engine_command("katago gtp -model m.bin.gz -config cfg/gtp.cfg", &[]).unwrap();
        // The config keeps the platform's separator, as Java's Path.resolve does.
        #[cfg(not(windows))]
        let expected = "katago analysis -model m.bin.gz -config cfg/analysis.cfg -quit-without-waiting";
        #[cfg(windows)]
        let expected = "katago analysis -model m.bin.gz -config cfg\\analysis.cfg -quit-without-waiting";
        assert_eq!(g.command, expected);
        #[cfg(not(windows))]
        assert_eq!(
            from_engine_command("/mnt/e/k/katago.exe gtp -config E:\\k\\gtp.cfg", &[]).unwrap().command,
            "/mnt/e/k/katago.exe analysis -config E:\\k\\analysis.cfg -quit-without-waiting"
        );
        #[cfg(not(windows))]
        assert_eq!(
            from_engine_command("/mnt/e/k/katago.exe gtp -config E:\\katago/configs/gtp.cfg", &[]).unwrap().command,
            "/mnt/e/k/katago.exe analysis -config E:\\katago/configs/analysis.cfg -quit-without-waiting"
        );
        // On POSIX `\` is part of a file name: the config is the one beside it.
        #[cfg(not(windows))]
        assert_eq!(
            from_engine_command("katago gtp -config /tmp/k/gtp\\fast.cfg", &[]).unwrap().command,
            "katago analysis -config /tmp/k/analysis.cfg -quit-without-waiting"
        );
        #[cfg(not(windows))]
        assert_eq!(
            from_engine_command("/mnt/e/k/katago.exe gtp -config cfg\\gtp.cfg", &[]).unwrap().command,
            "/mnt/e/k/katago.exe analysis -config cfg\\analysis.cfg -quit-without-waiting"
        );
        assert_eq!(
            from_engine_command("katago -config a.cfg", &[]),
            Err("AnalysisEngineCommandHelper.missingGtp")
        );
        assert_eq!(
            from_engine_command("katago gtp", &[]),
            Err("AnalysisEngineCommandHelper.missingConfig")
        );
    }
}
