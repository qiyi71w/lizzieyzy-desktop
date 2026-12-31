use super::*;
use lizzie_core::api::{CommandResult, JavaCredentialConsent, JavaCredentialResult, JavaEngineChoice};
use lizzie_core::engine::{process::ProcessLauncher, ssh::KnownHosts};
use lizzie_core::java_import::{read_engines, JavaSource};
use lizzie_core::settings::{Onboarding, Storage};
use lizzie_core::workbench::{Workbench, IMPORT_COPY_STOPPED, SETTINGS_SAVE_FAILED};
use serde_json::json;
use std::{fs, path::{Path, PathBuf}, sync::atomic::{AtomicBool, Ordering}};

const SSH: &str = "go@offline.invalid:22";
const USER: &str = "Alice";
const ENCODED: &str = "S2rB+6fIpljxobY0+9mBZ0zHZ66UlgIBYUIOewQf49Q=";

fn accounts(dir: &Path) -> Accounts {
    let store = Store::files("isolated", dir);
    Accounts::new(ssh::Adapter::new(store.clone(), KnownHosts::new(dir.join("hosts"))), ikatago::Adapter::new(store))
}

fn state(a: &Accounts, kind: Kind, user: &str) -> (Option<String>, Option<String>) {
    let s = a.snapshot(kind, user).unwrap();
    (s.stored, s.session)
}

/// Every file but the daily log's, which its own thread writes at any time.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(path) = stack.pop() {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.ends_with("data/logs") { continue; }
            if path.is_dir() { stack.push(path); }
            else { files.push((path.clone(), fs::read(path).unwrap())); }
        }
    }
    files.sort();
    files
}

// Observe the real adapter immediately before settings publication. Make that write fail
// after the pre-writes, not during the preliminary settings version check.
struct Observed {
    accounts: Accounts,
    root: PathBuf,
    fail: AtomicBool,
    stop: Mutex<Option<Arc<AtomicBool>>>,
}
impl JavaPasswordStore for Observed {
    fn snapshot(&self, kind: Kind, user: &str) -> Result<PasswordSnapshot, ApiError> { self.accounts.snapshot(kind, user) }
    fn commit(&self, writes: &[PasswordWrite<'_>], save: &mut dyn FnMut() -> Result<(), ApiError>) -> Result<(), ApiError> {
        self.accounts.commit(writes, &mut || {
            let persisted = accounts(&self.root.join("vault"));
            assert_eq!(state(&persisted, Kind::Ssh, SSH).0.as_deref(), Some("p@ss w0rd/围棋"));
            assert_eq!(state(&persisted, Kind::Ikatago, USER).0.as_deref(), Some("offline value"));
            let config = self.root.join("config/config.json");
            assert!(!fs::read_to_string(&config).unwrap().contains("offline.invalid"));
            if let Some(stop) = self.stop.lock().unwrap().take() {
                stop.store(true, Ordering::Release);
                return save();
            }
            if !self.fail.load(Ordering::SeqCst) { return save(); }
            let original = self.root.join("original");
            fs::rename(&config, &original).unwrap();
            fs::create_dir(&config).unwrap();
            let result = save();
            fs::remove_dir(&config).unwrap();
            fs::rename(original, config).unwrap();
            result
        })
    }
}

fn open(root: &Path) -> Workbench {
    Workbench::new(Storage::in_dirs(&root.join("config"), &root.join("data")), None,
        Box::new(ProcessLauncher::new(Arc::new(|_, _| panic!("unexpected engine event")))), vec![])
}
fn choice(index: u32) -> JavaEngineChoice { JavaEngineChoice { index, replace_id: None } }
fn check(wb: &mut Workbench, id: u64, index: u32, kind: Kind, expected: bool) -> JavaCredentialConsent {
    let CommandResult::JavaCredentialChecked { token, overwrite } = wb.check_java_credential(id, choice(index), kind).unwrap()
        else { panic!("credential not checked") };
    assert_eq!(overwrite, expected);
    JavaCredentialConsent { token, shared: expected }
}

/// A full import refused for a client that could not use its password has written no other
/// credential: undoing one would save a password that was only meant for this run.
#[test]
fn a_full_import_that_must_be_refused_leaves_every_stored_and_session_password() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let java = root.join("back`tick");
    let vault = root.join("vault");
    fs::create_dir(&java).unwrap();
    fs::create_dir(&vault).unwrap();
    fs::write(java.join("ikatago"), "client").unwrap();
    fs::write(java.join("c.cfg"), "config").unwrap();
    fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[
        {"name":"Client", "command":"ikatago -config c.cfg --username Alice --password offline-value"},
        {"name":"Remote", "command":"katago gtp", "useJavaSSH":true, "userName":"go", "ip":"offline.invalid", "password":ENCODED}
    ]}}).to_string()).unwrap();
    let store = Store::files("isolated", &vault);
    let a = Accounts::new(ssh::Adapter::new(store.clone(), KnownHosts::new(vault.join("hosts"))), ikatago::Adapter::new(store.clone()));
    let contribution = contribution::Adapter::new(store);
    fs::write(Store::test_file(&vault, "ssh-password", &case_kept_account(SSH)), "stored").unwrap();
    a.layer(Kind::Ssh).session.insert(SSH.into(), "session".into());
    let kept = (Some("stored".to_owned()), Some("session".to_owned()));
    assert_eq!(state(&a, Kind::Ssh, SSH), kept);

    let wb = Mutex::new(open(root));
    let id = wb.lock().unwrap().preview_java_import(lizzie_core::java_import::read(&JavaSource::new(&java, None)).unwrap()).id;
    // As the desktop submits it.
    let submit = |engines: &[u32]| {
        let staged = stage_full_import(&wb, &a.ssh, &contribution, id, engines, false, false)?;
        wb.lock().unwrap().apply_java_import(id, engines, false, false, true, None).map(|r| r.map(|_| ())).inspect_err(|_| {
            contribution.unstage_import(staged.1);
            a.ssh.unstage_import(staged.0);
        })
    };
    assert_eq!(submit(&[0, 1]).unwrap_err().message, "product.jei_pathBlocked\n1");
    assert_eq!(state(&a, Kind::Ssh, SSH), kept);
    submit(&[1]).unwrap().unwrap();
    assert_eq!(state(&a, Kind::Ssh, SSH), (Some("p@ss w0rd/围棋".into()), None));
}

