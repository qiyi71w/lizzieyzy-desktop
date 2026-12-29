//! iKataGo passwords kept apart from the settings, through the public `Workbench` operations and
//! the engine launcher: the saved command carries `--password "{saved-password}"`, the started
//! client gets the password its `--username` has in the credential port (a fake one here), and
//! the failure text, logs and settings only ever hold the placeholder. A start without a
//! password for the command is refused before any process exists, by the engine launcher and by
//! the shell's own starts for the GTP configuration (`gtp_configuration_target`; the shell's
//! spawn, which puts the password in, is tested in `src-tauri/src/tuning.rs`). Other tests here
//! read what such a start passes through `ikatago::launch_spec`. The client is a fake `ikatago`
//! program that writes its arguments to a file.
//!
//! Passwords typed into iKataGo commands (settings of an earlier version, a Java import, a
//! hand-written command) move into the credential store where it can keep them: when the settings
//! are read at start, when they are saved and when a Java import is applied. A move that fails
//! leaves its entry as it was, and a settings file that could not be written then is moved again at
//! the next start.
#![cfg(unix)]

#[path = "support/permissions.rs"]
mod permissions;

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
use lizzie_core::java_import::{self, JavaSource};
use lizzie_core::settings::{self, Config, MatchIdentity, Storage};
use lizzie_core::workbench::Workbench;

/// The credential port with its passwords in memory. `store` says whether the credential store is
/// there for a migration write, which still fails for the user names in `failing`; `watched` is a
/// file whose content each migration write records in `seen` (`None` while it does not exist).
#[derive(Default)]
struct Port {
    kept: Mutex<HashMap<String, String>>,
    store: bool,
    failing: Vec<&'static str>,
    watched: Option<PathBuf>,
    seen: Mutex<Vec<Option<String>>>,
}

impl Port {
    fn with(passwords: &[(&str, &str)]) -> Arc<Port> {
        Arc::new(Port::keeping(passwords))
    }

    fn keeping(passwords: &[(&str, &str)]) -> Port {
        let port = Port::default();
        for (user, password) in passwords {
            port.scan_write(user, password);
        }
        port
    }

