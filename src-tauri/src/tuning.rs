//! Native tuning processes are isolated, cancellation-bound and never run under the workbench lock.
use crate::State;
use lizzie_core::api::{ApiError, CommandResult, ErrorKind, ScanChooserText, TuningCommand, TuningResult};
use lizzie_core::engine::{
    benchmark::{self, BenchmarkJob, Observation},
    command_line::{self, CommandFile, ReplaceError},
    gtp::LaunchSpec,
    gtp_config,
    ikatago::{self, PasswordPort},
    tuning,
};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc, Arc, LazyLock, Mutex,
};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Window, Wry};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};

static NEXT: AtomicU64 = AtomicU64::new(1);
static ENDING: AtomicBool = AtomicBool::new(false);
static CHILDREN: LazyLock<Mutex<BTreeMap<u64, Arc<Mutex<Child>>>>> = LazyLock::new(Mutex::default);
fn registry() -> &'static Mutex<BTreeMap<u64, Arc<Mutex<Child>>>> {
    &CHILDREN
}
struct Process {
    id: u64,
    child: Arc<Mutex<Child>>,
    /// What its output may show of an iKataGo password.
    secrets: ikatago::Secrets,
}
impl Drop for Process {
    fn drop(&mut self) {
        let mut c = self.child.lock().unwrap();
        let _ = c.kill();
        let _ = c.wait();
        drop(c);
        registry().lock().unwrap().remove(&self.id);
    }
}
/// Starts `spec`; an iKataGo client gets its saved password from `passwords` in its arguments
/// here only, and is refused before it starts without one.
fn spawn(spec: &LaunchSpec, passwords: Option<&dyn PasswordPort>) -> Result<Process, String> {
    if ENDING.load(Ordering::Acquire) {
        return Err("Application is exiting".into());
    }
    let spec = ikatago::launch_spec(spec, passwords).map_err(|refusal| refusal.to_string())?;
    let secrets = ikatago::Secrets::of(&spec);
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = &spec.working_dir {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
        if !spec.library_dirs.is_empty() {
            let mut paths = spec.library_dirs.clone();
            paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
            cmd.env("PATH", std::env::join_paths(paths).map_err(|e| e.to_string())?);
        }
    }
    let child = Arc::new(Mutex::new(cmd.spawn().map_err(|e| e.to_string())?));
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut children = registry().lock().unwrap();
    if ENDING.load(Ordering::Acquire) {
        let mut c = child.lock().unwrap();
        let _ = c.kill();
        let _ = c.wait();
        return Err("Application is exiting".into());
    }
    children.insert(id, child.clone());
    Ok(Process { id, child, secrets })
}
/// Called on every application exit path; returns only after helper processes are reaped.
pub fn shutdown() {
    ENDING.store(true, Ordering::Release);
    let children: Vec<_> = registry().lock().unwrap().values().cloned().collect();
    for child in children {
        let mut c = child.lock().unwrap();
        let _ = c.kill();
        let _ = c.wait();
    }
}
fn lines(mut reader: impl Read, tx: mpsc::Sender<String>) {
    let mut buffer = [0; 8192];
    let mut pending = Vec::new();
    loop {
        let n = match reader.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        for byte in &buffer[..n] {
            if matches!(*byte, b'\r' | b'\n') {
                if !pending.is_empty() {
                    let _ = tx.send(String::from_utf8_lossy(&pending).into_owned());
                    pending.clear();
                }
            } else if pending.len() < 65536 {
                pending.push(*byte);
            }
        }
    }
    if !pending.is_empty() {
        let _ = tx.send(String::from_utf8_lossy(&pending).into_owned());
    }
}
fn collect(
    spec: &LaunchSpec,
    passwords: Option<&dyn PasswordPort>,
    cancel: &AtomicBool,
    timeout: Duration,
    mut progress: impl FnMut(&str),
) -> Result<String, String> {
    if cancel.load(Ordering::Acquire) || ENDING.load(Ordering::Acquire) {
        return Err("AutoSetup.benchmarkCancelled".into());
    }
    let process = spawn(spec, passwords)?;
    let (stdout, stderr) = {
        let mut c = process.child.lock().unwrap();
        (
            c.stdout.take().ok_or("Missing stdout")?,
            c.stderr.take().ok_or("Missing stderr")?,
        )
    };
    let (tx, rx) = mpsc::channel();
    let tx2 = tx.clone();
    let a = std::thread::spawn(move || lines(stdout, tx));
    let b = std::thread::spawn(move || lines(stderr, tx2));
    let start = Instant::now();
    let mut output = String::new();
    let status = loop {
        if cancel.load(Ordering::Acquire) || ENDING.load(Ordering::Acquire) {
            return Err("AutoSetup.benchmarkCancelled".into());
        }
        if start.elapsed() > timeout {
            return Err("AutoSetup.benchmarkFailed".into());
        }
        if let Ok(line) = rx.recv_timeout(Duration::from_millis(30)) {
            progress(&process.secrets.mask(&line));
            if output.len() < 16 * 1024 * 1024 {
                output.push_str(&line);
                output.push('\n');
            }
        }
        if let Some(status) = process.child.lock().unwrap().try_wait().map_err(|e| e.to_string())? {
            break status;
        }
    };
    let _ = a.join();
    let _ = b.join();
    for line in rx {
        progress(&process.secrets.mask(&line));
        if output.len() < 16 * 1024 * 1024 {
            output.push_str(&line);
            output.push('\n');
        }
    }
    if !status.success() {
        return Err("AutoSetup.benchmarkFailed".into());
    }
    Ok(output)
}
fn start(app: AppHandle, shared: State, job: BenchmarkJob) {
    std::thread::spawn(move || {
        let result = if job.experimental {
            run_experimental(&app, &shared, &job)
        } else {
            run_official(&app, &shared, &job)
        };
        shared.workbench.lock().unwrap().complete_benchmark(job.id, result);
        crate::publish(&app, &shared);
    });
}
fn run_official(app: &AppHandle, shared: &State, job: &BenchmarkJob) -> Result<Observation, String> {
    let apple = cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && shared
            .workbench
            .lock()
            .unwrap()
            .config()
            .engine
            .engines
            .iter()
            .any(|p| {
                p.command == job.target.command
                    && p.managed
                        .as_ref()
                        .is_some_and(|m| m.asset_id == "macos-arm64" && m.command == p.command)
            });
    let identity = if apple {
        let hardware = apple_identity(&job.cancel)?;
        let digest = tuning::apple_fingerprint(&job.target.command, &job.target.launch, &hardware, true)?;
        Some((hardware, digest))
    } else {
        None
    };
    let passwords = ikatago_passwords(app);
    let output = collect(
        &job.target.benchmark(5),
        Some(&*passwords),
        &job.cancel,
        Duration::from_secs(30 * 60),
        |line| {
            if shared.workbench.lock().unwrap().benchmark_progress(job.id, line) {
                crate::publish(app, shared);
            }
        },
    )?;
    let mut observation = benchmark::parse(&output, 0);
    if let Some((hardware, digest)) = identity {
        observation.apple_hardware = Some(hardware);
        observation.apple_fingerprint = Some(digest);
    }
    Ok(observation)
}
/// Startup opt-in: delay, then wait up to Java's 45 seconds for the foreground to be ready.
pub fn startup(app: AppHandle, shared: State) {
    std::thread::spawn(move || {
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            let hardware = apple_identity(&AtomicBool::new(false)).ok();
            shared.workbench.lock().unwrap().set_apple_hardware(hardware);
            // A changed identity restarts an Apple-tuned foreground engine through a launch check.
            crate::check_launches(&app, &shared);
        }
        let apple = cfg!(all(target_os = "macos", target_arch = "aarch64"));
        let deadline = Instant::now() + Duration::from_secs(45);
        while !ENDING.load(Ordering::Acquire) && Instant::now() < deadline {
            let ready = shared.workbench.lock().unwrap().startup_engine_ready();
            if ready {
                std::thread::sleep(Duration::from_secs(if apple { 8 } else { 3 }));
                if ENDING.load(Ordering::Acquire) {
                    return;
                }
                let probe = shared.workbench.lock().unwrap().startup_apple_probe();
                let apple_match = probe.map(|(profile, roots, hardware)| {
                    let matched = tuning::apple_profile_matches(&profile, &roots, &hardware);
                    (profile.id, profile.command, matched)
                });
                let job = shared.workbench.lock().unwrap().begin_startup_benchmark(apple_match);
                if let Some(job) = job {
                    crate::publish(&app, &shared);
                    start(app, shared, job);
                }
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}
fn api_error(s: impl Into<String>) -> ApiError {
    ApiError::new(ErrorKind::InvalidArgument, s)
}
fn result(result: TuningResult) -> Result<CommandResult, ApiError> {
    Ok(CommandResult::Tuning { result })
}
/// A native file chooser owned by `owner`, the window that asked for it. On Windows it stays above
/// that window and disables it while open, like Java's choosers owned by their dialog, so the next
/// chooser of a sequence cannot open behind it. macOS would turn it into a sheet and GTK ignores
/// the owner, so they keep their unowned chooser. No owner (acceptance automation): unowned.
fn chooser(app: &AppHandle, owner: Option<&Window>) -> FileDialogBuilder<Wry> {
    let builder = app.dialog().file();
    match owner {
        Some(window) if cfg!(windows) => builder.set_parent(window),
        _ => builder,
    }
}
fn picked(builder: FileDialogBuilder<Wry>) -> Option<String> {
    builder
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned())
}
/// The filter of KataGo and KataGomo weight choosers.
fn weight_filter(builder: FileDialogBuilder<Wry>) -> FileDialogBuilder<Wry> {
    builder.add_filter("*.bin.gz / *.txt.gz / *.onnx", &["gz", "onnx"])
}
/// The filter of KataGo config choosers.
fn config_filter(builder: FileDialogBuilder<Wry>) -> FileDialogBuilder<Wry> {
    builder.add_filter("*.cfg", &["cfg"])
}
/// Scan's executable chooser (GetEngineLine): on Windows programs (*.exe, *.bat) first and every
/// file second; elsewhere programs have no extension, so every file.
fn executable(app: &AppHandle, owner: Option<&Window>, text: &ScanChooserText) -> Option<String> {
    let builder = chooser(app, owner).set_title(&text.engine);
    picked(if cfg!(windows) {
        builder
            .add_filter(&text.engine_filter, &["exe", "bat"])
            .add_filter(&text.all_files, &["*"])
    } else {
        builder
    })
}
fn selected(shared: &State, id: &str) -> Result<(String, LaunchSpec), ApiError> {
    shared.workbench.lock().unwrap().gtp_configuration_target(id)
}
/// The iKataGo passwords engine processes started here get ([`ikatago::launch_spec`]).
fn ikatago_passwords(app: &AppHandle) -> Arc<crate::ikatago::Adapter> {
    app.state::<Arc<crate::ikatago::Adapter>>().inner().clone()
}
/// `owner`: the window whose request this is; the choosers it opens are owned by it.
pub async fn dispatch(
    app: AppHandle,
    shared: State,
    op: TuningCommand,
    owner: Option<Window>,
) -> Result<CommandResult, ApiError> {
    match op {
        TuningCommand::Refresh => {
            // Java reads the benchmark target's model header off the UI thread for the B11 notice.
            let unread = shared.workbench.lock().unwrap().unread_weight_headers();
            let headers = tauri::async_runtime::spawn_blocking(move || {
                unread
                    .into_iter()
                    .filter_map(|path| {
                        let name = lizzie_core::resources::read_weight_model_name(std::path::Path::new(&path))?;
                        Some((path, name))
                    })
                    .collect::<BTreeMap<_, _>>()
            })
            .await
            .map_err(|e| api_error(e.to_string()))?;
            shared.workbench.lock().unwrap().record_weight_headers(headers);
            crate::publish(&app, &shared);
            result(TuningResult::Done)
        }
        TuningCommand::SetStartupBenchmark { enabled } => {
            shared.workbench.lock().unwrap().set_startup_benchmark(enabled)?;
            crate::publish(&app, &shared);
            result(TuningResult::Done)
        }
        TuningCommand::StartBenchmark {
            engine_id,
            experimental,
        } => {
            let job = shared
                .workbench
                .lock()
                .unwrap()
                .begin_benchmark(&engine_id, experimental)?;
            let task_id = job.id;
            crate::publish(&app, &shared);
            start(app, shared, job);
            result(TuningResult::Started { task_id })
        }
        TuningCommand::StopBenchmark => {
            shared.workbench.lock().unwrap().stop_benchmark();
            crate::publish(&app, &shared);
            result(TuningResult::Done)
        }
        TuningCommand::DismissStartupNotice { task_id } => {
            shared.workbench.lock().unwrap().dismiss_startup_notice(task_id);
            crate::publish(&app, &shared);
            result(TuningResult::Done)
        }
        TuningCommand::SetThreadSource { engine_id, source } => {
            shared.workbench.lock().unwrap().set_thread_source(&engine_id, source)?;
            crate::publish(&app, &shared);
            result(TuningResult::Done)
        }
        TuningCommand::RestoreMeasured { engine_id } => {
            shared.workbench.lock().unwrap().restore_measured_tuning(&engine_id)?;
            crate::publish(&app, &shared);
            result(TuningResult::Done)
        }
        TuningCommand::InspectGtpConfiguration { engine_id } => tauri::async_runtime::spawn_blocking(move || {
            let (_, spec) = selected(&shared, &engine_id)?;
            let mut session = GtpSession::open(&spec, &*ikatago_passwords(&app)).map_err(api_error)?;
            let schema = gtp_config::inspect(&mut session).map_err(api_error)?;
            result(TuningResult::GtpSchema { engine_id, schema })
        })
        .await
        .map_err(|e| api_error(e.to_string()))?,
        TuningCommand::SaveGtpConfiguration {
            engine_id,
            configuration,
        } => tauri::async_runtime::spawn_blocking(move || {
            let (command, spec) = selected(&shared, &engine_id)?;
            if configuration.protocol != "zengtp-config" {
                return Err(api_error("Unsupported GTP configuration protocol"));
            }
            let mut session = GtpSession::open(&spec, &*ikatago_passwords(&app)).map_err(api_error)?;
            let saved = gtp_config::apply(&mut session, &configuration.profile).map_err(api_error)?;
            shared
                .workbench
                .lock()
                .unwrap()
                .save_gtp_configuration(&engine_id, &command, saved)?;
            crate::publish(&app, &shared);
            result(TuningResult::Done)
        })
        .await
        .map_err(|e| api_error(e.to_string()))?,
        TuningCommand::ScanIkatago {
            platform,
            user_name,
            password,
            text,
        } => tauri::async_runtime::spawn_blocking(move || {
            if !matches!(platform.as_str(), "colab" | "all") {
                return Err(api_error("Invalid ikatago platform"));
            }
            let Some(exe) = executable(&app, owner.as_ref(), &text) else {
                return result(TuningResult::Cancelled);
            };
            if [&user_name, &password].iter().any(|s| s.contains(['\r', '\n', '"'])) {
                return Err(api_error("Invalid ikatago credentials"));
            }
            let password = ikatago_passwords(&app).stage(&user_name, &password);
            result(TuningResult::IkatagoScanned {
                command: ikatago::scan_command(&exe, &platform, &user_name),
                password,
            })
        })
        .await
        .map_err(|e| api_error(e.to_string()))?,
        TuningCommand::IkatagoPasswordState { command } => {
            let Some(saved) = ikatago::parse(&command).filter(|c| c.is_saved()) else {
                return result(TuningResult::Done);
            };
            let user_name = saved.user_name().map(String::from);
            let state = match &user_name {
                Some(user_name) => ikatago_passwords(&app).state(user_name),
                None => lizzie_core::api::SshPasswordState::None,
            };
            result(TuningResult::IkatagoPassword { user_name, state })
        }
        TuningCommand::SettleIkatagoPassword { user_name, keep } => {
            let state = ikatago_passwords(&app).settle(&user_name, keep);
            result(TuningResult::IkatagoPassword { user_name: Some(user_name), state })
        }
        TuningCommand::Scan {
            engine_type,
            analysis,
            text,
        } => tauri::async_runtime::spawn_blocking(move || {
            let owner = owner.as_ref();
            let Some(exe) = executable(&app, owner, &text) else {
                return result(TuningResult::Cancelled);
            };
            let q = |s: &str| format!("\"{}\"", s);
            let command = match engine_type.as_str() {
                "KataGo" | "KataGomo" => {
                    let weight = chooser(&app, owner).set_title(&text.weight);
                    let Some(model) = picked(weight_filter(weight)) else {
                        return result(TuningResult::Cancelled);
                    };
                    let config = chooser(&app, owner).set_title(&text.config);
                    let Some(config) = picked(config_filter(config)) else {
                        return result(TuningResult::Cancelled);
                    };
                    if analysis {
                        format!(
                            "{} analysis -model {} -config {} -quit-without-waiting",
                            q(&exe),
                            q(&model),
                            q(&config)
                        )
                    } else {
                        format!("{} gtp -model {} -config {}", q(&exe), q(&model), q(&config))
                    }
                }
                "LeelaZero" => {
                    let weight = chooser(&app, owner).set_title(&text.weight);
                    let Some(model) = picked(weight.add_filter("*.gz", &["gz"])) else {
                        return result(TuningResult::Cancelled);
                    };
                    format!("{} -g -w {}", q(&exe), q(&model))
                }
                "ikatago" => return Err(api_error("ikatago requires platform and account selection")),
                _ => q(&exe),
            };
            result(TuningResult::Scanned { command })
        })
        .await
        .map_err(|e| api_error(e.to_string()))?,
        TuningCommand::ReplaceCommandFile { command, file, text } => tauri::async_runtime::spawn_blocking(move || {
            let owner = owner.as_ref();
            let current =
                command_line::named_file(&command, file).ok_or_else(|| api_error("product.commandFileMissing"))?;
            // The weights and config open where the current file is, when that folder exists.
            let folder = std::path::Path::new(&current.path)
                .parent()
                .filter(|d| d.is_absolute() && d.is_dir());
            let start = |title: &str| {
                let builder = chooser(&app, owner).set_title(title);
                match folder {
                    Some(folder) => builder.set_directory(folder),
                    None => builder,
                }
            };
            let path = match file {
                CommandFile::Program => executable(&app, owner, &text),
                CommandFile::Model => picked(weight_filter(start(&text.weight))),
                CommandFile::Config => picked(config_filter(start(&text.config))),
            };
            let Some(path) = path else {
                return result(TuningResult::Cancelled);
            };
            let command = command_line::replace_file(&command, file, &path).map_err(|e| {
                api_error(match e {
                    ReplaceError::NotFound => "product.commandFileMissing",
                    ReplaceError::Unrepresentable => "product.commandFileUnquotable",
                })
            })?;
            result(TuningResult::Scanned { command })
        })
        .await
        .map_err(|e| api_error(e.to_string()))?,
    }
}
struct GtpSession {
    process: Process,
    stdin: ChildStdin,
    rx: mpsc::Receiver<String>,
    next: u64,
}
impl GtpSession {
    fn open(spec: &LaunchSpec, passwords: &dyn PasswordPort) -> Result<Self, String> {
        let process = spawn(spec, Some(passwords))?;
        let (stdin, stdout, stderr) = {
            let mut c = process.child.lock().unwrap();
            (
                c.stdin.take().ok_or("Missing stdin")?,
                c.stdout.take().ok_or("Missing stdout")?,
                c.stderr.take().ok_or("Missing stderr")?,
            )
        };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            use std::io::{BufRead, BufReader};
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(s) => {
                        if tx.send(s).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut std::io::BufReader::new(stderr), &mut std::io::sink());
        });
        Ok(Self {
            process,
            stdin,
            rx,
            next: 0,
        })
    }
}
impl gtp_config::Session for GtpSession {
    fn request(&mut self, command: &str) -> Result<String, String> {
        self.next += 1;
        writeln!(self.stdin, "{} {command}", self.next)
            .and_then(|_| self.stdin.flush())
            .map_err(|e| e.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(12);
        let mut payload = String::new();
        let mut success = None;
        loop {
            let line = self
                .rx
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|_| "GTP configuration probe timed out")?;
            if success.is_none() {
                if let Some(rest) = line.strip_prefix('=').or_else(|| line.strip_prefix('?')) {
                    let rest = rest.trim_start();
                    let digits = rest.chars().take_while(char::is_ascii_digit).count();
                    if rest[..digits].parse::<u64>().ok() != Some(self.next) {
                        continue;
                    }
                    success = Some(line.starts_with('='));
                    payload.push_str(rest[digits..].trim_start());
                }
            } else if line.trim().is_empty() {
                return if success == Some(true) {
                    Ok(payload)
                } else {
                    Err(self.process.secrets.mask(&payload).into_owned())
                };
            } else {
                if !payload.is_empty() {
                    payload.push('\n');
                }
                payload.push_str(&line);
            }
        }
    }
}
impl Drop for GtpSession {
    fn drop(&mut self) {
        let _ = writeln!(self.stdin, "quit");
        let _ = self.stdin.flush();
        let _ = &self.process;
    }
}
fn run_experimental(app: &AppHandle, shared: &State, job: &BenchmarkJob) -> Result<Observation, String> {
    let hardware = apple_identity(&job.cancel)?;
    shared
        .workbench
        .lock()
        .unwrap()
        .set_apple_hardware(Some(hardware.clone()));
    let fingerprint = tuning::apple_fingerprint(&job.target.command, &job.target.launch, &hardware, false)?;
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64)
        & ((1u64 << 48) - 1);
    let memory = collect(
        &LaunchSpec {
            program: "/usr/sbin/sysctl".into(),
            args: vec!["-n".into(), "hw.memsize".into()],
            ..LaunchSpec::default()
        },
        None,
        &job.cancel,
        Duration::from_secs(3),
        |_| {},
    )?
    .trim()
    .parse::<u64>()
    .map_err(|_| "Unknown Apple memory")?;
    let model = job.target.environment["model"]["size"].as_u64().unwrap_or(0);
    let mut candidates = benchmark::apple_candidates(memory, model);
    benchmark::shuffle(&mut candidates, &mut seed);
    let passwords = ikatago_passwords(app);
    let mut smoke = Vec::new();
    for candidate in candidates {
        if job.cancel.load(Ordering::Acquire) {
            return Err("AutoSetup.benchmarkCancelled".into());
        }
        let mut spec = job.target.benchmark(5);
        spec.args = benchmark::apple_benchmark_args(&spec.args, &candidate, true);
        let output = collect(&spec, Some(&*passwords), &job.cancel, Duration::from_secs(600), |line| {
            shared
                .workbench
                .lock()
                .unwrap()
                .benchmark_progress(job.id, &format!("{} smoke: {line}", candidate.id));
            crate::publish(app, shared);
        });
        if let Ok(output) = output {
            let observation = benchmark::parse(&output, 6);
            if benchmark::apple_cell_valid(&candidate, &observation) {
                smoke.push((candidate, observation));
            }
        }
    }
    let mut shortlist = benchmark::apple_shortlist(smoke)?;
    benchmark::shuffle(&mut shortlist, &mut seed);
    let mut full = Vec::new();
    for candidate in shortlist {
        let mut spec = job.target.benchmark(5);
        spec.args = benchmark::apple_benchmark_args(&spec.args, &candidate, false);
        if let Ok(output) = collect(&spec, Some(&*passwords), &job.cancel, Duration::from_secs(1800), |line| {
            shared
                .workbench
                .lock()
                .unwrap()
                .benchmark_progress(job.id, &format!("{} full: {line}", candidate.id));
            crate::publish(app, shared);
        }) {
            let result = benchmark::parse(&output, 0);
            if benchmark::apple_cell_valid(&candidate, &result)
                && (!candidate.devices.contains(&100) || result.recommended_threads >= 2)
            {
                full.push((candidate, result));
            }
        }
    }
    let mut samples: BTreeMap<String, Vec<Observation>> = BTreeMap::new();
    for round in 0..3 {
        benchmark::shuffle(&mut full, &mut seed);
        for (candidate, official) in &full {
            let mut spec = job.target.benchmark(5);
            spec.args = benchmark::apple_benchmark_args(&spec.args, candidate, false);
            spec.args.retain(|s| s != "-s");
            spec.args
                .extend(["-t".into(), official.recommended_threads.to_string()]);
            if let Ok(output) = collect(&spec, Some(&*passwords), &job.cancel, Duration::from_secs(1800), |line| {
                shared.workbench.lock().unwrap().benchmark_progress(
                    job.id,
                    &format!("{} verification {}/3: {line}", candidate.id, round + 1),
                );
                crate::publish(app, shared);
            }) {
                let observation = benchmark::parse(&output, official.recommended_threads);
                if benchmark::apple_cell_valid(candidate, &observation) {
                    samples.entry(candidate.id.clone()).or_default().push(observation);
                }
            }
        }
    }
    let mut result = benchmark::apple_select(full, &samples)?;
    result.apple_hardware = Some(hardware);
    result.apple_fingerprint = Some(fingerprint);
    Ok(result)
}

