//! iKataGo passwords kept apart from the settings, through the public `Workbench` operations and
//! the engine launcher: the saved command carries `--password "{saved-password}"`, the started
//! client gets the password its `--username` has in the credential port (a fake one here), and
//! the failure text, logs and settings only ever hold the placeholder. A start without a
//! password for the command is refused before any process exists, by the engine launcher and by
//! the shell's own starts for the GTP configuration (`gtp_configuration_target`, then
//! `ikatago::launch_spec` as the shell spawns it). The client is a fake `ikatago` program that
//! writes its arguments to a file.
#![cfg(unix)]

use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lizzie_core::api::{EngineFailureView, SshPasswordState};
use lizzie_core::diagnostics::Diagnostics;
use lizzie_core::engine::diagnosis::StartupDiagnosis;
use lizzie_core::engine::ikatago::{self, PasswordPort, StoreUnavailable, PLACEHOLDER};
use lizzie_core::engine::process::ProcessLauncher;
use lizzie_core::engine::profile::{EngineProfile, EngineStartup};
use lizzie_core::engine::runtime::{EngineInput, InstanceId};
use lizzie_core::settings::Storage;
use lizzie_core::workbench::Workbench;

/// The credential port with its passwords in memory.
#[derive(Default)]
struct Port(Mutex<HashMap<String, String>>);

impl Port {
    fn with(passwords: &[(&str, &str)]) -> Arc<Port> {
        let port = Port::default();
        for (user, password) in passwords {
            port.scan_write(user, password);
        }
        Arc::new(port)
    }
}

impl PasswordPort for Port {
    fn read(&self, user_name: &str) -> Option<String> {
        self.0.lock().unwrap().get(user_name).cloned()
    }
    fn scan_write(&self, user_name: &str, password: &str) -> SshPasswordState {
        self.0.lock().unwrap().insert(user_name.into(), password.into());
        SshPasswordState::Stored
    }
    fn migration_write(&self, _: &str, _: &str) -> Result<(), StoreUnavailable> {
        Err(StoreUnavailable)
    }
}