    /// A port whose credential store is there, keeping `passwords` already.
    fn store(passwords: &[(&str, &str)], failing: &[&'static str]) -> Arc<Port> {
        Arc::new(Port { store: true, failing: failing.to_vec(), ..Port::keeping(passwords) })
    }
}

impl PasswordPort for Port {
    fn read(&self, user_name: &str) -> Option<String> {
        self.kept.lock().unwrap().get(user_name).cloned()
    }
    fn scan_write(&self, user_name: &str, password: &str) -> SshPasswordState {
        self.kept.lock().unwrap().insert(user_name.into(), password.into());
        SshPasswordState::Stored
    }
    fn migration_write(&self, user_name: &str, password: &str) -> Result<Option<String>, StoreUnavailable> {
        if let Some(file) = &self.watched {
            let content = match std::fs::read_to_string(file) {
                Ok(text) => Some(text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => panic!("{} could not be read: {e}", file.display()),
            };
            self.seen.lock().unwrap().push(content);
        }
        if !self.store || self.failing.contains(&user_name) {
            return Err(StoreUnavailable);
        }
        Ok(self.kept.lock().unwrap().insert(user_name.into(), password.into()))
    }
    fn migration_undo(&self, user_name: &str, previous: Option<&str>) {
        let mut kept = self.kept.lock().unwrap();
        match previous {
            Some(password) => kept.insert(user_name.into(), password.into()),
            None => kept.remove(user_name),
        };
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
    let saved = command(&program, Some("Alice"), "{saved-password}");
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
    assert!(bench.wb.diagnostics().finish());
    let logs = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data")).logs_dir;
    use lizzie_core::diagnostics::journal::{read, Channel, Event, Stage};
    assert!(read(&logs, Channel::Daily).unwrap().any(|s| s.unwrap().records.iter().any(|r| r.event == Event::Engine(Stage::Failed))));
    assert!(!log.contains(secret), "{log}");
    assert_eq!(files_holding(dir.path(), secret, &[&program]), Vec::<PathBuf>::new());
}

/// The client itself prints the password when its login fails (`failed to connect to … with
/// password: …`), whatever characters it holds; so may a GTP answer.
#[test]
fn a_password_the_client_prints_is_masked_whole_in_the_failure_the_console_and_the_logs() {
    for (secret, stored) in [
        ("plain-tailZ", true),
        ("two words tailZ", true),
        ("a,b;c&d}tailZ", true),
        ("it's \"quoted\" \\ tailZ", true),
        // Typed into the command and not taken by the store, the client gets it from there.
        ("typed, tailZ", false),
    ] {
        for answer in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let port = if stored { Port::with(&[("Alice", secret)]) } else { Port::store(&[], &["Alice"]) };
            let mut bench = bench(dir.path(), port);
            bench.wb.set_full_trace(true, None).unwrap();
            let program = fake_program(dir.path(), "client", "ikatago");
            let printed = if answer {
                "printf '?1 login with %s refused\\n\\n' \"$6\""
            } else {
                "echo \"DEBUG failed to connect to 192.0.2.1:22 with password: $6 : ssh: unable to authenticate\" >&2\necho \"note $6\""
            };
            std::fs::write(&program, format!("#!/bin/sh\n{printed}\nsleep 0.2\nexit 3\n")).unwrap();
            bench.save(&[command(&program, Some("Alice"), if stored { PLACEHOLDER } else { secret })]);
            bench.wb.start_engines();
            let failure = bench.failure();
            let shown = format!("{} {}", failure.message, failure.output.join("\n"));
            assert!(shown.contains(if answer { "refused" } else { "unable to authenticate" }), "{shown}");
            let console: Vec<_> = bench.wb.console_since(0).into_iter().map(|l| l.text).collect();
            assert!(!console.is_empty());
            let log = bench.log.lock().unwrap().clone();
            for text in [&shown, &console.join("\n"), &log] {
                assert!(!text.contains("tailZ"), "{secret}: {text}");
            }
            assert!(bench.wb.diagnostics().finish());
            let files = files_holding(&dir.path().join("data"), "tailZ", &[]);
            assert!(files.is_empty(), "{secret}: {files:?}");
        }
    }
}

#[test]
fn the_gtp_configuration_start_is_given_the_saved_command() {
    let dir = tempfile::tempdir().unwrap();
    let port = Port::with(&[("Alice", "s3cret-Alice")]);
    let mut bench = bench(dir.path(), port.clone());
    let program = fake_program(dir.path(), "client", "ikatago");
    let saved = command(&program, Some("Alice"), PLACEHOLDER);
    let ids = bench.save(std::slice::from_ref(&saved));
    // What the shell spawns for the GTP configuration (`tuning.rs` puts the password in there).
    let (command, spec) = bench.wb.gtp_configuration_target(&ids[0]).expect("not refused");
    assert_eq!(command, saved, "the saved command is what the configuration is saved against");
    assert_eq!(spec.args, ["--platform", "colab", "--username", "Alice", "--password", "{saved-password}"]);
    assert!(!started(&program), "nothing started yet");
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

        let result = bench.wb.engine_match(lizzie_core::api::MatchCommand::Start {
            settings: Default::default(),
            session: lizzie_core::api::MatchSessionSettings { kind: lizzie_core::api::GameKind::Genmove, ..Default::default() },
            first_engine: ids[0].clone(),
            second_engine: ids[0].clone(),
        }).unwrap();
        assert!(matches!(result, lizzie_core::api::CommandResult::Refused { .. }));
        let view = bench.wb.view(false);
        let [notice] = view.match_notices.as_slice() else { panic!("{:?}", view.match_notices) };
        assert_eq!(notice.message_key, if user.is_some() { "matchIkaPassword" } else { "matchIkaUser" });
        assert_eq!(notice.arguments, ["1", "iKataGo 0"]);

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
    assert_eq!(args, ["gtp", "--username", "Alice", "--password", "{saved-password}"]);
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

#[test]
fn a_password_a_remote_client_prints_is_masked_as_the_host_shell_gave_it() {
    let secret = "a$b, tailZ";
    // Saved, also with the program's name quoted in part, and written for the host's shell with
    // tabs, which starts as written.
    for saved in [
        format!("~/ikatago --platform colab --username \"Alice\" --password \"{PLACEHOLDER}\""),
        format!("~/ika\"tago\" --platform colab --username \"Alice\" --password \"{PLACEHOLDER}\""),
        "~/ikatago\t--platform\tcolab\t--username\tAlice\t--password\t\"a\\$b, tailZ\"".to_string(),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (mut wb, remotes) = remote_bench(dir.path(), Port::with(&[("Alice", secret)]), &saved);
        assert!(remotes.0.lock().unwrap()[0].ends_with("\"a\\$b, tailZ\""));
        wb.engine_input(1, EngineInput::Stderr(format!("DEBUG failed to connect to h with password: {secret} : refused")));
        wb.engine_input(1, EngineInput::Exited(Some(1)));
        let failure = wb.view(false).engine_failures.pop().expect("a failure");
        assert!(failure.output.iter().any(|l| l.contains("refused")), "{failure:?}");
        assert!(!format!("{:?} {:?}", failure.output, wb.console_since(0)).contains("tailZ"), "{failure:?}");
    }
}

#[test]
fn a_password_in_a_successful_answer_reaches_no_log() {
    let dir = tempfile::tempdir().unwrap();
    let mut bench = bench(dir.path(), Port::with(&[("Alice", "a, tailZ")]));
    let program = fake_program(dir.path(), "client", "ikatago");
    let answers = "while read -r id name rest; do case $name in\n\
        name) echo \"=$id KataGo\";;\nversion) echo \"=$id 1.16.4 for $1\";;\nclear_board) exit 3;;\n*) echo \"=$id\";;\nesac; echo; done\n";
    std::fs::write(&program, format!("#!/bin/sh\nset -- \"$6\"\n{answers}")).unwrap();
    bench.save(&[command(&program, Some("Alice"), PLACEHOLDER)]);
    bench.wb.start_engines();
    bench.failure();
    let mut log: Vec<_> = bench.wb.take_logs().into_iter().map(|l| l.text).collect();
    log.push(bench.log.lock().unwrap().clone());
    let log = log.join("\n");
    assert!(!log.contains("tailZ"), "{log}");
    assert!(bench.wb.diagnostics().finish());
    assert!(files_holding(&dir.path().join("data"), "tailZ", &[]).is_empty());
}

/// Settings as an earlier version (or a hand edit) left them, written before the workbench starts:
/// an entry `entry-<i>` named `iKataGo <i>` per command, the first the default, and the 引擎对战
/// sides naming the first entry and the last. Automatic quick analysis is off, as [`bench`] sets
/// it, so that starting saves nothing by itself. Returns the settings written.
fn write_settings(dir: &Path, commands: &[String]) -> Config {
    let storage = Storage::in_dirs(&dir.join("config"), &dir.join("data"));
    let mut config = Config::default();
    config.record.auto_quick_analyze_on_load = false;
    config.engine.engines = commands
        .iter()
        .enumerate()
        .map(|(i, command)| EngineProfile {
            id: format!("entry-{i}"),
            name: format!("iKataGo {i}"),
            command: command.clone(),
            is_default: i == 0,
            ..EngineProfile::default()
        })
        .collect();
    let side = |i: usize| MatchIdentity { commands: commands[i].clone(), name: format!("iKataGo {i}"), ..MatchIdentity::default() };
    config.matches.first = side(0);
    config.matches.second = side(commands.len() - 1);
    settings::save_config(&storage.config_file, &config, &storage.resources_dir).unwrap();
    saved_settings(dir)
}

/// What the settings file holds now.
fn saved_settings(dir: &Path) -> Config {
    let file = Storage::in_dirs(&dir.join("config"), &dir.join("data")).config_file;
    serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
}

fn commands(config: &Config) -> Vec<&str> {
    config.engine.engines.iter().map(|p| p.command.as_str()).collect()
}

fn sides(config: &Config) -> [&str; 2] {
    [config.matches.first.commands.as_str(), config.matches.second.commands.as_str()]
}

/// The entries the 引擎对战 settings select, by position in the engine list.
fn selected(wb: &mut Workbench) -> [u32; 2] {
    let matches = wb.view(false).settings.matches;
    [matches.first_engine, matches.second_engine].map(|entry| entry.expect("a chosen entry"))
}

#[test]
fn a_password_in_the_settings_read_at_start_moves_to_the_store_and_the_match_sides_follow() {
    let dir = tempfile::tempdir().unwrap();
    let client = fake_program(dir.path(), "client", "ikatago");
    let katago = fake_program(dir.path(), "katago", "katago");
    let typed = command(&client, Some("Alice"), "typed-Alice-pw");
    // Another program's password is not an iKataGo password: it stays where it is.
    let other = format!("\"{}\" gtp --username Alice --password other-pw", katago.display());
    write_settings(dir.path(), &[typed.clone(), other.clone()]);

    let port = Port::store(&[], &[]);
    let mut bench = bench(dir.path(), port.clone());
    let saved = command(&client, Some("Alice"), PLACEHOLDER);
    assert_eq!(port.read("Alice").as_deref(), Some("typed-Alice-pw"), "the store holds the password");
    assert_eq!(commands(bench.wb.config()), [saved.as_str(), other.as_str()]);
    assert_eq!(sides(bench.wb.config()), [saved.as_str(), other.as_str()], "the sides name the same commands");
    assert_eq!(selected(&mut bench.wb), [0, 1], "the match still selects the original entries");
    // The settings file holds the moved commands and sides once the start has read them.
    let on_disk = saved_settings(dir.path());
    assert_eq!(commands(&on_disk), [saved.as_str(), other.as_str()]);
    assert_eq!(sides(&on_disk), [saved.as_str(), other.as_str()]);
    // A later settings save keeps it so.
    bench.wb.set_auto_quick_analyze(true).unwrap();
    bench.wb.set_auto_quick_analyze(false).unwrap();
    assert_eq!(files_holding(dir.path(), "typed-Alice-pw", &[&client, &katago]), Vec::<PathBuf>::new());
    assert_eq!(sides(&saved_settings(dir.path())), [saved.as_str(), other.as_str()]);
    assert!(!files_holding(dir.path(), "other-pw", &[&client, &katago]).is_empty());
    assert_eq!(port.read("Alice").as_deref(), Some("typed-Alice-pw"), "the other program's password moved nothing");

    // The client started from the entry gets the password.
    bench.wb.start_engines();
    assert_eq!(received(&client), ["--platform", "colab", "--username", "Alice", "--password", "typed-Alice-pw"]);
}

#[test]
fn a_password_typed_into_a_saved_engine_list_moves_to_the_store() {
    let dir = tempfile::tempdir().unwrap();
    let port = Port::store(&[], &[]);
    let mut bench = bench(dir.path(), port.clone());
    let client = fake_program(dir.path(), "client", "ikatago");
    bench.save(&[command(&client, Some("Bob"), "typed-Bob-pw")]);
    let saved = command(&client, Some("Bob"), PLACEHOLDER);
    assert_eq!(commands(bench.wb.config()), [saved.as_str()]);
    assert_eq!(commands(&saved_settings(dir.path())), [saved.as_str()]);
    assert_eq!(port.read("Bob").as_deref(), Some("typed-Bob-pw"));
    assert_eq!(files_holding(dir.path(), "typed-Bob-pw", &[&client]), Vec::<PathBuf>::new());

    bench.wb.start_engines();
    assert_eq!(received(&client).last().map(String::as_str), Some("typed-Bob-pw"));
}

#[test]
fn the_typed_password_replaces_the_stored_one_and_the_later_entry_of_a_user_name_wins() {
    let dir = tempfile::tempdir().unwrap();
    let first = fake_program(dir.path(), "first", "ikatago");
    let second = fake_program(dir.path(), "second", "ikatago");
    write_settings(
        dir.path(),
        &[command(&first, Some("Carol"), "first-pw"), command(&second, Some("Carol"), "second-pw")],
    );
    let port = Port::store(&[("Carol", "stored-pw")], &[]);
    let mut bench = bench(dir.path(), port.clone());
    assert_eq!(port.read("Carol").as_deref(), Some("second-pw"));
    let saved = [command(&first, Some("Carol"), PLACEHOLDER), command(&second, Some("Carol"), PLACEHOLDER)];
    assert_eq!(commands(bench.wb.config()), [saved[0].as_str(), saved[1].as_str()]);
    assert_eq!(selected(&mut bench.wb), [0, 1]);
    let (_, args) = bench.gtp_configuration_launch("entry-0", &port);
    assert_eq!(args.last().map(String::as_str), Some("second-pw"));
}

#[test]
fn a_failed_store_write_leaves_its_entry_its_side_and_the_settings_file_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let alice = fake_program(dir.path(), "alice", "ikatago");
    let bob = fake_program(dir.path(), "bob", "ikatago");
    let typed = [command(&alice, Some("Alice"), "alice-pw"), command(&bob, Some("Bob"), "bob-pw")];
    let written = write_settings(dir.path(), &typed);

    // Bob's write fails: Alice's entry moves, Bob's stays as written and nothing of his is kept.
    let port = Port::store(&[], &["Bob"]);
    let mut bench = bench(dir.path(), port.clone());
    let alice_saved = command(&alice, Some("Alice"), PLACEHOLDER);
    for config in [bench.wb.config(), &saved_settings(dir.path())] {
        assert_eq!(commands(config), [alice_saved.as_str(), typed[1].as_str()]);
        assert_eq!(sides(config), [alice_saved.as_str(), typed[1].as_str()]);
        assert_eq!(config.engine.engines[1], written.engine.engines[1]);
        assert_eq!(config.matches.second, written.matches.second);
    }
    assert_eq!(port.read("Bob"), None, "not kept for this run either");
    assert_eq!(selected(&mut bench.wb), [0, 1]);
    let (_, args) = bench.gtp_configuration_launch("entry-1", &port);
    assert_eq!(args.last().map(String::as_str), Some("bob-pw"), "the entry starts as before");
}

#[test]
fn a_start_whose_only_store_write_is_refused_leaves_the_settings_file_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let client = fake_program(dir.path(), "client", "ikatago");
    write_settings(dir.path(), &[command(&client, Some("Bob"), "bob-pw")]);
    let file = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data")).config_file;
    let before = std::fs::read(&file).unwrap();
    let port = Port::store(&[], &["Bob"]);
    let _bench = bench(dir.path(), port.clone());
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(port.read("Bob"), None);
}

#[test]
fn without_the_credential_store_typed_passwords_stay_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let client = fake_program(dir.path(), "client", "ikatago");
    let typed = command(&client, Some("Alice"), "alice-pw");
    let written = write_settings(dir.path(), std::slice::from_ref(&typed));
    let port = Port::with(&[]);
    let mut bench = bench(dir.path(), port.clone());
    assert_eq!((&bench.wb.config().engine.engines, &bench.wb.config().matches), (&written.engine.engines, &written.matches));
    // A save, of the engine list too, writes them as they are.
    bench.save(std::slice::from_ref(&typed));
    bench.wb.set_auto_quick_analyze(true).unwrap();
    bench.wb.set_auto_quick_analyze(false).unwrap();
    let saved = saved_settings(dir.path());
    assert_eq!(commands(&saved), [typed.as_str()]);
    assert_eq!(saved.matches, written.matches);
    assert_eq!(port.read("Alice"), None, "not kept for this run");
    bench.wb.start_engines();
    assert_eq!(received(&client).last().map(String::as_str), Some("alice-pw"));
}