/// Java `AppleSiliconHardwareProbe`: fixed facts, never an inferred chip or memory size.
fn apple_identity(cancel: &AtomicBool) -> Result<serde_json::Value, String> {
    let mut hardware = serde_json::Map::new();
    for (key, program, args) in [
        ("model", "/usr/sbin/sysctl", vec!["-n", "hw.model"]),
        ("chipName", "/usr/sbin/sysctl", vec!["-n", "machdep.cpu.brand_string"]),
        ("architecture", "/usr/sbin/sysctl", vec!["-n", "hw.machine"]),
        ("logicalCores", "/usr/sbin/sysctl", vec!["-n", "hw.logicalcpu"]),
        ("memoryBytes", "/usr/sbin/sysctl", vec!["-n", "hw.memsize"]),
        ("rosetta", "/usr/sbin/sysctl", vec!["-n", "sysctl.proc_translated"]),
        ("osBuild", "/usr/bin/sw_vers", vec!["-buildVersion"]),
    ] {
        let spec = LaunchSpec {
            program: program.into(),
            args: args.into_iter().map(String::from).collect(),
            ..LaunchSpec::default()
        };
        let value = collect(&spec, None, cancel, Duration::from_secs(3), |_| {});
        let value = if key == "rosetta" {
            value.unwrap_or_else(|_| "0".into())
        } else {
            value?
        };
        hardware.insert(key.into(), serde_json::Value::String(value.trim().to_string()));
    }
    Ok(serde_json::Value::Object(hardware))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::ikatago::Adapter;
    use crate::secrets::{Store, Vault};
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    /// A fake iKataGo client: it writes its arguments, one per line, to `args.txt` beside it.
    fn fake_client(dir: &Path) -> std::path::PathBuf {
        let program = dir.join("ikatago");
        std::fs::write(&program, "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$(dirname \"$0\")/args.txt.part\"\nmv \"$(dirname \"$0\")/args.txt.part\" \"$(dirname \"$0\")/args.txt\"\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    /// The GTP configuration inspection (`InspectGtpConfiguration`) as the shell runs it, without
    /// the window: the workbench's target for the entry (`selected`), then `GtpSession::open`. An
    /// iKataGo client gets its user name's saved password there; without one it is not started.
    #[test]
    fn the_gtp_configuration_start_gives_an_ikatago_client_its_saved_password() {
        let dir = tempfile::tempdir().unwrap();
        let program = fake_client(dir.path());
        let passwords = Adapter::new(Store::memory("tuning-test", Some(Vault::default())));
        let launcher = lizzie_core::engine::process::ProcessLauncher::new(Arc::new(|_, _| {}));
        let storage = lizzie_core::settings::Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data"));
        let mut workbench = lizzie_core::workbench::Workbench::new(storage, None, Box::new(launcher), Vec::new());
        workbench.set_ikatago_passwords(passwords.clone());
        let entry = lizzie_core::engine::profile::EngineProfile {
            name: "iKataGo".into(),
            command: format!("\"{}\" --platform colab --username \"Alice\" --password \"{{saved-password}}\"", program.display()),
            ..Default::default()
        };
        workbench
            .save_engine_settings(vec![entry], lizzie_core::engine::profile::EngineStartup::Empty)
            .unwrap();
        let id = workbench.config().engine.engines[0].id.clone();
        let args = dir.path().join("args.txt");

        // No password saved for Alice: refused before the client runs.
        assert!(workbench.gtp_configuration_target(&id).is_err());
        assert!(!args.exists());

        passwords.scan_write("Alice", "s3cret");
        let (_, spec) = workbench.gtp_configuration_target(&id).unwrap();
        let session = GtpSession::open(&spec, &*passwords).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !args.exists() {
            assert!(Instant::now() < deadline, "the client was not started");
            std::thread::sleep(Duration::from_millis(20));
        }
        drop(session);
        assert_eq!(
            std::fs::read_to_string(&args).unwrap().lines().collect::<Vec<_>>(),
            ["--platform", "colab", "--username", "Alice", "--password", "s3cret"]
        );
        assert_eq!(spec.args.last().map(String::as_str), Some("{saved-password}"), "the spec keeps the placeholder");
    }

    #[test]
    fn a_password_the_client_prints_reaches_neither_the_benchmark_output_nor_a_refused_answer() {
        let dir = tempfile::tempdir().unwrap();
        let program = fake_client(dir.path());
        let prints = "echo \"failed with password: $6 : refused\" >&2\nprintf '?1 login with %s refused\\n\\n' \"$6\"\n";
        std::fs::write(&program, format!("#!/bin/sh\n{prints}")).unwrap();
        let passwords = Adapter::new(Store::memory("tuning-print-test", Some(Vault::default())));
        passwords.scan_write("Alice", "a, tailZ");
        let spec = LaunchSpec {
            program: program.to_string_lossy().into_owned(),
            args: ["--platform", "colab", "--username", "Alice", "--password", "{saved-password}"].map(String::from).to_vec(),
            ..LaunchSpec::default()
        };
        let mut shown = Vec::new();
        collect(&spec, Some(&*passwords), &AtomicBool::new(false), Duration::from_secs(10), |line| shown.push(line.to_string())).unwrap();
        assert!(shown.iter().filter(|l| l.contains("refused")).count() == 2 && !shown.concat().contains("tailZ"), "{shown:?}");
        // Asked, it reads the request before it answers and ends.
        std::fs::write(&program, format!("#!/bin/sh\nread -r _\n{prints}")).unwrap();
        let answer = gtp_config::Session::request(&mut GtpSession::open(&spec, &*passwords).unwrap(), "name").unwrap_err();
        assert!(answer.contains("refused") && !answer.contains("tailZ"), "{answer}");
    }
}