#[test]
fn repairing_local_files_renews_only_unchanged_remote_approvals() {
    use lizzie_core::api::JavaEngineRepair;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let java = root.join("java");
    let vault = root.join("vault");
    fs::create_dir(&java).unwrap();
    fs::create_dir(&vault).unwrap();
    let ssh = Store::test_file(&vault, "ssh-password", SSH);
    let ika = Store::test_file(&vault, "ikatago-password", &case_kept_account(USER));
    fs::write(&ika, "original").unwrap();
    fs::write(java.join("tool"), "local program").unwrap();
    fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[
        {"name":"Remote", "command":"ikatago --username Alice --password \"offline value\"", "useJavaSSH":true,
         "userName":"go", "ip":"offline.invalid", "password":ENCODED},
        {"name":"Local", "command":"missing gtp"}
    ]}}).to_string()).unwrap();
    let mut wb = open(root);
    wb.set_java_password_store(Arc::new(accounts(&vault)));
    let id = wb.preview_java_engines(read_engines(&JavaSource::new(&java, None)).unwrap()).id;
    let first = check(&mut wb, id, 0, Kind::Ikatago, true);
    let changed = check(&mut wb, id, 0, Kind::Ssh, false);
    let plan = wb.java_engine_selection(id, &[0], vec![]).unwrap()();
    let CommandResult::JavaEnginesPlan { plan, .. } = wb.finish_java_engine_selection(plan) else { panic!() };
    let edit = |index| JavaEngineRepair::File { index, reference: 0, path: java.join("tool").display().to_string(), only: true };
    let unchanged = wb.java_engine_repair(id, edit(0), vec![]).unwrap()().unwrap();
    assert_eq!(wb.finish_java_engine_repair(unchanged), CommandResult::Unchanged);
    assert!(wb.begin_selected_engine_import(id, plan, &[choice(0)]).is_none());
    fs::write(&ssh, "independent").unwrap();
    let prepared = wb.java_engine_repair(id, edit(1), vec![]).unwrap()().unwrap();
    let CommandResult::JavaEnginesPreview { preview } = wb.finish_java_engine_repair(prepared) else { panic!() };
    assert!(preview.rows[1].problems.is_empty());
    let &[(old, token)] = preview.renewed.as_slice() else { panic!() };
    assert_eq!(old, first.token);
    assert_ne!(old, token);
    let source = wb.java_engine_source(preview.id).unwrap().clone();
    let mut submit = |indices: &[u32], grant| {
        let choices = indices.iter().copied().map(choice).collect::<Vec<_>>();
        wb.apply_java_engines_with_credentials(preview.id, &choices, true, None, read_engines(&source).unwrap(), &[grant]).unwrap()
    };
    assert_eq!(submit(&[0], first), Err(IMPORT_STALE));
    assert_eq!(submit(&[0], changed), Err(IMPORT_STALE));
    assert_eq!(submit(&[1], JavaCredentialConsent { token, shared: true }), Err(IMPORT_STALE));
    assert_eq!(submit(&[0], JavaCredentialConsent { token, shared: false }), Err("product.jei_sharedRequired"));
    assert_eq!(fs::read_to_string(&ika).unwrap(), "original");
    let report = submit(&[0, 1], JavaCredentialConsent { token, shared: true }).unwrap();
    assert!(report[1].command.contains("tool"));
    assert_eq!(fs::read_to_string(ika).unwrap(), "offline value");
    assert_eq!(fs::read_to_string(ssh).unwrap(), "independent");
    assert!(!serde_json::to_string(&report).unwrap().contains("offline value"));
}