/// A fake client in its own folder, named `name` (it must start with `ikatago` to be one): it
/// writes its arguments, one per line, to `args.txt` beside it, says something on stderr and
/// exits with status 3.
fn fake_program(dir: &Path, folder: &str, name: &str) -> PathBuf {
    let folder = dir.join(folder);
    std::fs::create_dir_all(&folder).unwrap();
    let program = folder.join(name);
    std::fs::write(
        &program,
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$(dirname \"$0\")/args.txt\"\necho 'login refused' >&2\nexit 3\n",
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    program
}

/// The arguments the fake program at `program` received, once it has written them.
fn received(program: &Path) -> Vec<String> {
    let file = program.parent().unwrap().join("args.txt");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(text) = std::fs::read_to_string(&file) {
            if text.ends_with('\n') {
                return text.lines().map(String::from).collect();
            }
        }
        assert!(Instant::now() < deadline, "{} was not started", program.display());
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn started(program: &Path) -> bool {
    program.parent().unwrap().join("args.txt").exists()
}

fn command(program: &Path, user: Option<&str>, password: &str) -> String {
    let user = user.map(|u| format!(" --username \"{u}\"")).unwrap_or_default();
    format!("\"{}\" --platform colab{user} --password \"{password}\"", program.display())
}

/// The workbench with the real engine launcher, its output kept for [`Bench::failure`], and its
/// log lines.
struct Bench {
    wb: Workbench,
    inputs: Arc<Mutex<Vec<(InstanceId, EngineInput)>>>,
    log: Arc<Mutex<String>>,
}

fn bench(dir: &Path, port: Arc<Port>) -> Bench {
    let inputs: Arc<Mutex<Vec<(InstanceId, EngineInput)>>> = Arc::default();
    let sink = inputs.clone();
    let launcher = ProcessLauncher::new(Arc::new(move |id, input| sink.lock().unwrap().push((id, input))));
    let storage = Storage::in_dirs(&dir.join("config"), &dir.join("data"));
    let diagnostics = Diagnostics::new(storage.logs_dir.clone());
    let log: Arc<Mutex<String>> = Arc::default();
    let lines = log.clone();
    diagnostics.set_sink(Arc::new(move |_, text| {
        let mut log = lines.lock().unwrap();
        log.push_str(text);
        log.push('\n');
    }));
    let mut wb = Workbench::new(storage, None, Box::new(launcher), Vec::new());
    wb.set_diagnostics(diagnostics);
    wb.set_auto_quick_analyze(false).unwrap();
    wb.set_ikatago_passwords(port);
    Bench { wb, inputs, log }
}

impl Bench {
    fn save(&mut self, commands: &[String]) -> Vec<String> {
        let profiles = commands
            .iter()
            .enumerate()
            .map(|(i, command)| EngineProfile {
                name: format!("iKataGo {i}"),
                command: command.clone(),
                ..EngineProfile::default()
            })
            .collect();
        self.wb.save_engine_settings(profiles, EngineStartup::Default).unwrap();
        self.wb.config().engine.engines.iter().map(|p| p.id.clone()).collect()
    }

    /// Feeds what the processes printed to the workbench until an engine failure is shown.
    fn failure(&mut self) -> EngineFailureView {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let inputs: Vec<_> = std::mem::take(&mut *self.inputs.lock().unwrap());
            for (id, input) in inputs {
                self.wb.engine_input(id, input);
            }
            if let Some(failure) = self.wb.view(false).engine_failures.pop() {
                return failure;
            }
            assert!(Instant::now() < deadline, "no engine failure");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// What the shell starts for the GTP configuration of entry `id`: the saved command, and the
    /// arguments the process got, as `tuning.rs` spawns it.
    fn gtp_configuration_launch(&self, id: &str, port: &Port) -> (String, Vec<String>) {
        let (command, spec) = self.wb.gtp_configuration_target(id).expect("not refused");
        let spec = ikatago::launch_spec(&spec, Some(port)).expect("not refused");
        let status = std::process::Command::new(&spec.program).args(&spec.args).status().unwrap();
        assert_eq!(status.code(), Some(3));
        (command, received(Path::new(&spec.program)))
    }
}

/// Every file under `dir` (but the fake programs' folders) that holds `secret`.
fn files_holding(dir: &Path, secret: &str, programs: &[&Path]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        if programs.iter().any(|p| p.parent() == Some(&at)) {
            continue;
        }
        for entry in std::fs::read_dir(&at).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains(secret) {
                found.push(path);
            }
        }
    }
    found
}

#[test]
fn ikatago_commands_are_told_by_the_program_name_in_any_case_and_a_password_flag() {
    for program in ["/opt/ikatago", "C:\\iKataGo\\IKATAGO-1.4.0.exe", "ikatago-linux-x64", "/x/iKataGo"] {
        let line = format!("\"{program}\" --platform colab --username \"Bob\" --password \"typed pw\"");
        let parsed = ikatago::parse(&line).unwrap_or_else(|| panic!("{program}"));
        assert_eq!(parsed.user_name(), Some("Bob"));
        assert_eq!(parsed.typed_password(), "typed pw");
        assert!(!parsed.is_saved());
        let saved = parsed.saved();
        assert_eq!(
            saved,
            format!("\"{program}\" --platform colab --username \"Bob\" --password \"{PLACEHOLDER}\"")
        );
        assert!(ikatago::parse(&saved).unwrap().is_saved());
    }
    // Not iKataGo: another program with a password, the name only in a folder or inside the file
    // name, no password value.
    for line in [
        "/opt/katago gtp --password secret",
        "/opt/ikatago/katago gtp --password secret",
        "/opt/myikatago --password secret",
        "/opt/ikatago --platform colab --username Bob",
        "/opt/ikatago --username Bob --password",
    ] {
        assert_eq!(ikatago::parse(line), None, "{line}");
    }
    assert_eq!(
        ikatago::scan_command("/opt/ikatago", "colab", "Bob"),
        format!("\"/opt/ikatago\" --platform colab --username \"Bob\" --password \"{PLACEHOLDER}\"")
    );
}

#[test]
fn the_launched_client_gets_the_saved_password_while_the_failure_logs_and_settings_keep_the_placeholder() {
    let dir = tempfile::tempdir().unwrap();
    let secret = "s3cret-Alice";
    let mut bench = bench(dir.path(), Port::with(&[("Alice", secret)]));
    let program = fake_program(dir.path(), "client", "iKataGo");
    let saved = command(&program, Some("Alice"), PLACEHOLDER);
    bench.save(std::slice::from_ref(&saved));
    bench.wb.start_engines();

    let args = received(&program);
    assert_eq!(args, ["--platform", "colab", "--username", "Alice", "--password", secret]);
    let failure = bench.failure();
    // The saved command, through the log redaction that already masks any `--password` value.
    assert_eq!(failure.command, lizzie_core::sanitize::sanitize(&saved), "the failure shows the saved command");
    let shown = format!("{failure:?}");
    assert!(!shown.contains(secret), "{shown}");
    assert!(shown.contains("login refused"), "the client's output is shown: {shown}");
    let log = bench.log.lock().unwrap().clone();
    assert!(!log.is_empty(), "the failure was logged");
    assert!(!log.contains(secret), "{log}");
    assert_eq!(files_holding(dir.path(), secret, &[&program]), Vec::<PathBuf>::new());
}

#[test]
fn the_gtp_configuration_start_gets_the_saved_password_too() {
    let dir = tempfile::tempdir().unwrap();
    let port = Port::with(&[("Alice", "s3cret-Alice")]);
    let mut bench = bench(dir.path(), port.clone());
    let program = fake_program(dir.path(), "client", "ikatago");
    let saved = command(&program, Some("Alice"), PLACEHOLDER);
    let ids = bench.save(std::slice::from_ref(&saved));
    let (command, args) = bench.gtp_configuration_launch(&ids[0], &port);
    assert_eq!(command, saved, "the saved command is what the configuration is saved against");
    assert_eq!(args, ["--platform", "colab", "--username", "Alice", "--password", "s3cret-Alice"]);
}

#[test]
fn a_start_without_a_user_name_or_its_password_is_refused_before_the_process_exists() {
    for (user, expected, message) in [
        (None, StartupDiagnosis::IkatagoPasswordMissing { user_name: None }, "product.ikatagoUserNameMissing"),
        (
            Some("Bob"),
            StartupDiagnosis::IkatagoPasswordMissing { user_name: Some("Bob".into()) },
            "product.ikatagoPasswordMissing\nBob",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        // Alice's password is no password of Bob's, nor of a command without a user name.
        let mut bench = bench(dir.path(), Port::with(&[("Alice", "s3cret-Alice")]));
        let program = fake_program(dir.path(), "client", "ikatago");
        let ids = bench.save(&[command(&program, user, PLACEHOLDER)]);

        // The shell's start for the GTP configuration.
        let refused = bench.wb.gtp_configuration_target(&ids[0]).err().expect("refused");
        assert_eq!(refused.message, message);

        // The engine launcher.
        bench.wb.start_engines();
        let failure = bench.failure();
        assert_eq!(failure.diagnosis, Some(expected.clone()), "{user:?}");
        assert!(failure.during_startup);
        assert!(!started(&program), "{user:?}: no process was started");
        assert!(!format!("{failure:?}").contains("s3cret-Alice"));
    }
}

#[test]
fn other_programs_and_typed_passwords_start_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let port = Port::with(&[("Alice", "s3cret-Alice")]);
    let mut bench = bench(dir.path(), port.clone());
    let katago = fake_program(dir.path(), "katago", "katago");
    let typed = fake_program(dir.path(), "typed", "ikatago");
    let ids = bench.save(&[
        format!("\"{}\" gtp --username Alice --password \"{PLACEHOLDER}\"", katago.display()),
        command(&typed, Some("Alice"), "typed-password"),
    ]);
    let (_, args) = bench.gtp_configuration_launch(&ids[0], &port);
    assert_eq!(args, ["gtp", "--username", "Alice", "--password", PLACEHOLDER]);
    let (_, args) = bench.gtp_configuration_launch(&ids[1], &port);
    assert_eq!(args.last().map(String::as_str), Some("typed-password"));
}

#[test]
fn user_names_differing_only_in_case_get_their_own_passwords() {
    let dir = tempfile::tempdir().unwrap();
    let port = Port::with(&[("Alice", "upper-pw"), ("alice", "lower-pw")]);
    let mut bench = bench(dir.path(), port.clone());
    let upper = fake_program(dir.path(), "upper", "ikatago");
    let lower = fake_program(dir.path(), "lower", "ikatago");
    let ids = bench.save(&[command(&upper, Some("Alice"), PLACEHOLDER), command(&lower, Some("alice"), PLACEHOLDER)]);
    assert_eq!(bench.gtp_configuration_launch(&ids[0], &port).1.last().unwrap(), "upper-pw");
    assert_eq!(bench.gtp_configuration_launch(&ids[1], &port).1.last().unwrap(), "lower-pw");
}

#[test]
fn entries_of_one_user_name_share_its_password_and_keep_it_when_one_is_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let port = Port::with(&[("carol", "old-pw")]);
    let mut bench = bench(dir.path(), port.clone());
    let first = fake_program(dir.path(), "first", "ikatago");
    let second = fake_program(dir.path(), "second", "ikatago");
    let commands = [command(&first, Some("carol"), PLACEHOLDER), command(&second, Some("carol"), PLACEHOLDER)];
    let ids = bench.save(&commands);
    assert_eq!(bench.gtp_configuration_launch(&ids[0], &port).1.last().unwrap(), "old-pw");

    // Scanning again with the user name updates both entries.
    port.scan_write("carol", "new-pw");
    assert_eq!(bench.gtp_configuration_launch(&ids[0], &port).1.last().unwrap(), "new-pw");
    assert_eq!(bench.gtp_configuration_launch(&ids[1], &port).1.last().unwrap(), "new-pw");

    // Deleting the first entry keeps the password for the second.
    let kept: Vec<_> = bench.wb.config().engine.engines.iter().filter(|p| p.id == ids[1]).cloned().collect();
    bench.wb.save_engine_settings(kept, EngineStartup::Default).unwrap();
    assert_eq!(bench.wb.config().engine.engines.len(), 1);
    assert_eq!(bench.gtp_configuration_launch(&ids[1], &port).1.last().unwrap(), "new-pw");
}

/// Remote (SSH) engines: what the connector would run, captured at the launcher (as the SSH
/// connector receives it) without connecting anywhere.
#[derive(Clone, Default)]
struct Remotes(Arc<Mutex<Vec<String>>>);

struct Idle;
impl lizzie_core::engine::runtime::EngineIo for Idle {
    fn send(&mut self, _: &str) -> std::io::Result<()> {
        Ok(())
    }
    fn terminate(self: Box<Self>) {}
}

impl lizzie_core::engine::runtime::Launcher for Remotes {
    fn launch(
        &self,
        _: InstanceId,
        spec: &lizzie_core::engine::gtp::LaunchSpec,
    ) -> std::io::Result<Box<dyn lizzie_core::engine::runtime::EngineIo>> {
        self.0.lock().unwrap().push(spec.remote.as_ref().expect("a remote launch").command.clone());
        Ok(Box::new(Idle))
    }
}

fn remote_bench(dir: &Path, port: Arc<Port>, command: &str) -> (Workbench, Remotes) {
    let remotes = Remotes::default();
    let mut wb = Workbench::new(
        Storage::in_dirs(&dir.join("config"), &dir.join("data")),
        None,
        Box::new(remotes.clone()),
        Vec::new(),
    );
    wb.set_auto_quick_analyze(false).unwrap();
    wb.set_ikatago_passwords(port);
    let profile = EngineProfile {
        name: "remote iKataGo".into(),
        command: command.into(),
        ssh: Some(lizzie_core::engine::ssh::SshSettings {
            host: "gpu.example".into(),
            port: "22".into(),
            user: "go".into(),
            ..Default::default()
        }),
        ..EngineProfile::default()
    };
    wb.save_engine_settings(vec![profile], EngineStartup::Default).unwrap();
    wb.start_engines();
    (wb, remotes)
}

#[test]
fn a_remote_ikatago_entry_runs_with_its_saved_password_or_is_refused_before_connecting() {
    let saved = format!("~/ikatago --platform colab --username \"Alice\" --password \"{PLACEHOLDER}\"");
    let dir = tempfile::tempdir().unwrap();
    let (mut wb, remotes) = remote_bench(dir.path(), Port::with(&[("Alice", "pw with space")]), &saved);
    assert_eq!(
        *remotes.0.lock().unwrap(),
        ["~/ikatago --platform colab --username \"Alice\" --password \"pw with space\""],
        "the remote shell gets the password as one argument"
    );
    assert!(wb.view(false).engine_failures.is_empty());
    assert_eq!(wb.config().engine.engines[0].command, saved, "the saved command keeps the placeholder");

    // No password kept for Bob: refused before the connector runs anything.
    let dir = tempfile::tempdir().unwrap();
    let bob = format!("~/ikatago --platform colab --username Bob --password {PLACEHOLDER}");
    let (mut wb, remotes) = remote_bench(dir.path(), Port::with(&[("Alice", "pw")]), &bob);
    assert!(remotes.0.lock().unwrap().is_empty(), "nothing was run on the host");
    let failure = wb.view(false).engine_failures.pop().expect("a refusal");
    assert_eq!(failure.diagnosis, Some(StartupDiagnosis::IkatagoPasswordMissing { user_name: Some("Bob".into()) }));

    // Another remote program keeps its command as written.
    let dir = tempfile::tempdir().unwrap();
    let other = format!("~/katago gtp --username Alice --password {PLACEHOLDER}");
    let (_, remotes) = remote_bench(dir.path(), Port::with(&[("Alice", "pw")]), &other);
    assert_eq!(*remotes.0.lock().unwrap(), [other]);
}