#[test]
fn when_the_settings_cannot_be_written_after_the_store_write_the_next_start_moves_the_password_again() {
    let dir = tempfile::tempdir().unwrap();
    let client = fake_program(dir.path(), "client", "ikatago");
    let typed = command(&client, Some("Dave"), "dave-pw");
    write_settings(dir.path(), std::slice::from_ref(&typed));
    let settings_dir = dir.path().join("config");
    let before = std::fs::read(settings_dir.join("config.json")).unwrap();
    std::fs::set_permissions(&settings_dir, std::fs::Permissions::from_mode(0o555)).unwrap();

    let port = Port::store(&[], &[]);
    let mut first_run = permissions::obeying_permissions(|| bench(dir.path(), port.clone()));
    std::fs::set_permissions(&settings_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    let warning = first_run.wb.view(true).migration_save_error.unwrap();
    assert!(warning.starts_with("product.settingsSaveFailed"));
    assert!(!warning.contains("dave-pw"));
    assert!(first_run.wb.view(false).migration_save_error.is_none());
    assert_eq!(std::fs::read(settings_dir.join("config.json")).unwrap(), before, "the settings file could not change");
    assert_eq!(port.read("Dave").as_deref(), Some("dave-pw"));
    // This run starts the entry with the password.
    let (_, args) = first_run.gtp_configuration_launch("entry-0", &port);
    assert_eq!(args.last().map(String::as_str), Some("dave-pw"));
    drop(first_run);
    std::fs::remove_file(client.parent().unwrap().join("args.txt")).unwrap();

    // The next start reads the password from the settings again and moves it.
    let mut next_run = bench(dir.path(), port.clone());
    assert!(next_run.wb.view(true).migration_save_error.is_none());
    let saved = command(&client, Some("Dave"), PLACEHOLDER);
    assert_eq!(commands(&saved_settings(dir.path())), [saved.as_str()]);
    assert_eq!(files_holding(dir.path(), "dave-pw", &[&client]), Vec::<PathBuf>::new());
    let (_, args) = next_run.gtp_configuration_launch("entry-0", &port);
    assert_eq!(args.last().map(String::as_str), Some("dave-pw"));
}

#[test]
fn a_java_import_moves_the_copied_password_to_the_store_before_the_settings_are_written() {
    let tmp = tempfile::tempdir().unwrap();
    for copy in [&[][..], &[0]] {
        // Each case has its own client, so what one started is never read as the other's.
        let case = tmp.path().join(format!("case-{}", copy.len()));
        let client = fake_program(&case, "client", "ikatago");
        let typed = command(&client, Some("Erin"), "erin-pw");
        let java = case.join("java");
        std::fs::create_dir_all(&java).unwrap();
        let config = serde_json::json!({
            "ui": {
                "autoload-default": true,
                "engine-pk-black-commands": typed, "engine-pk-black-name": "iKataGo",
                "engine-pk-white-commands": typed, "engine-pk-white-name": "iKataGo",
            },
            "leelaz": { "engine-settings-list": [
                { "id": "ikatago-1", "name": "iKataGo", "command": typed, "isDefault": true },
            ] },
        });
        std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
        let product = case.join("product");
        // The first-use guide is done, so the import starts the engines it brings.
        let mut settings = Config::default();
        settings.onboarding = lizzie_core::settings::Onboarding::Completed;
        let storage = Storage::in_dirs(&product.join("config"), &product.join("data"));
        settings::save_config(&storage.config_file, &settings, &storage.resources_dir).unwrap();
        let port = Arc::new(Port { store: true, watched: Some(storage.config_file.clone()), ..Port::default() });
        let mut bench = bench(&product, port.clone());
        let candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
        let preview = bench.wb.preview_java_import(candidate);
        assert!(!serde_json::to_string(&preview).unwrap().contains("erin-pw"), "the preview");
        let report = bench.wb.apply_java_import(preview.id, copy, false, false, true, None).unwrap().unwrap();
        assert!(!serde_json::to_string(&report).unwrap().contains("erin-pw"), "the report");
        assert_eq!(files_holding(&product, "erin-pw", &[]), Vec::<PathBuf>::new(), "{copy:?}");
        if copy.is_empty() {
            // Not confirmed: the entry is not imported, so nothing moves.
            assert!(bench.wb.config().engine.engines.iter().all(|p| p.id != "ikatago-1"));
            assert_eq!(port.read("Erin"), None);
            assert!(!started(&client), "nothing of the entry started");
            continue;
        }
        // The password moved before the imported settings were written: the file never held it.
        let seen = port.seen.lock().unwrap().clone();
        assert!(!seen.is_empty(), "the password went through a migration write");
        assert!(seen.iter().flatten().all(|text| !text.contains("erin-pw")), "{seen:?}");
        assert_eq!(port.read("Erin").as_deref(), Some("erin-pw"));
        let written = saved_settings(&product);
        assert_eq!(written.engine.engines, bench.wb.config().engine.engines);
        assert_eq!(written.matches, bench.wb.config().matches);
        let entry = written.engine.engines.iter().find(|p| p.id == "ikatago-1").expect("imported");
        let parsed = ikatago::parse(&entry.command).unwrap();
        assert!(parsed.is_saved() && parsed.user_name() == Some("Erin"), "{}", entry.command);
        assert_eq!(sides(&written), [entry.command.as_str(), entry.command.as_str()]);
        assert_eq!(selected(&mut bench.wb), [0, 0]);
        // The engine start that follows the import gives the client the password.
        assert_eq!(received(&client).last().map(String::as_str), Some("erin-pw"));
    }
}

/// The entry `entry-0` saved with `command` (its name and id as [`write_settings`] gives them).
fn edited(command: &str) -> Vec<EngineProfile> {
    vec![EngineProfile {
        id: "entry-0".into(),
        name: "iKataGo 0".into(),
        command: command.into(),
        is_default: true,
        ..EngineProfile::default()
    }]
}

#[test]
fn a_settings_save_that_fails_after_the_store_write_leaves_the_saved_password_as_it_was() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let client = fake_program(dir.path(), "client", "ikatago");
    let saved = command(&client, Some("Alice"), PLACEHOLDER);
    write_settings(dir.path(), std::slice::from_ref(&saved));
    let port = Port::store(&[("Alice", "pw-A")], &[]);
    let mut bench = bench(dir.path(), port.clone());

    // The edit types password B in; the settings cannot be written.
    let settings_dir = dir.path().join("config");
    std::fs::set_permissions(&settings_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let typed = command(&client, Some("Alice"), "pw-B");
    let result = permissions::obeying_permissions(|| bench.wb.save_engine_settings(edited(&typed), EngineStartup::Default));
    std::fs::set_permissions(&settings_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(result.is_err(), "the save failed");
    assert_eq!(commands(bench.wb.config()), [saved.as_str()], "the entry is as it was");
    let (_, args) = bench.gtp_configuration_launch("entry-0", &port);
    assert_eq!(args.last().map(String::as_str), Some("pw-A"), "this run still starts it with A");
    drop(bench);
    std::fs::remove_file(client.parent().unwrap().join("args.txt")).unwrap();
    let mut next_run = self::bench(dir.path(), port.clone());
    let (_, args) = next_run.gtp_configuration_launch("entry-0", &port);
    assert_eq!(args.last().map(String::as_str), Some("pw-A"), "the next run too");
    std::fs::remove_file(client.parent().unwrap().join("args.txt")).unwrap();

    // The same edit saved again uses B.
    next_run.wb.save_engine_settings(edited(&typed), EngineStartup::Default).unwrap();
    assert_eq!(commands(&saved_settings(dir.path())), [saved.as_str()]);
    let (_, args) = next_run.gtp_configuration_launch("entry-0", &port);
    assert_eq!(args.last().map(String::as_str), Some("pw-B"));
}

#[test]
fn a_java_import_that_fails_after_the_store_write_leaves_the_saved_password_as_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let client = fake_program(tmp.path(), "client", "ikatago");
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let typed = command(&client, Some("Erin"), "pw-B");
    let config = serde_json::json!({ "leelaz": { "engine-settings-list": [
        { "id": "ikatago-1", "name": "iKataGo", "command": typed, "isDefault": true },
    ] } });
    // A Java persist file: the import writes the window state too.
    let persist = serde_json::json!({ "filesystem": { "last-folder": "/games" } });
    std::fs::write(java.join("persist"), persist.to_string()).unwrap();
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let product = tmp.path().join("product");
    write_settings(&product, &[command(&client, Some("Erin"), PLACEHOLDER)]);
    let port = Port::store(&[("Erin", "pw-A")], &[]);
    let mut bench = bench(&product, port.clone());

    // persist.json cannot be replaced: a directory is in its place.
    let persist = Storage::in_dirs(&product.join("config"), &product.join("data")).persist_file;
    let _ = std::fs::remove_file(&persist);
    std::fs::create_dir_all(persist.join("blocker")).unwrap();
    let candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
    let preview = bench.wb.preview_java_import(candidate);
    assert!(bench.wb.apply_java_import(preview.id, &[0], false, false, true, None).is_err());
    let (_, args) = bench.gtp_configuration_launch("entry-0", &port);
    assert_eq!(args.last().map(String::as_str), Some("pw-A"), "the entry still starts with A");
    std::fs::remove_file(client.parent().unwrap().join("args.txt")).unwrap();

    // Once the obstacle is gone the same preview imports, with B.
    std::fs::remove_dir_all(&persist).unwrap();
    bench.wb.apply_java_import(preview.id, &[0], false, false, true, None).unwrap().unwrap();
    let id = bench.wb.config().engine.engines[0].id.clone();
    let (_, args) = bench.gtp_configuration_launch(&id, &port);
    assert_eq!(args.last().map(String::as_str), Some("pw-B"));
}

#[test]
fn saving_only_a_newly_typed_password_changes_no_setting_and_the_next_start_uses_it() {
    let dir = tempfile::tempdir().unwrap();
    let client = fake_program(dir.path(), "client", "ikatago");
    let saved = command(&client, Some("Alice"), PLACEHOLDER);
    write_settings(dir.path(), std::slice::from_ref(&saved));
    let port = Port::store(&[("Alice", "pw-A")], &[]);
    let mut bench = bench(dir.path(), port.clone());
    let changed = bench.wb.save_engine_settings(edited(&command(&client, Some("Alice"), "pw-B")), EngineStartup::Default).unwrap();
    // The settings in force are as they were (the command keeps the placeholder): the editor
    // waits for no other view.
    assert!(!changed, "the reply says nothing changed");
    assert_eq!(commands(bench.wb.config()), [saved.as_str()]);
    let (_, args) = bench.gtp_configuration_launch("entry-0", &port);
    assert_eq!(args.last().map(String::as_str), Some("pw-B"));
}

#[test]
fn the_moved_password_is_the_one_the_launch_passed() {
    // The command box may leave spaces or a line break after the command.
    for end in ["   ", "\n", "\r\n"] {
        let dir = tempfile::tempdir().unwrap();
        let client = fake_program(dir.path(), "client", "ikatago");
        let typed = format!("{}{end}", command(&client, Some("Alice"), "pw"));
        write_settings(dir.path(), std::slice::from_ref(&typed));
        let args_file = client.parent().unwrap().join("args.txt");

        // Without the store the typed command starts as written.
        let unmigrated = Port::with(&[]);
        let before = bench(dir.path(), unmigrated.clone()).gtp_configuration_launch("entry-0", &unmigrated).1;
        std::fs::remove_file(&args_file).unwrap();

        let port = Port::store(&[], &[]);
        let after = bench(dir.path(), port.clone());
        assert_eq!(port.read("Alice").as_deref(), Some("pw"), "{end:?}");
        assert!(ikatago::parse(&after.wb.config().engine.engines[0].command).unwrap().is_saved(), "{end:?}");
        assert_eq!(after.gtp_configuration_launch("entry-0", &port).1, before, "{end:?}");
    }
}

/// A command carrying more than one `--password` value (an SSH host's shell fallback to another
/// client, each with its own account) is no iKataGo password command: it is saved and runs as
/// written, and nothing of it goes to the credential store.
#[test]
fn a_remote_command_with_two_passwords_is_saved_and_run_as_written() {
    let fallback = "~/ikatago --platform colab --username A --password pA || ~/other-client --username B --password pB";
    let dir = tempfile::tempdir().unwrap();
    let port = Port::store(&[], &[]);
    let (wb, remotes) = remote_bench(dir.path(), port.clone(), fallback);
    assert_eq!(wb.config().engine.engines[0].command, fallback, "the settings keep it as written");
    assert_eq!(commands(&saved_settings(dir.path())), [fallback]);
    assert_eq!(*remotes.0.lock().unwrap(), [fallback], "the host runs it as written");
    assert_eq!((port.read("A"), port.read("B")), (None, None), "nothing went to the store");

    // One client with its own account still moves and gets its password back at the launch.
    let single = "~/ikatago --platform colab --username \"Alice\" --password \"pw-1\"";
    let dir = tempfile::tempdir().unwrap();
    let port = Port::store(&[], &[]);
    let (wb, remotes) = remote_bench(dir.path(), port.clone(), single);
    let saved = "~/ikatago --platform colab --username \"Alice\" --password \"{saved-password}\"";
    assert_eq!(wb.config().engine.engines[0].command, saved);
    assert_eq!(port.read("Alice").as_deref(), Some("pw-1"));
    assert_eq!(*remotes.0.lock().unwrap(), [single]);
}

#[test]
fn a_local_command_with_two_passwords_starts_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let port = Port::store(&[], &[]);
    let mut bench = bench(dir.path(), port.clone());
    let client = fake_program(dir.path(), "client", "ikatago");
    let written = format!(
        "\"{}\" --username A --password \"{{saved-password}}\" --username B --password pB",
        client.display()
    );
    let ids = bench.save(std::slice::from_ref(&written));
    assert_eq!(commands(bench.wb.config()), [written.as_str()]);
    assert_eq!(port.read("B"), None);
    // Not refused for a missing password: the client gets the arguments as written.
    let (_, spec) = bench.wb.gtp_configuration_target(&ids[0]).expect("not refused");
    let launched = ikatago::launch_spec(&spec, Some(&*port)).expect("not refused");
    assert_eq!(launched.args, ["--username", "A", "--password", "{saved-password}", "--username", "B", "--password", "pB"]);
}