#[test]
fn a_password_approved_for_the_client_is_not_kept_for_a_program_that_cannot_use_it() {
    use lizzie_core::api::{JavaEngineRepair, JavaEngineSkip};
    use lizzie_core::engine::{gtp::prepare_launch, ikatago::launch_spec};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let (java, vault) = (root.join("java"), root.join("vault"));
    fs::create_dir(&java).unwrap();
    fs::create_dir(&vault).unwrap();
    let other = Store::test_file(&vault, "ikatago-password", &case_kept_account("Bob"));
    fs::write(&other, "unrelated").unwrap();
    for name in ["ikatago", "renamed", "ikatago-2"] { fs::write(java.join(name), "client").unwrap(); }
    fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[
        {"name":"Client", "command":"ikatago --username Alice --password \"offline value\" --platform all"}
    ]}}).to_string()).unwrap();
    let mut wb = open(root);
    wb.set_java_password_store(Arc::new(accounts(&vault)));
    let mut id = wb.preview_java_engines(read_engines(&JavaSource::new(&java, None)).unwrap()).id;
    let first = check(&mut wb, id, 0, Kind::Ikatago, false);
    for (name, skip) in [("renamed", Some(JavaEngineSkip::Client)), ("ikatago-2", None)] {
        let edit = JavaEngineRepair::File { index: 0, reference: 0, path: java.join(name).display().to_string(), only: true };
        let prepared = wb.java_engine_repair(id, edit, vec![]).unwrap()().unwrap();
        let CommandResult::JavaEnginesPreview { preview } = wb.finish_java_engine_repair(prepared) else { panic!() };
        id = preview.id;
        assert_eq!(preview.rows[0].skip, skip);
        assert!(preview.renewed.is_empty());
        assert_eq!(wb.check_java_credential(id, choice(0), Kind::Ikatago).is_ok(), skip.is_none());
    }
    let source = wb.java_engine_source(id).unwrap().clone();
    let read = || read_engines(&source).unwrap();
    assert_eq!(wb.apply_java_engines_with_credentials(id, &[choice(0)], false, None, read(), &[first]).unwrap(), Err(IMPORT_STALE));
    let grant = check(&mut wb, id, 0, Kind::Ikatago, false);
    wb.apply_java_engines_with_credentials(id, &[choice(0)], false, None, read(), &[grant]).unwrap().unwrap();
    drop(wb);
    let reopened = accounts(&vault);
    let command = open(root).config().engine.engines[0].command.clone();
    assert!(command.contains("ikatago-2") && !command.contains("offline value"));
    let spec = prepare_launch(&command, &[]).unwrap();
    let launch = launch_spec(&spec, Some(&*reopened.ika)).unwrap();
    assert!(launch.args.iter().any(|a| a == "offline value"));
    assert_eq!(fs::read_to_string(other).unwrap(), "unrelated");
}

