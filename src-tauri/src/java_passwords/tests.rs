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

fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(path) = stack.pop() {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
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
        let port = Arc::new(Observed { accounts: accounts(&vault), root: root.into(), fail: AtomicBool::new(true) });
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
        for step in ["stop", "read", "changed", "save", "retry"] {
            let plan = wb.java_engine_selection(id, &[0, 1]).unwrap()();
            let CommandResult::JavaEnginesPlan { plan, bytes: Some(_), .. } = wb.finish_java_engine_selection(plan) else { panic!("no copy plan") };
            let job = wb.selected_engine_copy(id, plan, &[0, 1]).unwrap();
            assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
            if step == "stop" { assert!(wb.cancel_selected_engine_copy(plan)); }
            if step == "read" { fs::write(&ika, [0xff]).unwrap(); }
            if step == "changed" { fs::write(&ika, "independent change").unwrap(); }
            if step == "retry" { port.fail.store(false, Ordering::SeqCst); }
            let result = wb.apply_java_engines_with_credentials(id, &[choice(0), choice(1)], false, Some(plan), read(), &grants);
            match step {
                "stop" => assert_eq!(result.unwrap(), Err(IMPORT_COPY_STOPPED)),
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