/// An iKataGo password command is one simple command: outside quotes it holds no whitespace but
/// spaces, nor `;` `&` `|` `<` `>` `` ` `` `$(`. A shell line that runs more than one command, or
/// separates arguments otherwise, is saved and runs as written, and nothing of it is stored.
#[test]
fn a_remote_shell_line_of_several_commands_is_saved_and_run_as_written() {
    // Every case is checked; the failures are reported together.
    let mut wrong = Vec::new();
    for line in [
        // A tab the shell splits at, unseen by a count of `--password` values.
        "~/ikatago --platform colab --username A --password pA || ~/other --username B --password\tpB",
        // The only password belongs to another service.
        "~/ikatago --platform colab --username A || ~/other --username B --password pB",
        "~/ikatago --platform colab --username A ; ~/other --username B --password pB",
        "~/ikatago --platform colab --username A --password pA && echo $(cat ~/b) > /dev/null",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let port = Port::store(&[], &[]);
        let (wb, remotes) = remote_bench(dir.path(), port.clone(), line);
        let saved = wb.config().engine.engines[0].command.clone();
        let run = remotes.0.lock().unwrap().clone();
        let stored = (port.read("A"), port.read("B"));
        if saved != line || run != [line] || stored != (None, None) {
            wrong.push(format!("{line:?}: saved {saved:?}, run {run:?}, stored {stored:?}"));
        }
    }
    // A placeholder in such a line gets no password, another account's least of all.
    for line in [
        "~/ikatago --platform colab --password \"{saved-password}\" || ~/other --username B",
        "~/ikatago --username A --password \"{saved-password}\" || ~/other --username\tB",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let port = Port::store(&[("A", "pw-A"), ("B", "pw-B")], &[]);
        let (mut wb, remotes) = remote_bench(dir.path(), port.clone(), line);
        let run = remotes.0.lock().unwrap().clone();
        let failures = wb.view(false).engine_failures.len();
        if run != [line] || failures != 0 {
            wrong.push(format!("{line:?}: run {run:?}, failures {failures}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A local start runs no shell, but a command written as a shell line is the same command as on a
/// host: started as written, its placeholder filled by no account.
#[test]
fn a_local_shell_line_starts_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let port = Port::store(&[("B", "pw-B")], &[]);
    let mut bench = bench(dir.path(), port.clone());
    let client = fake_program(dir.path(), "client", "ikatago");
    let written = format!("\"{}\" --platform colab --password \"{{saved-password}}\" || other --username B", client.display());
    let ids = bench.save(std::slice::from_ref(&written));
    let (_, spec) = bench.wb.gtp_configuration_target(&ids[0]).expect("not refused");
    let launched = ikatago::launch_spec(&spec, Some(&*port)).expect("not refused");
    assert_eq!(launched.args, ["--platform", "colab", "--password", "{saved-password}", "||", "other", "--username", "B"]);
}

#[test]
fn simple_commands_with_quoted_special_characters_still_move_and_get_their_password() {
    // A remote client of one account.
    let single = "~/ikatago --platform colab --username \"Alice\" --password \"p|w;x&y\"";
    let dir = tempfile::tempdir().unwrap();
    let port = Port::store(&[], &[]);
    let (wb, remotes) = remote_bench(dir.path(), port.clone(), single);
    assert_eq!(wb.config().engine.engines[0].command, "~/ikatago --platform colab --username \"Alice\" --password \"{saved-password}\"");
    assert_eq!(port.read("Alice").as_deref(), Some("p|w;x&y"));
    assert_eq!(*remotes.0.lock().unwrap(), ["~/ikatago --platform colab --username \"Alice\" --password \"p|w;x&y\""]);

    // A local client in a folder whose name holds a space and `&`, as the scan writes its command.
    let dir = tempfile::tempdir().unwrap();
    let port = Port::store(&[], &[]);
    let mut bench = bench(dir.path(), port.clone());
    let client = fake_program(dir.path(), "go & play", "ikatago");
    let typed = command(&client, Some("Bob"), "b;o|b");
    let ids = bench.save(std::slice::from_ref(&typed));
    assert_eq!(commands(bench.wb.config()), [command(&client, Some("Bob"), PLACEHOLDER).as_str()]);
    assert_eq!(port.read("Bob").as_deref(), Some("b;o|b"));
    let (_, args) = bench.gtp_configuration_launch(&ids[0], &port);
    assert_eq!(args.last().map(String::as_str), Some("b;o|b"));
}