#[test]
fn repaired_entry_restores_shared_history_and_credentials_as_one_batch() {
    use lizzie_core::api::{ConfigChange, ConfigHistoryView, JavaEngineRepair, JavaEngineRow};
    use lizzie_core::workbench::IMPORT_NEEDS_REPLACE;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let java = root.join("java");
    let vault = root.join("vault");
    fs::create_dir_all(java.join("app")).unwrap();
    fs::create_dir(&vault).unwrap();
    fs::write(java.join("app/tool"), "offline tool").unwrap();
    fs::write(java.join("shared.cfg"), "source").unwrap();
    fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[
        {"name":"Remote", "command":"ikatago --username Alice --password \"offline value\"", "useJavaSSH":true,
         "userName":"go", "ip":"offline.invalid", "password":ENCODED},
        {"name":"Alpha", "command":"app/tool gtp -config shared.cfg"},
        {"name":"Gamma", "command":format!("gone/tool gtp -config \"{}\"", java.join("shared.cfg").display())}
    ]}}).to_string()).unwrap();
    fn plan(wb: &mut Workbench, id: u64, indices: &[u32], configs: Vec<String>) -> (u64, Vec<JavaEngineRow>) {
        let prepared = wb.java_engine_selection(id, indices, configs).unwrap()();
        let CommandResult::JavaEnginesPlan { plan, rows, error: None, .. } = wb.finish_java_engine_selection(prepared) else { panic!() };
        (plan, rows)
    }
    let history = |row: &JavaEngineRow| -> ConfigHistoryView { row.files.iter().find_map(|f| f.config.clone()).unwrap() };
    let original = JavaSource::new(&java, None);
    let mut wb = open(root);
    wb.set_onboarding(Onboarding::Completed).unwrap();
    let id = wb.preview_java_engines(read_engines(&original).unwrap()).id;
    let (token, _) = plan(&mut wb, id, &[1], vec![]);
    let job = wb.selected_engine_copy(id, token, &[1]).unwrap();
    assert!(wb.finish_selected_engine_copy(token, job.run(|_, _| {})).unwrap());
    let first = wb.apply_java_engines(id, &[choice(1)], false, Some(token), read_engines(&original).unwrap()).unwrap().unwrap();
    let local = PathBuf::from(first[1].files.iter().find(|f| f.source.ends_with("shared.cfg")).unwrap().destination.as_ref().unwrap());
    drop(wb);
    fs::remove_file(&local).unwrap();
    let ika = Store::test_file(&vault, "ikatago-password", &case_kept_account(USER));
    fs::write(&ika, "original").unwrap();

    let port = Arc::new(Observed { accounts: accounts(&vault), root: root.into(), fail: AtomicBool::new(true), stop: Mutex::default() });
    let mut wb = open(root);
    wb.set_java_password_store(port.clone());
    let id = wb.preview_java_engines(read_engines(&original).unwrap()).id;
    let old_grants = [check(&mut wb, id, 0, Kind::Ssh, false), check(&mut wb, id, 0, Kind::Ikatago, true)];
    let (_, rows) = plan(&mut wb, id, &[0, 2], vec![]);
    let old = history(&rows[2]);
    let before = files(root);
    let config = wb.config().clone();
    let edit = JavaEngineRepair::File { index: 2, reference: 0, path: java.join("app/tool").display().to_string(), only: true };
    let prepared = wb.java_engine_repair(id, edit, vec![]).unwrap()().unwrap();
    let CommandResult::JavaEnginesPreview { preview } = wb.finish_java_engine_repair(prepared) else { panic!() };
    let id = preview.id;
    let grants = old_grants.each_ref().map(|old| JavaCredentialConsent {
        token: preview.renewed.iter().find(|(from, _)| *from == old.token).unwrap().1, shared: true,
    });
    // The same physical files keep the decision's identity, but not its authority.
    let (token, rows) = plan(&mut wb, id, &[0, 2], vec![old.versions[0].choice.clone()]);
    let current = history(&rows[2]);
    assert_eq!(current.identity, old.identity);
    assert_eq!(current.versions[0].change, ConfigChange::Missing);
    assert_eq!(current.selected, None);
    assert!(wb.selected_engine_copy(id, token, &[0, 2]).is_none());
    assert_eq!(files(root), before, "an unsaved repair has no side effects");

    let restore = current.versions[0].choice.clone();
    let source = wb.java_engine_source(id).unwrap().clone();
    let choices = [choice(0), choice(2)];
    let mut submit = |confirmed, grants: &[JavaCredentialConsent]| {
        let (token, _) = plan(&mut wb, id, &[0, 2], vec![restore.clone()]);
        wb.begin_selected_engine_import(id, token, &choices).unwrap();
        let job = wb.selected_engine_copy(id, token, &[0, 2]).unwrap();
        assert!(wb.finish_selected_engine_copy(token, job.run(|_, _| {})).unwrap());
        let result = wb.apply_java_engines_with_credentials(id, &choices, confirmed, Some(token), read_engines(&source).unwrap(), grants);
        wb.discard_java_engine_copy(id);
        if !matches!(result, Ok(Ok(_))) {
            assert_eq!(wb.config(), &config);
            assert_eq!(files(root), before);
        }
        result
    };
    assert_eq!(submit(false, &grants).unwrap(), Err(IMPORT_NEEDS_REPLACE));
    assert_eq!(submit(true, &old_grants).unwrap(), Err(IMPORT_STALE));
    assert!(submit(true, &grants).unwrap_err().message.starts_with(SETTINGS_SAVE_FAILED));
    port.fail.store(false, Ordering::SeqCst);
    let report = submit(true, &grants).unwrap().unwrap();
    let restored = &history(&report[2]).versions[0];
    assert_eq!(restored.change, ConfigChange::Restored);
    assert_eq!(restored.users, ["#1 Alpha", "#3 Gamma"]);
    assert!(report[0].credentials.iter().all(|c| c.result == Some(JavaCredentialResult::Copied)));
    assert_eq!(fs::read_to_string(&local).unwrap(), "source");
    assert_eq!(fs::read_to_string(&ika).unwrap(), "offline value");
    let reopened = open(root);
    assert_eq!(reopened.config().engine.engines.iter().filter(|p| p.command.contains(local.to_str().unwrap())).count(), 2);
    for dir in ["config", "data"] {
        for (path, bytes) in files(&root.join(dir)) {
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains("offline value") && !text.contains("p@ss w0rd") && !text.contains(ENCODED), "{path:?}");
        }
    }
}

#[test]
fn stop_store_failure_settings_failure_and_retry_restore_both_layers_and_resources() {
    for existing in [Kind::Ssh, Kind::Ikatago] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let java = root.join("java");
        fs::create_dir_all(java.join("p")).unwrap();
        fs::write(java.join("p/tool"), "offline tool").unwrap();
        fs::write(java.join("net.bin.gz"), "offline model").unwrap();
        fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[
            {"name":"Remote", "command":"ikatago --username Alice --password \"offline value\"", "useJavaSSH":true,
             "userName":"go", "ip":"offline.invalid", "password":ENCODED},
            {"name":"Other", "command":"p/tool gtp -model net.bin.gz"}
        ]}}).to_string()).unwrap();
        let read = || read_engines(&JavaSource::new(&java, None)).unwrap();
        let vault = root.join("vault");
        let port = Arc::new(Observed { accounts: accounts(&vault), root: root.into(), fail: AtomicBool::new(true), stop: Mutex::default() });
        let a = &port.accounts;
        let mut wb = open(root);
        wb.set_onboarding(Onboarding::Completed).unwrap();
        wb.set_java_password_store(port.clone());
        let ssh = Store::test_file(&vault, "ssh-password", SSH);
        let ika = Store::test_file(&vault, "ikatago-password", &case_kept_account(USER));
        fs::create_dir_all(&vault).unwrap();
        fs::write(Store::test_file(&vault, "ikatago-password", "alice"), "other account").unwrap();
        fs::write(if existing == Kind::Ssh { &ssh } else { &ika }, "previous").unwrap();
        let user = if existing == Kind::Ssh { SSH } else { USER };
        a.layer(existing).session.insert(user.into(), "session only".into());
        let id = wb.preview_java_engines(read()).id;
        let grants = [check(&mut wb, id, 0, Kind::Ssh, existing == Kind::Ssh), check(&mut wb, id, 0, Kind::Ikatago, existing == Kind::Ikatago)];
        let before = files(root);
        let config = wb.config().clone();
        let mut previous = 0;
        for step in ["stop", "prewritten", "references", "read", "changed", "save", "retry"] {
            let plan = wb.java_engine_selection(id, &[0, 1], vec![]).unwrap()();
            let CommandResult::JavaEnginesPlan { plan, bytes: Some(_), .. } = wb.finish_java_engine_selection(plan) else { panic!("no copy plan") };
            let stop = wb.begin_selected_engine_import(id, plan, &[choice(0), choice(1)]).unwrap();
            assert!(!wb.cancel_selected_engine_copy(previous));
            previous = plan;
            let copying = step != "references";
            if copying {
                let job = wb.selected_engine_copy(id, plan, &[0, 1]).unwrap();
                assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
            }
            if matches!(step, "prewritten" | "references") { *port.stop.lock().unwrap() = Some(stop); }
            if step == "stop" { assert!(wb.cancel_selected_engine_copy(plan)); }
            if step == "read" { fs::write(&ika, [0xff]).unwrap(); }
            if step == "changed" { fs::write(&ika, "independent change").unwrap(); }
            if step == "retry" { port.fail.store(false, Ordering::SeqCst); }
            let result = wb.apply_java_engines_with_credentials(id, &[choice(0), choice(1)], false, copying.then_some(plan), read(), &grants);
            wb.discard_java_engine_copy(id);
            assert!(wb.begin_selected_engine_import(id, plan, &[choice(0), choice(1)]).is_none());
            match step {
                "stop" | "prewritten" | "references" => assert_eq!(result.unwrap(), Err(IMPORT_COPY_STOPPED)),
                "save" => assert!(result.unwrap_err().message.starts_with(SETTINGS_SAVE_FAILED)),
                "read" | "changed" => {
                    let message = result.unwrap_err().message;
                    if step == "read" { assert_eq!(message, "product.jei_store"); assert_eq!(fs::read(&ika).unwrap(), [0xff]); }
                    else { assert_eq!(message, IMPORT_STALE); assert_eq!(fs::read_to_string(&ika).unwrap(), "independent change"); }
                    if existing == Kind::Ikatago { fs::write(&ika, "previous").unwrap(); } else { fs::remove_file(&ika).unwrap(); }
                }
                _ => {
                    let report = result.unwrap().unwrap();
                    assert!(report[0].credentials.iter().all(|c| c.result == Some(JavaCredentialResult::Copied)));
                    assert!(report[1].copied_bytes > 0);
                    break;
                }
            }
            assert_eq!(wb.config(), &config);
            assert_eq!(files(root), before, "{step}");
            assert_eq!(open(root).config().engine, config.engine);
            assert_eq!(state(a, existing, user), (Some("previous".into()), Some("session only".into())));
            assert_eq!(state(&accounts(&vault), existing, user), (Some("previous".into()), None));
        }
        for reopened in [a, &accounts(&vault)] {
            assert_eq!(state(reopened, Kind::Ssh, SSH), (Some("p@ss w0rd/围棋".into()), None));
            assert_eq!(state(reopened, Kind::Ikatago, USER), (Some("offline value".into()), None));
            assert_eq!(state(reopened, Kind::Ikatago, "alice").0.as_deref(), Some("other account"));
        }
        let reopened = open(root);
        assert_eq!(reopened.config().engine.engines.len(), config.engine.engines.len() + 2);
        assert!(reopened.config().engine.engines.iter().any(|e| e.command.contains("{saved-password}")));
        for dir in ["config", "data"] {
            for (_, bytes) in files(&root.join(dir)) {
                let text = String::from_utf8_lossy(&bytes);
                assert!(!text.contains("offline value") && !text.contains("p@ss") && !text.contains(ENCODED));
            }
        }
    }
}

#[test]
fn grants_are_bound_to_source_row_target_and_password_and_require_shared_consent() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let vault = root.join("vault");
    let a = Arc::new(accounts(&vault));
    fs::create_dir(&vault).unwrap();
    let path = Store::test_file(&vault, "ikatago-password", &case_kept_account(USER));
    fs::write(&path, "old").unwrap();
    let mut wb = open(root);
    wb.set_java_password_store(a.clone());
    let entry = |name: &str| lizzie_core::engine::profile::EngineProfile {
        id: name.into(), name: name.into(), command: "ikatago --username Alice --password \"{saved-password}\"".into(),
        ..Default::default()
    };
    wb.save_engine_settings(vec![entry("Current"), entry("Other")], lizzie_core::engine::profile::EngineStartup::Empty).unwrap();
    let read = |folder: &str| read_engines(&JavaSource::new(&root.join(folder), None)).unwrap();
    let write = |folder: &str, first: &str| {
        let dir = root.join(folder);
        fs::create_dir_all(&dir).unwrap();
        let rows = [first, "different"].map(|password| json!({"name":"Current", "id":"../same", "useJavaSSH":true,
            "ip":"offline.invalid", "userName":"go", "password":ENCODED,
            "command":format!("ikatago --username Alice --password {password}")}));
        fs::write(dir.join("config.txt"), json!({"leelaz":{"engine-settings-list":rows}}).to_string()).unwrap();
    };
    write("one", "first");
    write("two", "second");
    let preview = wb.preview_java_engines(read("one"));
    let id = preview.id;
    let impact = &preview.rows[0].credentials[1];
    assert_eq!(impact.local, [(1, "Current".into()), (2, "Other".into())]);
    assert_eq!(impact.batch, [1]);
    let mut first = check(&mut wb, id, 0, Kind::Ikatago, true);
    let second = check(&mut wb, id, 1, Kind::Ikatago, true);
    let before = files(root);
    let submit = |wb: &mut Workbench, selected: &[JavaEngineChoice], grants: &[JavaCredentialConsent]| {
        wb.apply_java_engines_with_credentials(id, selected, true, None, read("one"), grants).unwrap()
    };
    first.shared = false;
    assert_eq!(submit(&mut wb, &[choice(0)], &[first.clone()]), Err("product.jei_sharedRequired"));
    first.shared = true;
    assert_eq!(submit(&mut wb, &[choice(1)], &[first.clone()]), Err(IMPORT_STALE));
    let replace = JavaEngineChoice { index: 0, replace_id: Some("Current".into()) };
    assert_eq!(submit(&mut wb, &[replace], &[first.clone()]), Err(IMPORT_STALE));
    assert_eq!(submit(&mut wb, &[choice(0), choice(1)], &[first.clone(), second.clone()]), Err("product.jei_different"));
    wb.revoke_java_credential(id, first.token);
    assert_eq!(submit(&mut wb, &[choice(0)], &[first]), Err(IMPORT_STALE));
    assert_eq!(files(root), before);
    write("one", "changed");
    assert_eq!(submit(&mut wb, &[choice(1)], &[second.clone()]), Err(IMPORT_STALE));
    let refreshed = wb.refresh_java_engines(read("one"), Some(id));
    assert_eq!(refreshed.rows[0].previous_index, None);
    let old = check(&mut wb, refreshed.id, 0, Kind::Ikatago, true);
    wb.begin_java_preview();
    assert!(wb.check_java_credential(refreshed.id, choice(0), Kind::Ikatago).is_err());
    let id = wb.preview_java_engines(read("two")).id;
    assert_eq!(wb.apply_java_engines_with_credentials(id, &[choice(0)], false, None, read("two"), &[old]).unwrap(), Err(IMPORT_STALE));
    assert_eq!(fs::read_to_string(&path).unwrap(), "old");
    let grant = check(&mut wb, id, 0, Kind::Ikatago, true);
    let report = wb.apply_java_engines_with_credentials(id, &[choice(0), choice(1)], false, None, read("two"), &[grant]).unwrap().unwrap();
    assert_eq!(report[0].credentials[1].result, Some(JavaCredentialResult::Copied));
    assert_eq!(report[1].credentials[1].result, Some(JavaCredentialResult::Shared));
    assert_eq!(report[0].credentials[0].result, Some(JavaCredentialResult::Missing));
    assert_eq!(state(&a, Kind::Ssh, SSH), (None, None));
    assert_eq!(fs::read_to_string(&path).unwrap(), "second");
    assert_eq!(open(root).config().engine.engines.len(), 4);
}

#[test]
fn a_shared_update_retires_typed_commands_and_their_match_links_only_for_the_approved_account() {
    use lizzie_core::{engine::{ikatago::PasswordPort, profile::EngineProfile}, settings::{self, Config}};
    for replace in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let vault = root.join("vault");
        fs::create_dir(&vault).unwrap();
        let path = Store::test_file(&vault, "ikatago-password", &case_kept_account(USER));
        fs::write(&path, [0xff]).unwrap(); // Startup migration cannot read this account yet.
        let storage = Storage::in_dirs(&root.join("config"), &root.join("data"));
        let mut config = Config::default();
        let typed = "ikatago --username Alice --password old-local";
        let marker = r#"ikatago --username Alice --password "{saved-password}""#;
        let other = r#"ikatago --username alice --password "{saved-password}""#;
        for (id, line) in [("Current", typed), ("Saved", marker), ("Other", other)] {
            config.engine.engines.push(EngineProfile { id: id.into(), name: id.into(), command: line.into(), ..Default::default() });
        }
        config.matches.first.commands = typed.into();
        config.matches.second.commands = other.into();
        settings::save_config(&storage.config_file, &config, &storage.resources_dir).unwrap();
        let mut wb = open(root);
        let a = Arc::new(accounts(&vault));
        wb.set_ikatago_passwords(a.ika.clone());
        assert_eq!(wb.config().engine.engines[0].command, typed);
        fs::write(&path, "previous").unwrap();
        a.layer(Kind::Ikatago).session.insert(USER.into(), "temporary".into());
        wb.set_java_password_store(a.clone());
        let java = root.join("java");
        fs::create_dir(&java).unwrap();
        fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[
            {"name":"Current", "command":"ikatago --username Alice --password new-shared --platform offline", "useJavaSSH":true,
             "userName":"go", "ip":"offline.invalid"}
        ]}}).to_string()).unwrap();
        let read = || read_engines(&JavaSource::new(&java, None)).unwrap();
        let preview = wb.preview_java_engines(read());
        let choice = JavaEngineChoice { index: 0, replace_id: replace.then(|| "Current".into()) };
        let CommandResult::JavaCredentialChecked { token, overwrite: true } = wb.check_java_credential(preview.id, choice.clone(), Kind::Ikatago).unwrap() else { panic!() };
        let before = files(root);
        let submit = |wb: &mut Workbench, shared| wb.apply_java_engines_with_credentials(preview.id, std::slice::from_ref(&choice),
            replace, None, read(), &[JavaCredentialConsent { token, shared }]).unwrap();
        assert_eq!(submit(&mut wb, false), Err("product.jei_sharedRequired"));
        assert_eq!(files(root), before);
        let report = submit(&mut wb, true).unwrap();
        assert_eq!(report[0].credentials[1].result, Some(JavaCredentialResult::Copied));
        let linked = if replace { format!("{marker} --platform offline") } else { marker.to_owned() };
        assert_eq!(wb.config().matches.first.commands, linked);
        assert_eq!(wb.config().matches.second.commands, other);
        assert_eq!(wb.config().engine.engines[0].command, linked);
        assert_eq!(wb.config().engine.engines[1].command, marker);
        assert_eq!(wb.config().engine.engines[2].command, other);
        assert_eq!(a.ika.read(USER).as_deref(), Some("new-shared"));
        wb.save_engine_settings(wb.config().engine.engines.clone(), lizzie_core::engine::profile::EngineStartup::Empty).unwrap();
        drop(wb);
        let reopened = accounts(&vault);
        let mut wb = open(root);
        wb.set_ikatago_passwords(reopened.ika.clone());
        assert_eq!(reopened.ika.read(USER).as_deref(), Some("new-shared"));
        assert_eq!(wb.config().matches.first.commands, linked);
        let data = fs::read_to_string(storage.config_file).unwrap();
        assert!(!data.contains("old-local") && !data.contains("new-shared"));
    }
}

#[test]
fn a_session_password_is_never_promoted_or_reported_as_durable() {
    use JavaCredentialResult::*;
    for (disk, session, expected) in [(None, true, SessionOnly), (Some("stored"), true, SessionOverride),
        (Some("stored"), false, Existing), (None, false, Missing), (Some("invalid"), false, Unavailable),
        (Some("invalid"), true, SessionUnverified)] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let vault = root.join("vault");
        let a = Arc::new(accounts(&vault));
        fs::create_dir(&vault).unwrap();
        let identities = [(Kind::Ssh, SSH), (Kind::Ikatago, USER)];
        for (kind, account) in identities {
            let mut layer = a.layer(kind);
            if session { layer.session.insert(account.into(), "temporary".into()); }
            if let Some(value) = disk {
                let path = Store::test_file(&vault, layer.kind, &case_kept_account(account));
                fs::write(path, if value == "invalid" { &[0xff] } else { value.as_bytes() }).unwrap();
            }
        }
        let before = files(&vault);
        let java = root.join("java");
        fs::create_dir(&java).unwrap();
        fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[
            {"name":"Remote", "command":"ikatago --username Alice --password omitted", "useJavaSSH":true,
             "userName":"go", "ip":"offline.invalid", "password":ENCODED}
        ]}}).to_string()).unwrap();
        let mut wb = open(root);
        wb.set_java_password_store(a.clone());
        let read = || read_engines(&JavaSource::new(&java, None)).unwrap();
        let id = wb.preview_java_engines(read()).id;
        for (kind, _) in identities {
            if disk == Some("invalid") { assert!(wb.check_java_credential(id, choice(0), kind).is_err()); }
            else { check(&mut wb, id, 0, kind, session || disk.is_some()); }
        }
        let prepared = wb.java_engine_selection(id, &[0], vec![]).unwrap()();
        let CommandResult::JavaEnginesPlan { plan, bytes: None, .. } = wb.finish_java_engine_selection(prepared) else { panic!() };
        wb.begin_selected_engine_import(id, plan, &[choice(0)]).unwrap();
        let report = wb.apply_java_engines(id, &[choice(0)], false, None, read()).unwrap().unwrap();
        assert_eq!(report[0].credentials.iter().map(|c| c.result).collect::<Vec<_>>(), [Some(expected), Some(expected)]);
        assert_eq!(files(&vault), before);
        drop(wb);
        let reopened = accounts(&vault);
        assert_eq!(open(root).config().engine.engines.len(), 1);
        for (kind, account) in identities {
            assert_eq!(a.layer(kind).session.contains_key(account), session);
            if disk == Some("invalid") { assert!(reopened.snapshot(kind, account).is_err()); }
            else { assert_eq!(state(&reopened, kind, account), (disk.map(str::to_owned), None)); }
        }
    }
}

#[test]
fn ambiguous_shell_words_are_not_local_password_arguments() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let java = root.join("java");
    fs::create_dir(&java).unwrap();
    fs::create_dir(java.join("engines")).unwrap();
    fs::write(java.join("engines/ikatago"), "offline").unwrap();
    let mut entries: Vec<_> = [r#""A\$B""#, r#""$HOME""#, "A\\ B", "`whoami`", "'unclosed", "abc*", r#""two words""#].iter()
        .enumerate().map(|(i, word)| json!({"name":format!("Remote {i}"),"useJavaSSH":true,"ip":"offline.invalid","userName":"go",
            "command":format!("ikatago --username Alice --password {word}")})).collect();
    entries.push(json!({"name":"Local", "command":r#"engines/ikatago --username local --password "A\$B""#}));
    fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":entries}}).to_string()).unwrap();
    let vault = root.join("vault");
    let a = Arc::new(accounts(&vault));
    let mut wb = open(root);
    wb.set_java_password_store(a.clone());
    let read = || read_engines(&JavaSource::new(&java, None)).unwrap();
    let preview = wb.preview_java_engines(read());
    for row in &preview.rows[..6] {
        assert_eq!(row.skip, Some(lizzie_core::api::JavaEngineSkip::Credentials));
        assert!(row.credentials.is_empty());
        assert!(wb.check_java_credential(preview.id, choice(row.index), Kind::Ikatago).is_err());
    }
    for row in &preview.rows[6..] { assert_eq!(row.skip, None, "{}: {:?}", row.name, row.problems); }
    let grants = [6, 7].map(|index| check(&mut wb, preview.id, index, Kind::Ikatago, false));
    wb.apply_java_engines_with_credentials(preview.id, &[choice(6), choice(7)], false, None, read(), &grants).unwrap().unwrap();
    assert_eq!(state(&a, Kind::Ikatago, USER).0.as_deref(), Some("two words"));
    assert_eq!(state(&a, Kind::Ikatago, "local").0.as_deref(), Some(r"A\$B"));
    assert_eq!(open(root).config().engine.engines.len(), 2);
}

#[test]
fn a_second_credential_write_failure_undoes_the_first_and_never_saves() {
    let tmp = tempfile::tempdir().unwrap();
    let a = accounts(tmp.path());
    // The file-backed test store can read an absent entry but cannot write a missing parent.
    for (kind, other) in [(Kind::Ssh, Kind::Ikatago), (Kind::Ikatago, Kind::Ssh)] {
        let absent = a.snapshot(other, "missing/user").unwrap();
        for previous in [None, Some("existing")] {
            if let Some(value) = previous {
                let layer = a.layer(kind);
                layer.store.write(layer.kind, "first", value).unwrap();
            }
            a.layer(kind).session.insert("first".into(), "session".into());
            let before = a.snapshot(kind, "first").unwrap();
            let writes = [PasswordWrite { kind, account: "first", before: &before, value: "updated" },
                PasswordWrite { kind: other, account: "missing/user", before: &absent, value: "second" }];
            assert_eq!(a.commit(&writes, &mut || panic!("saved a partial batch")).unwrap_err().message, "product.jei_store");
            assert_eq!(state(&a, kind, "first"), (previous.map(String::from), Some("session".into())));
            assert_eq!(state(&accounts(tmp.path()), kind, "first"), (previous.map(String::from), None));
            assert_eq!(state(&a, other, "missing/user"), (None, None));
        }
    }
}
