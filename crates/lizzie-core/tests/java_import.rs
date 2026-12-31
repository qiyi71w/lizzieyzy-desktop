//! Importing the fixed Java program's settings through the public workbench operations: the
//! Java files (`config.txt`, `persist`, written the way `Config.java` writes them) are only read;
//! this product's settings change only on a confirmed, complete import; credentials are copied
//! only when confirmed and never appear in the preview or report.

// The Java `config.txt` fixture is one large `json!` literal.
#![recursion_limit = "256"]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use lizzie_core::appearance::ThemeSettings;
use lizzie_core::api::{EngineProblem, ImportFailure, ImportReason, ImportStatus, ImportTarget, JavaImportView, MatchCommand};
use lizzie_core::engine::gtp::{split_command, LaunchSpec};
use lizzie_core::engine::profile::{EngineKomi, EngineProfile, EngineStartup};
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::java_import::{self, JavaSource};
use lizzie_core::layout::{Format, LayoutId};
use lizzie_core::settings::{
    BigWinrateSettings, BigWinrateStyle, Config, DisplaySettings, EstimateStyle, FramePlacement, HawkeyeBranch,
    HawkeyePeriod, Language, MatchIdentity, MatchSettings, MoveRankMode, Onboarding, OnboardingSource, OnboardingStep, Persisted, ProblemSide,
    ProblemSort, ProxyMode, Storage, SubBoardMode, WindowPlacement,
};
use lizzie_core::workbench::{Workbench, IMPORT_NEEDS_REPLACE, IMPORT_STALE, SETTINGS_SAVE_FAILED};
use serde_json::json;

/// Records what would be launched; no process is started.
#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<LaunchSpec>>>);

impl Launcher for Recorder {
    fn launch(&self, _: InstanceId, spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        self.0.lock().unwrap().push(spec.clone());
        Err(std::io::Error::other("not started in tests"))
    }
}

fn storage(dir: &Path) -> Storage {
    Storage::in_dirs(&dir.join("config"), &dir.join("data"))
}

fn workbench(dir: &Path, launcher: Recorder) -> Workbench {
    Workbench::new(storage(dir), Some("zh-CN"), Box::new(launcher), Vec::new())
}

const SECRETS: [&str; 3] = ["UPLOAD-SECRET", "SSH-SECRET", "TOKEN-SECRET"];

/// A Java work directory (with a space in its name) holding the files one Java profile has.
fn java_dir(root: &Path) -> PathBuf {
    let dir = root.join("Lizzie Next");
    for f in ["engines/fake-katago", "weights/model.bin.gz", "cfg/gtp.cfg"] {
        std::fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
        std::fs::write(dir.join(f), "x").unwrap();
    }
    std::fs::create_dir_all(dir.join("save")).unwrap();
    let recent: Vec<_> = (1..=6).map(|i| json!({ "path": format!("/games/{i}.sgf") })).collect();
    let config = json!({
        "ui": {
            "read-komi": false,
            "load-sgf-last": true,
            "show-replace-file-hint": false,
            "append-winrate-to-comment": false,
            "play-sound": false,
            "allow-double-click": false,
            "always-gotolast-onlive": true,
            "open-html-onlive": false,
            "allow-drag": true,
            "show-right-menu": false,
            "show-new-board-hint": false,
            "show-markup-tools": true,
            "other-size-width": 7,
            "other-size-height": 99,
            "no-capture": true,
            "use-language": 2,
            "limit-time": false,
            "limit-playout": "true",
            "limit-playouts": 5000,
            "show-ponder-limited-tips": false,
            "auto-check-engine-alive": false,
            "always-gtp": false,
            "kata-rules": "japanese",
            "auto-load-kata-rules": true,
            "txt-kata-engine-pda": "0.5",
            "chk-kata-engine-pda": true,
            "recent-file-paths": recent,
            "autoload-default": false,
            "autoload-last": true,
            "autoload-empty": false,
            "default-engine": 0,
            "last-engine": 0,
            "board-theme": "wood",
            "enable-startup-benchmark": true,
            "network-proxy-mode": "manual",
            "network-proxy-host": "127.0.0.1",
            "network-proxy-port": "7897",
            "win-rate-always-black": true,
            "show-katago-score-lead-with-komi": true,
            "auto-quick-analyze-on-load": false,
            "analysis-engine-command": "engines/fake-katago analysis -model weights/model.bin.gz -config cfg/gtp.cfg",
            "analysis-engine-command-customized": true,
            "analysis-max-visits": 0,
            "batch-analysis-playouts": 300,
            "analysis-reuse-current-engine": true,
            "quick-analysis-lightweight-model-enabled": true,
            "is-showing-blunder-table": true,
            "problem-list-side-filter": "white",
            "problem-list-sort": "move-desc",
            "problem-list-winrate-threshold": 5.5,
            "up-load-passwd": SECRETS[0],
        },
        "leelaz": {
            "max-analyze-time-seconds": 30,
            "limit-max-suggestion": -3,
            "limit-branch-length": 8,
            "analyze-update-interval-centisec": 20,
            "fast-engine-change": false,
            "enable-lizzie-cache": false,
            "stop-at-empty-board": true,
            "engine-settings-list": [
                {
                    "id": "java-0",
                    "name": "Local",
                    "command": "engines/fake-katago gtp -model weights/model.bin.gz -config cfg/gtp.cfg",
                    "initialCommand": "time_settings 0 1 0",
                    "isDefault": true,
                    "preload": false,
                    "komi": 6.5,
                    "width": 19,
                    "height": 19,
                    "useJavaSSH": false,
                    "ip": "", "port": "", "userName": "", "password": "", "useKeyGen": false, "keyGenPath": "",
                    "threadPolicy": {
                        "source": "BENCHMARK", "sourceRevision": 3, "katago-benchmark-threads": 12,
                        "katago-benchmark-backend": "CUDA", "environment": { "engine": "engines/fake-katago" },
                    },
                    "gtpConfigurationProtocol": "katago-gtp-config-v1",
                    "gtpConfigurationProfile": { "maxVisits": 800 },
                    "managedProfileType": "bundled-katago",
                    "managedProfileCommand": "engines/fake-katago gtp",
                },
                {
                    "id": "java-1",
                    "name": "Broken",
                    "command": "/nonexistent/katago gtp -model /nonexistent/model.bin.gz",
                    "width": 9,
                    "height": 99,
                },
                {
                    "id": "java-2",
                    "name": "Remote",
                    "command": "katago gtp",
                    "useJavaSSH": true,
                    "ip": "10.0.0.1",
                    "userName": "go",
                    "password": SECRETS[1],
                },
                {
                    "id": "java-3",
                    "name": "Proxy",
                    "command": format!("engines/fake-katago --token {}", SECRETS[2]),
                },
            ],
        },
        "logging": { "diagnosticsEnabled": false },
    });
    std::fs::write(dir.join("config.txt"), serde_json::to_string_pretty(&config).unwrap()).unwrap();
    let persist = json!({
        "filesystem": { "last-folder": "/games", "last-image-folder": "/images" },
        "ui-persist": { "main-window-position": [10, 20, 1500, 900], "window-maximized": false },
        "autosave": {},
    });
    std::fs::write(dir.join("persist"), serde_json::to_string_pretty(&persist).unwrap()).unwrap();
    dir
}

/// Every file under `dir` with its bytes, to show the Java folder is untouched.
fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                out.push((p.clone(), Vec::new()));
                stack.push(p);
            } else {
                out.push((p.clone(), std::fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn preview(wb: &mut Workbench, dir: &Path) -> lizzie_core::api::ImportPreviewView {
    let candidate = java_import::read(&JavaSource::new(dir, None)).unwrap();
    wb.preview_java_import(candidate)
}

fn item<'a>(items: &'a [lizzie_core::api::ImportItemView], key: &str) -> &'a lizzie_core::api::ImportItemView {
    items
        .iter()
        .find(|i| i.key == key)
        .unwrap_or_else(|| panic!("no item {key}"))
}

fn additions(indices: &[u32]) -> Vec<lizzie_core::api::JavaEngineChoice> {
    indices.iter().map(|&index| lizzie_core::api::JavaEngineChoice { index, replace_id: None }).collect()
}

fn saved_config(dir: &Path) -> Config {
    serde_json::from_slice(&std::fs::read(storage(dir).config_file).unwrap()).unwrap()
}

#[test]
fn engine_selection_appends_only_the_checked_profiles_and_keeps_the_session() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let source = JavaSource::new(&java, None);
    let before = snapshot(&java);
    let product = tmp.path().join("product");
    let recorder = Recorder::default();
    let mut wb = workbench(&product, recorder.clone());
    wb.set_onboarding(Onboarding::Completed).unwrap();
    wb.save_engine_settings(vec![EngineProfile::default()], EngineStartup::Default).unwrap();
    wb.set_komi(2.5).unwrap();
    wb.set_analyze_sides(false, true);
    let mut expected = saved_config(&product);
    let data = product.join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("untouched"), "other resources").unwrap();
    let data_before = snapshot(&data);
    let persisted = wb.persisted().clone();
    let prior = wb.view(false);
    let preview = wb.preview_java_engines(java_import::read_engines(&source).unwrap());
    assert_eq!(preview.rows.len(), 4);
    assert!(preview.rows[0].skip.is_none());
    assert!(preview.rows[1].skip.is_some() && preview.rows[3].skip.is_some());
    assert!(preview.rows[2].skip.is_none());
    assert!(!preview.rows[2].credentials[0].available);
    let report = wb.apply_java_engines(preview.id, &additions(&[0]), false, None, java_import::read_engines(&source).unwrap()).unwrap().unwrap();
    for text in [serde_json::to_string(&preview).unwrap(), serde_json::to_string(&report).unwrap()] {
        assert!(SECRETS.iter().all(|s| !text.contains(s)));
    }
    assert!(report[0].depends_on_java);
    let after = wb.view(false);
    assert_eq!(prior.document, after.document);
    assert_eq!(prior.position, after.position);
    assert_eq!(prior.engine.foreground, after.engine.foreground);
    assert_eq!(prior.engine.paused, after.engine.paused);
    assert_eq!(prior.engine.analysing, after.engine.analysing);
    assert_eq!(prior.engine.analyze_black, after.engine.analyze_black);
    assert_eq!(prior.engine.analyze_white, after.engine.analyze_white);
    assert_eq!(wb.persisted(), &persisted);
    assert_eq!(snapshot(&data), data_before);
    let logs = wb.take_logs().into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n");
    assert!(logs.contains("1 added, 0 replaced, 3 skipped") && logs.contains("requires Java folders"));
    assert!(logs.contains("Repair") && logs.contains("Credentials"));
    assert!(SECRETS.iter().all(|s| !logs.contains(s)));
    assert!(recorder.0.lock().unwrap().is_empty());
    let reopened = workbench(&product, recorder.clone());
    let engine = &reopened.config().engine;
    assert_eq!(engine.default_index(), Some(1));
    let local = &engine.engines[1];
    assert_eq!(Some(&local.id), report[0].added_id.as_ref());
    assert_ne!(local.id, "java-0");
    assert_eq!(local.name, "Local");
    assert_eq!(local.initial_command, "time_settings 0 1 0");
    assert_eq!(local.komi, EngineKomi::Fixed(6.5));
    let policy = local.thread_policy.as_ref().unwrap();
    assert_eq!((policy.source_revision, policy.threads, policy.backend.as_str()), (3, 12, "CUDA"));
    assert_eq!(local.gtp_configuration.as_ref().unwrap().profile["maxVisits"], 800);
    assert!(policy.environment.is_some());
    assert_eq!(split_command(&local.command)[0], java.join("engines/fake-katago").to_str().unwrap());
    expected.engine.engines.push(local.clone());
    assert_eq!(engine.java_origins.keys().collect::<Vec<_>>(), [&local.id]);
    expected.engine.java_origins.clone_from(&engine.java_origins);
    assert_eq!(saved_config(&product), expected);
    assert_eq!(snapshot(&java), before);
}

#[test]
fn full_import_also_keeps_the_java_origin_for_later_engine_only_comparison() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let source = JavaSource::new(&java, None);
    let write = |name: &str, arg: &str| std::fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[
        {"id":"stable", "name":name, "command":format!("engines/fake-katago {arg}")},
        {"id":"not-imported", "name":"private", "command":"engines/fake-katago --token EXAMPLE-ONLY"}
    ]}}).to_string()).unwrap();
    write("Alpha", "one");
    let mut wb = workbench(&product, Recorder::default());
    let p = wb.preview_java_import(java_import::read(&source).unwrap());
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    drop(wb);
    write("Beta", "two");
    let mut wb = workbench(&product, Recorder::default());
    assert_eq!(wb.config().engine.java_origins.len(), 1);
    let view = wb.preview_java_engines(java_import::read_engines(&source).unwrap());
    let old = &view.rows[0].conflicts[0];
    assert!(old.previous_import);
    assert_eq!(old.name, "Alpha");
    assert!(old.differences.contains(&lizzie_core::api::JavaEngineDifference::Command));
    assert!(!serde_json::to_string(&view).unwrap().contains("EXAMPLE-ONLY"));
}
#[test]
fn a_changed_java_entry_is_not_preselected_after_renaming_both_ends() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let source = JavaSource::new(&java, None);
    let read = || java_import::read_engines(&source).unwrap();
    let config = |name: &str, arg: &str| {
        std::fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[
            {"id":"unique-java-source", "name": name, "command":format!("engines/fake-katago {arg}")}
        ]}}).to_string()).unwrap();
    };
    config("Local", "one");
    let mut wb = workbench(&product, Recorder::default());
    let first = wb.preview_java_engines(read());
    wb.apply_java_engines(first.id, &additions(&[0]), false, None, read()).unwrap().unwrap();
    let mut entries = wb.config().engine.engines.clone();
    entries[0].name = "My own".into();
    wb.save_engine_settings(entries, EngineStartup::Empty).unwrap();
    config("Updated", "two");
    let mut reopened = workbench(&product, Recorder::default());
    let p = reopened.preview_java_engines(read());
    assert_eq!(p.rows[0].skip, Some(lizzie_core::api::JavaEngineSkip::Conflict));
}

#[test]
fn engine_selection_rechecks_inputs_and_keeps_a_failed_batch_retryable_once() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let recorder = Recorder::default();
    let mut wb = workbench(&product, recorder.clone());
    wb.set_onboarding(Onboarding::Completed).unwrap();
    let disk = snapshot(&product);
    let session = wb.config().clone();
    let source = JavaSource::new(&java, None);
    let read = || java_import::read_engines(&source).unwrap();
    let old = wb.preview_java_engines(read());
    let p = wb.preview_java_engines(read());
    for (id, indices) in [(old.id, &[0][..]), (p.id, &[]), (p.id, &[0, 0]), (p.id, &[0, 1]), (p.id, &[8])] {
        assert_eq!(wb.apply_java_engines(id, &additions(indices), false, None, read()).unwrap(), Err(IMPORT_STALE));
    }
    std::fs::write(java.join("weights/model.bin.gz"), "different").unwrap();
    assert_eq!(wb.apply_java_engines(p.id, &additions(&[0]), false, None, read()).unwrap(), Err(IMPORT_STALE));
    let p = wb.preview_java_engines(read());
    let failed = without_settings_file(&product, || wb.apply_java_engines(p.id, &additions(&[0]), false, None, read()));
    assert!(failed.is_err_and(|e| e.message.starts_with(SETTINGS_SAVE_FAILED)));
    assert_eq!(snapshot(&product), disk);
    assert_eq!(wb.config(), &session);
    wb.apply_java_engines(p.id, &additions(&[0]), false, None, read()).unwrap().unwrap();
    assert_eq!(wb.apply_java_engines(p.id, &additions(&[0]), false, None, read()).unwrap(), Err(IMPORT_STALE));
    assert_eq!(saved_config(&product).engine.engines.len(), 1);
    let conflict = wb.preview_java_engines(read());
    assert_eq!(conflict.rows[0].skip, Some(lizzie_core::api::JavaEngineSkip::Conflict));
    assert!(conflict.rows[0].conflicts[0].differences.is_empty());
    assert!(conflict.rows[0].conflicts[0].previous_import);
    assert!(recorder.0.lock().unwrap().is_empty());
}

#[test]
fn compare_and_keep_both_uses_unique_names_and_recognizes_each_copy_after_reopen() {
    use lizzie_core::api::{JavaEngineDifference as Diff, JavaEngineSkip};
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let source = JavaSource::new(&java, None);
    let read = || java_import::read_engines(&source).unwrap();
    let mut wb = workbench(&product, Recorder::default());
    let entries = json!({"leelaz":{"engine-settings-list":[
        {"name":"Same", "command":"engines/fake-katago gtp", "id":"../../sensitive-token"},
        {"name":"Same", "command":"engines/fake-katago changed", "id":"../../sensitive-token"},
        {"name":"Other", "command":"engines/fake-katago  gtp"},
        {"name":"Same", "command":"engines/fake-katago gtp", "width":13, "height":13, "komi":6.5},
        {"name":"Same", "command":"engines/fake-katago gtp"}
    ]}});
    std::fs::write(java.join("config.txt"), entries.to_string()).unwrap();
    let p = wb.preview_java_engines(read());
    assert_eq!(p.rows[0].skip, None);
    assert!(p.rows[1..].iter().all(|row| row.skip == Some(JavaEngineSkip::Conflict)));
    assert_eq!(p.rows[1].append_name, "Same (2)");
    assert_eq!(p.rows[1].conflicts[0].differences, [Diff::Command]);
    assert_eq!(p.rows[2].conflicts[0].differences, [Diff::Name]);
    assert_eq!(p.rows[3].conflicts[0].differences, [Diff::Board, Diff::Komi]);
    assert_eq!(p.rows[3].conflicts[0].target_id, None);
    assert!(p.rows[4].conflicts[0].differences.is_empty());
    let report = wb.apply_java_engines(p.id, &additions(&[3, 2, 1, 0]), false, None, read()).unwrap().unwrap();
    assert_eq!(report[4].skip, Some(JavaEngineSkip::Conflict));
    let mut wb = workbench(&product, Recorder::default());
    let list = &wb.config().engine.engines;
    assert_eq!(list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Same", "Same (2)", "Other", "Same (3)"]);
    assert_eq!(list.iter().map(|e| &e.id).collect::<std::collections::HashSet<_>>().len(), 4);
    assert_eq!(list[3].width, 13);
    assert_eq!(list[3].komi, EngineKomi::Fixed(6.5));
    assert!(!std::fs::read_to_string(storage(&product).config_file).unwrap().contains("sensitive-token"));
    let again = wb.preview_java_engines(read());
    for (i, saved) in report[..4].iter().enumerate() {
        let target = again.rows[i].conflicts.iter().find(|c| c.target_id == saved.added_id).unwrap();
        assert!(target.previous_import && target.differences.is_empty(), "{target:?}");
    }
}

#[test]
fn replacing_is_confirmed_unique_atomic_and_bound_to_the_previewed_entries() {
    use lizzie_core::api::JavaEngineChoice;
    use lizzie_core::engine::dialect::{CategoryChoice, CategorySource, EngineCategory};
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let recorder = Recorder::default();
    let mut wb = workbench(&product, recorder.clone());
    let source = JavaSource::new(&java, None);
    let read = || java_import::read_engines(&source).unwrap();
    let config = |version: u32| json!({"leelaz":{"engine-settings-list":[
        {"name":"A", "id":"sourceA", "command":format!("engines/fake-katago a{version}"), "preload":true},
        {"name":"B", "id":"sourceB", "command":format!("engines/fake-katago b{version}")},
        {"name":"A", "command":"engines/fake-katago c"}
    ]}});
    std::fs::write(java.join("config.txt"), config(1).to_string()).unwrap();
    let p = wb.preview_java_engines(read());
    wb.apply_java_engines(p.id, &additions(&[0, 1]), false, None, read()).unwrap().unwrap();
    let mut settings = wb.config().clone();
    let a = settings.engine.engines[0].id.clone();
    let b = settings.engine.engines[1].id.clone();
    settings.engine.startup = EngineStartup::Last;
    settings.engine.last_engine = Some(b.clone());
    settings.engine.engines[1].category = Some(CategoryChoice { category: EngineCategory::Gomoku, source: CategorySource::Basicrule });
    settings.engine.engines[1].preload = true;
    std::fs::write(storage(&product).config_file, serde_json::to_vec(&settings).unwrap()).unwrap();
    let mut wb = workbench(&product, recorder.clone());
    std::fs::write(java.join("config.txt"), config(2).to_string()).unwrap();
    let p = wb.preview_java_engines(read());
    let replace = |index, id: &str| JavaEngineChoice { index, replace_id: Some(id.to_owned()) };
    let choices = [replace(0, &a), replace(1, &b), JavaEngineChoice { index: 2, replace_id: None }];
    let before = snapshot(&product);
    let session = wb.config().clone();
    assert_eq!(wb.apply_java_engines(p.id, &choices, false, None, read()).unwrap(), Err(IMPORT_NEEDS_REPLACE));
    assert_eq!(wb.apply_java_engines(p.id, &[replace(0, &a), replace(2, &a)], true, None, read()).unwrap(), Err(IMPORT_STALE));
    assert_eq!(wb.apply_java_engines(p.id, &[replace(0, &b)], true, None, read()).unwrap(), Err(IMPORT_STALE));
    let result = without_settings_file(&product, || wb.apply_java_engines(p.id, &choices, true, None, read()));
    assert!(result.is_err_and(|e| e.message.starts_with(SETTINGS_SAVE_FAILED)));
    assert_eq!(snapshot(&product), before);
    assert_eq!(*wb.config(), session);
    assert_eq!(workbench(&product, recorder.clone()).config().engine, session.engine);
    let report = wb.apply_java_engines(p.id, &choices, true, None, read()).unwrap().unwrap();
    assert_eq!(report[0].replaced_id.as_ref(), Some(&a));
    assert_eq!(report[1].replaced_id.as_ref(), Some(&b));
    assert_eq!(report[1].category, EngineCategory::Gomoku);
    assert!(report[2].added_id.is_some() && report[2].replaced_id.is_none());
    assert_eq!(wb.apply_java_engines(p.id, &choices, true, None, read()).unwrap(), Err(IMPORT_STALE));
    let mut wb = workbench(&product, recorder.clone());
    let settings = &wb.config().engine;
    let list = &settings.engines;
    // The first row already reserved its own keep-both name in the preview.
    assert_eq!(p.rows[2].append_name, "A (3)");
    assert_eq!(list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["A", "A (3)", "B"]);
    assert_eq!((&list[0].id, &list[2].id), (&a, &b));
    assert!(list[0].command.ends_with(" a2") && list[2].command.ends_with(" b2"));
    assert!(list.iter().all(|e| !e.preload));
    assert_eq!(list[2].category, Some(CategoryChoice { category: EngineCategory::Gomoku, source: CategorySource::User }));
    assert_eq!((settings.default_index(), settings.startup_index()), (Some(0), Some(2)));
    assert_eq!(settings.java_origins.len(), 3);
    let mut edited = list.clone();
    let p = wb.preview_java_engines(read());
    edited[0].command = "changed".into();
    wb.save_engine_settings(edited.clone(), EngineStartup::Last).unwrap();
    assert_eq!(wb.apply_java_engines(p.id, &choices, true, None, read()).unwrap(), Err(IMPORT_STALE));
    let p = wb.preview_java_engines(read());
    edited.remove(0);
    wb.save_engine_settings(edited, EngineStartup::Last).unwrap();
    let after_delete = snapshot(&product);
    assert_eq!(wb.apply_java_engines(p.id, &choices, true, None, read()).unwrap(), Err(IMPORT_STALE));
    assert_eq!(snapshot(&product), after_delete);
    assert!(!wb.config().engine.java_origins.contains_key(&a));
    assert!(recorder.0.lock().unwrap().is_empty());
}

#[test]
fn engine_selection_keeps_group_and_startup_choices_and_uses_source_not_click_order() {
    use lizzie_core::engine::dialect::{CategoryChoice, CategorySource, EngineCategory};
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let gomoku = CategoryChoice { category: EngineCategory::Gomoku, source: CategorySource::User };
    let existing = json!({"engine": {"startup":"Last", "lastEngine":"go", "categoryOrder":["Gomoku","Go","Caro"],
        "engines":[{"name":"Gomoku", "id":"gm", "command":"first", "isDefault":true, "preload":true, "category":gomoku},
                   {"name":"Go", "id":"go", "command":"second"}]}});
    std::fs::create_dir_all(product.join("config")).unwrap();
    std::fs::write(storage(&product).config_file, existing.to_string()).unwrap();
    let config = json!({"leelaz":{"engine-settings-list":[
        {"name":"A","id":"gm", "command":"engines/fake-katago a", "preload":true, "komi":7.5},
        {"name":"B", "command":"engines/fake-katago b", "width":15, "height":15, "category":gomoku},
        {"name":"C", "command":"engines/fake-katago c", "isDefault":true},
        {"name":"D", "command":"engines/fake-katago d"},
        {"name":"A", "command":"engines/fake-katago other"}
    ]}});
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let source = JavaSource::new(&java, None);
    let read = || java_import::read_engines(&source).unwrap();
    let recorder = Recorder::default();
    let mut wb = workbench(&product, recorder.clone());
    let before = wb.config().engine.clone();
    let p = wb.preview_java_engines(read());
    assert_eq!(p.rows[0].shared_with, [1, 2, 3, 4]);
    let rows = wb.apply_java_engines(p.id, &additions(&[2, 1, 0]), false, None, read()).unwrap().unwrap();
    use lizzie_core::api::JavaEngineSkip;
    assert_eq!(rows[3].skip, Some(JavaEngineSkip::Unselected));
    assert_eq!(rows[4].skip, Some(JavaEngineSkip::Conflict));
    let reopened = workbench(&product, recorder.clone());
    let settings = &reopened.config().engine;
    let engines = &settings.engines;
    assert_eq!(engines.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Gomoku", "B", "Go", "A", "C"]);
    assert_eq!((engines[1].width, engines[1].height, engines[1].category), (15, 15, Some(gomoku)));
    assert_eq!(engines[3].komi, EngineKomi::FollowRules);
    assert_ne!(engines[3].id, "gm");
    assert!(!engines[3].preload);
    assert_eq!((&engines[0], &engines[2]), (&before.engines[0], &before.engines[1]));
    assert_eq!(settings.category_order, before.category_order);
    assert_eq!((settings.startup, settings.last_engine.as_deref()), (EngineStartup::Last, Some("go")));
    assert_eq!((settings.default_index(), settings.startup_index()), (Some(0), Some(2)));
    assert!(recorder.0.lock().unwrap().is_empty());
}

#[test]
fn engine_comparison_uses_the_launch_directory_and_displays_safe_changed_values() {
    use lizzie_core::api::JavaEngineDifference as Diff;
    let dir = tempfile::tempdir().unwrap();
    let java = dir.path();
    let cfg = java.join("conf");
    let bin = java.join("install/bin");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let exe = bin.join("katago");
    let ini = cfg.join("gtp.cfg");
    std::fs::write(&exe, "test").unwrap();
    std::fs::write(&ini, "cfg").unwrap();
    let mut wb = Workbench::new(storage(java), None, Box::new(Recorder::default()), vec![cfg]);
    let profile = EngineProfile {
        name: "A".into(), command: format!("{} gtp -config gtp.cfg", exe.display()),
        initial_command: "time_settings 10 1 2".into(), ..Default::default()
    };
    wb.save_engine_settings(vec![profile], EngineStartup::Empty).unwrap();
    let cmd = format!("{} gtp -config {}", exe.display(), ini.display());
    let settings = json!({"leelaz":{"engine-settings-list":[
        {"name":"A", "command":cmd, "initialCommand":"time_settings 20 3 4",
         "threadPolicy":{"source":"BENCHMARK","katago-benchmark-threads":8},
         "gtpConfigurationProtocol":"gtp", "gtpConfigurationProfile":{"maxVisits":900,"token":{"text":"OFFLINE-ONLY"}}},
        {"name":"Alias", "command":cmd.replace("/bin/", "/bin/./")}
    ]}});
    std::fs::write(java.join("config.txt"), settings.to_string()).unwrap();
    let p = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(java, None)).unwrap());
    let c = &p.rows[0].conflicts[0];
    assert!(c.differences.contains(&Diff::Command));
    assert!(c.values.contains(&(Diff::Initial, "time_settings 20 3 4".into(), "time_settings 10 1 2".into())));
    assert!(c.values.iter().any(|(f, s, _)| *f == Diff::Threads && s.contains("threads=8")));
    assert!(c.values.iter().any(|(f, s, _)| *f == Diff::Gtp && s.contains("maxVisits=900")));
    assert!(!serde_json::to_string(&p).unwrap().contains("OFFLINE-ONLY"));
    let alias = p.rows[1].conflicts.iter().find(|c| c.target_id.is_none()).unwrap();
    assert!(!alias.differences.contains(&Diff::Command));
}

#[test]
fn replacement_distinguishes_local_namesakes_without_exposing_wrapped_commands() {
    use lizzie_core::api::{JavaEngineChoice, JavaEngineDifference};
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let source = JavaSource::new(&java, None);
    let read = || java_import::read_engines(&source).unwrap();
    let existing = json!({"engine":{"engines":[
        {"name":"Same", "id":"first", "command":"sshpass -p OFFLINE-FIXTURE-A ssh one"},
        {"name":"Same", "id":"other", "command":"sshpass -p OFFLINE-FIXTURE-B ssh two"}
    ]}});
    std::fs::create_dir_all(product.join("config")).unwrap();
    std::fs::write(storage(&product).config_file, existing.to_string()).unwrap();
    std::fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[
        {"name":"Same", "command":"engines/fake-katago gtp"}
    ]}}).to_string()).unwrap();
    let mut wb = workbench(&product, Recorder::default());
    let p = wb.preview_java_engines(read());
    assert!(!serde_json::to_string(&p).unwrap().contains("OFFLINE-FIXTURE"));
    let targets = &p.rows[0].conflicts;
    assert_eq!(targets.len(), 2);
    assert!(targets.iter().all(|t| t.differences.contains(&JavaEngineDifference::Command) && t.replacement_name == "Same (2)"));
    let choice = JavaEngineChoice { index: 0, replace_id: Some("other".into()) };
    let report = wb.apply_java_engines(p.id, &[choice], true, None, read()).unwrap().unwrap();
    assert!(!serde_json::to_string(&report).unwrap().contains("OFFLINE-FIXTURE"));
    let saved = saved_config(&product).engine.engines;
    assert_eq!(saved[0].name, "Same");
    assert!(saved[0].command.contains("OFFLINE-FIXTURE-A"));
    assert_eq!(saved[1].name, "Same (2)");
    assert_eq!(report[0].name, saved[1].name);
}

#[test]
fn connection_only_import_keeps_ssh_and_ikatago_parameters_and_skips_ambiguous_commands() {
    use lizzie_core::api::{JavaCredentialKind, JavaCredentialResult, JavaEngineSkip};
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    std::fs::write(java.join("engines/ikatago"), "client").unwrap();
    let settings = json!({"leelaz":{"engine-settings-list":[
        {"name":"Remote", "id":"../outside", "command":"katago gtp", "useJavaSSH":true, "ip":"offline.invalid",
         "userName":"go", "port":"2200", "password":JAVA_ENCRYPTED, "keyGenPath":"OMIT-UNUSED"},
        {"name":"Client", "command":"engines/ikatago --username Alice --password \"OMIT-ONE, two; three\" --platform local"},
        {"name":"Ambiguous", "command":"ikatago --username Alice --password OMIT-ONE --password OMIT-TWO"},
        {"name":"Unsafe", "command":"ikt --token OMIT-TOKEN"},
        {"name":"Wrapped", "command":"sshpass -p OMIT-SSH ssh other"},
        {"name":"Initial", "command":"katago gtp", "useJavaSSH":true, "ip":"offline.invalid", "userName":"go",
         "initialCommand":"set token=OMIT-INIT", "password":JAVA_ENCRYPTED},
        {"name":"Nested", "command":"engines/fake-katago", "gtpConfigurationProtocol":"gtp",
         "gtpConfigurationProfile":{"maxVisits":12,"private":{"token":"OMIT-GTP"}}},
        {"name":"Empty", "command":"gtp", "useJavaSSH":true, "userName":"go", "ip":"other.invalid"}
    ]}});
    std::fs::write(java.join("config.txt"), settings.to_string()).unwrap();
    let before = snapshot(&java);
    let mut wb = workbench(&product, Recorder::default());
    let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
    let preview = wb.preview_java_engines(read());
    assert!(preview.rows[2..6].iter().all(|r| r.skip == Some(JavaEngineSkip::Credentials)));
    for (i, kind) in [(0, JavaCredentialKind::Ssh), (1, JavaCredentialKind::Ikatago)] {
        assert!(preview.rows[i].credentials[0].available);
        assert_eq!(wb.check_java_credential(preview.id, additions(&[i as u32]).remove(0), kind).unwrap_err().message, "product.jei_store");
    }
    assert!(!preview.rows[7].credentials[0].available);
    let report = wb.apply_java_engines(preview.id, &additions(&[0, 1, 6, 7]), false, None, read()).unwrap().unwrap();
    assert_eq!(report[0].credentials[0].result, Some(JavaCredentialResult::Unavailable));
    let disk = std::fs::read_to_string(storage(&product).config_file).unwrap();
    let logs = wb.take_logs().into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n");
    assert!(lizzie_core::sanitize::sanitize_log(&logs).contains("Ssh credential result: Unavailable"));
    let mut reopened = workbench(&product, Recorder::default());
    let profiles = &reopened.config().engine.engines;
    assert_eq!(profiles[0].ssh.as_ref().unwrap().account(), "go@offline.invalid:2200");
    assert_eq!(profiles[0].command, "katago gtp");
    assert!(profiles[1].command.ends_with("--username Alice --password \"{saved-password}\" --platform local"));
    assert_eq!(profiles[2].gtp_configuration.as_ref().unwrap().profile["maxVisits"], 12);
    for text in [serde_json::to_string(&preview).unwrap(), serde_json::to_string(&report).unwrap(), logs, disk,
        serde_json::to_string(&reopened.view(false)).unwrap()] {
        assert!(!text.contains("OMIT-") && !text.contains("p@ss") && !text.contains(JAVA_ENCRYPTED.trim()) && !text.contains("../outside"));
    }
    assert_eq!(snapshot(&java), before);
}
#[test]
fn local_client_repair_preserves_only_the_password_placeholder_and_options() {
    use lizzie_core::api::JavaEngineRepair;
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let client = java.join("engines/ikatago");
    std::fs::write(&client, "client").unwrap();
    std::fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[
        {"name":"Client", "command":"old/ikatago --username Alice --password \"OMIT-CLIENT\" --platform local"}
    ]}}).to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let preview = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
    assert!(preview.rows[0].references[0].missing);
    let updated = repair(&mut wb, preview.id, JavaEngineRepair::File {
        index: 0, reference: 0, path: client.display().to_string(), only: true,
    });
    assert!(updated.rows[0].credentials[0].available);
    assert!(updated.renewed.is_empty());
    assert!(!serde_json::to_string(&updated).unwrap().contains("OMIT-CLIENT"));
    let current = java_import::read_engines(wb.java_engine_source(updated.id).unwrap()).unwrap();
    wb.apply_java_engines(updated.id, &additions(&[0]), false, None, current).unwrap().unwrap();
    let command = &wb.config().engine.engines[0].command;
    assert!(command.contains(client.to_str().unwrap()));
    assert!(command.ends_with("--username Alice --password \"{saved-password}\" --platform local"));
}

/// Only a program named like the iKataGo client is started with the saved password, so a repair
/// must not save the placeholder for any other. Choosing the client again brings the entry back.
#[test]
fn a_repair_to_a_program_that_takes_no_saved_password_is_skipped_until_the_client_is_chosen() {
    use lizzie_core::api::{JavaEngineRepair::File, JavaEngineSkip};
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    for name in ["newclient", "my-ikatago", "iKataGo-new"] {
        std::fs::write(java.join("engines").join(name), "client").unwrap();
    }
    let client = |user: &str| format!("old/ikatago --username {user} --password \"OMIT-{user}\" --platform local");
    std::fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[
        {"name":"Client", "command":client("Alice")}, {"name":"Shared", "command":client("Bob")},
        {"name":"Other", "command":"old/other --username Carol gtp"}
    ]}}).to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let mut p = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
    assert!(p.rows.iter().all(|r| r.can_keep_missing));
    let choose = |wb: &mut Workbench, id, name: &str| repair(wb, id, File {
        index: 0, reference: 0, path: java.join("engines").join(name).display().to_string(), only: false,
    });
    for name in ["newclient", "my-ikatago"] {
        p = choose(&mut wb, p.id, name);
        // Both entries used the old client.
        for row in &p.rows[..2] {
            assert_eq!((row.skip, row.can_keep_missing), (Some(JavaEngineSkip::Client), false), "{name}");
            assert!(row.credentials.is_empty() && row.references.len() == 1 && !row.references[0].missing);
        }
        assert_eq!(p.rows[0].references[0].users, [1]);
        assert!(p.rows[2].can_keep_missing);
        assert!(wb.java_engine_selection(p.id, &[0], vec![]).is_none());
        assert!(!serde_json::to_string(&p).unwrap().contains("OMIT-"));
    }
    p = choose(&mut wb, p.id, "iKataGo-new");
    assert!(p.rows[..2].iter().all(|r| r.skip.is_none() && r.credentials[0].available));
    let current = java_import::read_engines(wb.java_engine_source(p.id).unwrap()).unwrap();
    wb.apply_java_engines(p.id, &additions(&[0, 1]), false, None, current).unwrap().unwrap();
    let logs: String = wb.take_logs().into_iter().map(|l| l.text).collect();
    let disk = std::fs::read_to_string(storage(&product).config_file).unwrap();
    assert!(!logs.contains("OMIT-") && !disk.contains("OMIT-"));
    for (entry, user) in saved_config(&product).engine.engines.iter().zip(["Alice", "Bob"]) {
        assert!(entry.command.contains("iKataGo-new"));
        let spec = lizzie_core::engine::gtp::prepare_launch(&entry.command, &[]).unwrap();
        // Ready for that account's password; none is kept in this test.
        match lizzie_core::engine::ikatago::launch_spec(&spec, None) {
            Err(lizzie_core::engine::diagnosis::StartupDiagnosis::IkatagoPasswordMissing { user_name }) => assert_eq!(user_name.as_deref(), Some(user)),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn engine_selection_preserves_external_ssh_and_never_discloses_sshpass_arguments() {
    use lizzie_core::api::JavaEngineSkip;
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let recorder = Recorder::default();
    let mut wb = workbench(&product, recorder.clone());
    let ssh = "/usr/bin/ssh -p 2200 user@offline.invalid  katago gtp -model weights/model.bin.gz -config /remote/a.cfg";
    let plink = r#""C:\Program Files\plink.exe" -P 2222 host katago gtp --weights=/remote/network --config=cfg/gtp.cfg"#;
    let password = "OFFLINE-FIXTURE-ONLY";
    let wrapped = format!(r#""{}/sshpass" -p "{password} with spaces" ssh offline katago gtp"#, java.display());
    std::fs::write(java.join("sshpass"), "offline fixture").unwrap();
    let entries = json!({"leelaz":{"engine-settings-list":[
        {"name":"SSH", "command":ssh}, {"name":"Plink", "command":plink},
        {"name":"Password", "command":wrapped}, {"name":"Attached", "command":format!("sshpass -p{password} ssh offline")},
        {"name":"Local", "command":"engines/fake-katago gtp -model weights/model.bin.gz -config cfg/gtp.cfg"}
    ]}});
    std::fs::write(java.join("config.txt"), entries.to_string()).unwrap();
    let source = JavaSource::new(&java, None);
    let read = || java_import::read_engines(&source).unwrap();
    let p = wb.preview_java_engines(read());
    assert!(!serde_json::to_string(&p).unwrap().contains(password));
    for (row, expected, host) in [(&p.rows[0], ssh, "user@offline.invalid"), (&p.rows[1], plink, "host")] {
        assert_eq!(row.command, expected);
        assert!(row.summary.contains(host));
        assert!(row.skip.is_none() && row.problems.is_empty());
        assert!(row.shared_with.is_empty() && !row.depends_on_java);
    }
    for i in [2, 3] {
        assert_eq!(p.rows[i].skip, Some(JavaEngineSkip::Credentials));
        assert_eq!(wb.apply_java_engines(p.id, &additions(&[0, i as u32]), false, None, read()).unwrap(), Err(IMPORT_STALE));
    }
    let report = wb.apply_java_engines(p.id, &additions(&[0, 1]), false, None, read()).unwrap().unwrap();
    assert_eq!(report[2].skip, Some(JavaEngineSkip::Credentials));
    assert!(!serde_json::to_string(&report).unwrap().contains(password));
    assert!(wb.take_logs().iter().all(|line| !line.text.contains(password)));
    assert!(!std::fs::read_to_string(storage(&product).config_file).unwrap().contains(password));
    let reopened = workbench(&product, recorder.clone());
    let engines = &reopened.config().engine.engines;
    assert_eq!(engines.iter().map(|e| e.command.as_str()).collect::<Vec<_>>(), [ssh, plink]);
    assert!(engines.iter().all(EngineProfile::is_remote_managed));
    assert!(recorder.0.lock().unwrap().is_empty());
    // Full import has its own explicit opt-in, independent of a selection.
    let full = preview(&mut wb, &java);
    assert!(full.engines[2].credential && !full.engines[0].credential);
    assert!(!serde_json::to_string(&full).unwrap().contains(password));
}

#[test]
fn engine_selection_resolves_every_model_and_config_in_place_and_rechecks_on_apply() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let recorder = Recorder::default();
    let mut wb = workbench(&product, recorder.clone());
    let extra = java.join("cfg/final overrides.cfg");
    std::fs::write(&extra, "maxVisits = 5").unwrap();
    let config = json!({"leelaz":{"engine-settings-list":[
        {"name":"A", "command":r#"engines/fake-katago  gtp --weights=weights/model.bin.gz --config cfg/gtp.cfg '-config=cfg/final overrides.cfg' -override-config foo=bar"#},
        {"name":"B", "command":r#"engines/fake-katago gtp -weights weights/model.bin.gz --config="cfg/final overrides.cfg""#},
        {"name":"C", "command":"engines/fake-katago gtp -model=weights/model.bin.gz -config cfg/gtp.cfg -config=missing.cfg"},
        {"name":"D", "command":"engines/fake-katago gtp --weights missing.bin.gz"},
        {"name":"E", "command":"engines/fake-katago gtp --model=missing.bin.gz"},
        {"name":"F", "command":"engines/fake-katago gtp -weights --config=cfg/gtp.cfg"}
    ]}});
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let source = JavaSource::new(&java, None);
    let read = || java_import::read_engines(&source).unwrap();
    let p = wb.preview_java_engines(read());
    assert!(p.rows[..2].iter().all(|e| e.skip.is_none() && e.depends_on_java && e.summary.contains("model.bin.gz")));
    for (row, option) in p.rows[2..].iter().zip(["-config", "--weights", "--model", "-weights"]) {
        assert_eq!(row.skip, Some(lizzie_core::api::JavaEngineSkip::Repair));
        assert!(matches!(&row.problems[..], [EngineProblem::FileNotFound { option: flag, .. }] if flag == option));
    }
    std::fs::remove_file(&extra).unwrap();
    assert_eq!(wb.apply_java_engines(p.id, &additions(&[0]), false, None, read()).unwrap(), Err(IMPORT_STALE));
    assert!(!storage(&product).config_file.exists());
    std::fs::write(&extra, "maxVisits = 50").unwrap();
    let p = wb.preview_java_engines(read());
    wb.apply_java_engines(p.id, &additions(&[0, 1]), false, None, read()).unwrap().unwrap();
    let saved = workbench(&product, recorder.clone());
    let engines = &saved.config().engine.engines;
    let program = java.join("engines/fake-katago").display().to_string();
    let model = java.join("weights/model.bin.gz").display().to_string();
    let config = java.join("cfg/gtp.cfg").display().to_string();
    assert!(engines[0].command.contains("  gtp "));
    assert_eq!(split_command(&engines[0].command), [program.as_str(), "gtp", &format!("--weights={model}"),
        "--config", &config, &format!("-config={}", extra.display()), "-override-config", "foo=bar"]);
    assert_eq!(split_command(&engines[1].command), [program.as_str(), "gtp", "-weights", &model, &format!("--config={}", extra.display())]);
    assert!(recorder.0.lock().unwrap().is_empty());
}

fn repair(wb: &mut Workbench, id: u64, edit: lizzie_core::api::JavaEngineRepair) -> lizzie_core::api::JavaEnginesPreview {
    let prepared = wb.java_engine_repair(id, edit, vec![]).unwrap()().unwrap();
    match wb.finish_java_engine_repair(prepared) {
        lizzie_core::api::CommandResult::JavaEnginesPreview { preview } => preview,
        other => panic!("repair failed: {other:?}"),
    }
}

#[test]
fn repairs_preserve_argument_order_alias_scope_and_the_source_after_reopening() {
    use lizzie_core::api::{CommandResult, JavaEngineRepair::*};
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let program = tmp.path().join("Java app");
    std::fs::create_dir_all(program.join("bin")).unwrap();
    std::fs::write(program.join("bin/tool"), "tool").unwrap();
    let old = tmp.path().join("old root");
    let conf = java.join("cfg/gtp.cfg");
    let alias = java.join("cfg/alias.cfg");
    std::fs::hard_link(&conf, &alias).unwrap();
    let first = java.join("cfg/my first.cfg");
    let second = java.join("cfg/my second.cfg");
    std::fs::write(&first, "first").unwrap();
    std::fs::write(&second, "second").unwrap();
    let cmd = format!(r#"bin/tool  gtp --weights="{0}/net.bin.gz" -config '{1}' '--config={2}' -config "{0}/more.cfg" -note "{0}/more.cfg""#, old.display(), conf.display(), alias.display());
    let remote = format!(r#"ssh user@host tool -config "{}/more.cfg""#, old.display());
    let rows = json!([
        {"id":"one", "name":"A", "command":cmd},
        {"id":"two", "name":"B", "command":format!("bin/tool -config '{}'", conf.display())},
        {"name":"Remote", "command":remote},
        {"name":"Remote client", "command":cmd, "useJavaSSH":true, "userName":"x", "host":"host"},
        {"name":"Credentials", "command":format!("{cmd} --token PRIVATE-VALUE")},
    ]);
    let config = java.join("config.txt");
    std::fs::write(&config, json!({"leelaz":{"engine-settings-list": rows}}).to_string()).unwrap();
    let before = snapshot(&java);
    let recorder = Recorder::default();
    let mut wb = workbench(&product, recorder.clone());
    let p = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
    assert!(p.rows[0].can_keep_missing && p.rows[1].can_keep_missing);
    assert!(p.rows[2..].iter().all(|row| row.references.is_empty() && !row.can_keep_missing));
    assert!(!serde_json::to_string(&p).unwrap().contains("PRIVATE-VALUE"));
    let p = repair(&mut wb, p.id, Program { path: program.display().to_string() });
    assert_eq!(p.rows[0].references[2].users, [1]);
    assert!(p.rows[1].skip.is_none());
    let file = |path: &Path, only| File { index: 0, reference: 2, path: path.display().to_string(), only };
    let p = repair(&mut wb, p.id, file(&first, false));
    assert_eq!(p.rows[0].command.matches(first.to_str().unwrap()).count(), 2);
    assert!(p.rows[1].command.contains(first.to_str().unwrap()));
    let p = repair(&mut wb, p.id, file(&second, true));
    assert_eq!(p.rows[0].command.matches(second.to_str().unwrap()).count(), 2);
    assert!(p.rows[1].command.contains(first.to_str().unwrap()));
    assert!(p.rows[0].references[2].users.is_empty());
    for (reference, path) in [(1, java.join("weights/model.bin.gz")), (4, conf.clone())] {
        let prepared = wb.java_engine_repair(p.id, File { index: 2, reference, path: path.display().to_string(), only: false }, vec![]).unwrap()().unwrap();
        assert!(matches!(wb.finish_java_engine_repair(prepared), CommandResult::Unchanged));
    }
    let old_id = p.id;
    let p = repair(&mut wb, p.id, File { index: 0, reference: 1, path: java.join("weights/model.bin.gz").display().to_string(), only: true });
    assert!(wb.java_engine_repair(old_id, file(&first, true), vec![]).is_none());
    assert_eq!(p.rows[2].command, remote);
    let read = || java_import::read_engines(wb.java_engine_source(p.id).unwrap()).unwrap();
    let (one, two) = (read(), read());
    assert_eq!(wb.apply_java_engines(p.id, &additions(&[0]), false, None, one).unwrap(), Err(IMPORT_NEEDS_REPLACE));
    assert!(wb.config().engine.engines.is_empty());
    let applied = wb.apply_java_engines(p.id, &additions(&[0]), true, None, two).unwrap().unwrap();
    assert!(applied[0].can_keep_missing && applied[0].skip.is_none() && applied[1].added_id.is_none());
    assert_eq!(snapshot(&java), before);
    let reopened = workbench(&product, recorder.clone());
    assert_eq!(reopened.config().engine.engines.len(), 1);
    assert_eq!(reopened.config().engine.engines[0].command, format!(
        r#""{0}"  gtp --weights="{1}" -config '{2}' '--config={2}' -config "{3}/more.cfg" -note "{3}/more.cfg""#,
        program.join("bin/tool").display(), java.join("weights/model.bin.gz").display(), second.display(), old.display()));
    assert!(recorder.0.lock().unwrap().is_empty());
}

#[test]
fn changing_one_program_keeps_the_shared_config_until_the_program_folder_changes() {
    use lizzie_core::api::JavaEngineRepair::{File, Program};
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let app = tmp.path().join("App");
    let other = tmp.path().join("New App");
    for dir in [&app, &other] {
        for file in ["bin/a", "bin/b", "cfg/gtp.cfg"] {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "app").unwrap();
        }
    }
    std::fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[
        {"name":"A", "command":"bin/a -config cfg/gtp.cfg"},
        {"name":"B", "command":"bin/b --config=cfg/gtp.cfg"}
    ]}}).to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, Some(&app))).unwrap());
    let chosen = java.join("engines/fake-katago").display().to_string();
    let changed = repair(&mut wb, p.id, File { index: 0, reference: 0, path: chosen.clone(), only: true });
    let moved = repair(&mut wb, changed.id, Program { path: other.display().to_string() });
    for (p, dir) in [(&changed, &app), (&moved, &other)] {
        assert_eq!(p.rows[0].references[0].path, chosen);
        assert_eq!(p.rows[1].references[0].path, dir.join("bin/b").display().to_string());
        assert_eq!(p.rows[0].references[1].path, dir.join("cfg/gtp.cfg").display().to_string());
        assert_eq!(p.rows[0].references[1].users, [1]);
        assert_eq!(p.rows[1].references[1].users, [0]);
    }
}

#[test]
fn invalid_roots_are_distinct_from_a_moved_folder_with_no_matching_references() {
    use lizzie_core::api::{CommandResult, JavaEngineRepair::Root};
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
    let mut attempt = |old: &Path, new: &Path| {
        let edit = Root { old: old.display().to_string(), new: new.display().to_string() };
        let prepared = wb.java_engine_repair(p.id, edit, vec![]).unwrap()().unwrap();
        wb.finish_java_engine_repair(prepared)
    };
    let file = java.join("cfg/gtp.cfg");
    let moved = java.join("moved");
    assert_eq!(attempt(&file, &java), CommandResult::JavaEngineInvalidRoots { old: true, new: false });
    assert_eq!(attempt(&moved, &file), CommandResult::JavaEngineInvalidRoots { old: false, new: true });
    assert_eq!(attempt(Path::new("relative"), &moved), CommandResult::JavaEngineInvalidRoots { old: true, new: true });
    assert_eq!(attempt(&moved, &java), CommandResult::Unchanged);
}

// Use the workbench for both kinds of repair: the entries shown as co-users must
// be the same ones affected by a shared file choice or moving the whole folder.
#[cfg(any(windows, target_os = "linux"))]
fn check_moved_java_folder(tmp: &Path, old: &Path, other: &Path, insensitive: bool) {
    use lizzie_core::api::{CommandResult, JavaEngineRepair::{File, Root}};
    let java = java_dir(tmp);
    let new = java.join("replacement");
    let moved = new.join("Configs").join("Own.cfg");
    std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
    std::fs::write(&moved, "selected").unwrap();
    let first = old.join("Configs").join("Own.cfg");
    let second = other.join("configs").join("OWN.cfg");
    let similar = PathBuf::from(format!("{}2", old.display())).join("Own.cfg");
    let escaped = old.join("missing").join("..").join("Own.cfg");
    let remote = format!(r#"ssh user@host tool -config "{}""#, first.display());
    let independent = java.join("cfg").join("gtp.cfg");
    let mut rows: Vec<_> = [&first, &second, &similar, &escaped, &independent].into_iter().enumerate().map(|(i, path)| {
        json!({"name":format!("Local {i}"), "command":format!(r#"engines/fake-katago -config "{}""#, path.display())})
    }).collect();
    rows.push(json!({"name":"Remote", "command":remote}));
    let config = java.join("config.txt");
    let original = json!({"leelaz":{"engine-settings-list":rows}}).to_string();
    std::fs::write(&config, &original).unwrap();
    let product = tmp.join("product");
    let mut wb = workbench(&product, Recorder::default());
    let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
    let p = wb.preview_java_engines(read());
    let users: &[u32] = if insensitive { &[1] } else { &[] };
    assert_eq!(p.rows[0].references[1].users, users);
    assert_eq!(p.rows[1].references[1].users.contains(&0), insensitive);
    for only in [true, false] {
        let p = wb.preview_java_engines(read());
        let updated = repair(&mut wb, p.id, File { index: 0, reference: 1, path: moved.display().to_string(), only });
        assert_eq!(updated.rows[0].references[1].path, moved.to_str().unwrap());
        assert_eq!(updated.rows[1].references[1].missing, only || !insensitive);
    }
    let p = wb.preview_java_engines(read());
    let invalid = Root { old: old.join("absent").join("..").display().to_string(), new: new.display().to_string() };
    let pending = wb.java_engine_repair(p.id, invalid, vec![]).unwrap()().unwrap();
    assert_eq!(wb.finish_java_engine_repair(pending), CommandResult::JavaEngineInvalidRoots { old: true, new: false });
    let edit = Root { old: other.display().to_string(), new: new.display().to_string() };
    let updated = repair(&mut wb, p.id, edit);
    let refs = |i: usize| &updated.rows[i].references[1];
    assert_eq!(refs(0).path, if insensitive { &moved } else { &first }.to_str().unwrap());
    assert_eq!(refs(0).missing, !insensitive);
    assert_eq!(refs(1).path, new.join("configs").join("OWN.cfg").to_str().unwrap());
    assert_eq!(refs(2).path, similar.to_str().unwrap());
    assert_eq!(refs(3).path, escaped.to_str().unwrap());
    assert_eq!(refs(4).path, independent.to_str().unwrap());
    assert_eq!(updated.rows[5].command, remote);
    assert_eq!(std::fs::read_to_string(config).unwrap(), original);
    assert!(wb.config().engine.engines.is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn moved_java_folders_on_linux_keep_distinct_missing_names_and_reject_parent_traversal() {
    let tmp = tempfile::tempdir().unwrap();
    check_moved_java_folder(tmp.path(), &tmp.path().join("Gone Folder"), &tmp.path().join("GONE FOLDER"), false);
}

#[cfg(windows)]
#[test]
fn moved_java_folders_on_windows_follow_the_existing_parent_case_rules() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("case-probe"), "a").unwrap();
    let insensitive = tmp.path().join("CASE-PROBE").is_file();
    check_moved_java_folder(tmp.path(), &tmp.path().join("GöNe Folder"), &tmp.path().join("GÖNE FOLDER"), insensitive);
}

#[cfg(windows)]
#[test]
fn moved_java_folders_on_windows_accept_an_absent_drive_but_require_a_full_local_path() {
    use lizzie_core::api::{CommandResult, JavaEngineRepair::Root};
    use windows_sys::Win32::Storage::FileSystem::GetLogicalDrives;
    let tmp = tempfile::tempdir().unwrap();
    let drives = unsafe { GetLogicalDrives() };
    assert_ne!(drives, 0);
    let mut absent = ('A'..='Z').rev().filter(|&c| drives & (1 << (c as u8 - b'A')) == 0);
    let Some(letter) = absent.next() else { return };
    let old = PathBuf::from(format!(r"{letter}:\Old Java"));
    let other = PathBuf::from(format!("{}:/old java", letter.to_ascii_lowercase()));
    check_moved_java_folder(tmp.path(), &old, &other, true);
    let java = tmp.path().join("Lizzie Next");
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
    for invalid in [format!("{letter}:"), format!("{letter}:Old Java"), format!(r"{letter}:\old\..\Java")] {
        let edit = Root { old: invalid, new: java.display().to_string() };
        let pending = wb.java_engine_repair(p.id, edit, vec![]).unwrap()().unwrap();
        assert_eq!(wb.finish_java_engine_repair(pending), CommandResult::JavaEngineInvalidRoots { old: true, new: false });
    }
    if let Some(different) = absent.next() {
        let edit = Root { old: format!(r"{different}:\Old Java"), new: java.display().to_string() };
        let pending = wb.java_engine_repair(p.id, edit, vec![]).unwrap()().unwrap();
        assert_eq!(wb.finish_java_engine_repair(pending), CommandResult::Unchanged);
    }
    let edit = Root { old: java.display().to_string(), new: old.display().to_string() };
    let pending = wb.java_engine_repair(p.id, edit, vec![]).unwrap()().unwrap();
    assert_eq!(wb.finish_java_engine_repair(pending), CommandResult::JavaEngineInvalidRoots { old: false, new: true });
}

#[test]
fn repair_refresh_matches_original_entries_and_rejects_late_answers() {
    use lizzie_core::api::{CommandResult, JavaEngineRepair};
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let entry = |id: &str| json!({"id":id, "name":"Same", "command":"engines/fake-katago -config missing.cfg"});
    let write = |rows| std::fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":rows}}).to_string()).unwrap();
    write(json!([entry("A"),entry("B")]));
    let source = JavaSource::new(&java, None);
    let p = wb.preview_java_engines(java_import::read_engines(&source).unwrap());
    let file = JavaEngineRepair::File { index: 1, reference: 1, path: java.join("cfg/gtp.cfg").display().to_string(), only: true };
    let p = repair(&mut wb, p.id, file.clone());
    let late = wb.java_engine_repair(p.id, file.clone(), vec![]).unwrap()().unwrap();
    write(json!([entry("C"),entry("A"),entry("B")]));
    let fresh = java_import::read_engines(wb.java_engine_source(p.id).unwrap()).unwrap();
    let updated = wb.refresh_java_engines(fresh, Some(p.id));
    assert!(matches!(wb.finish_java_engine_repair(late), CommandResult::Refused { .. }));
    assert!(updated.rows[..2].iter().all(|e| e.can_keep_missing));
    assert_eq!(updated.rows[0].previous_index, None);
    assert_eq!(updated.rows[1].previous_index, Some(0));
    assert_eq!(updated.rows[2].previous_index, Some(1));
    assert!(updated.rows[2].command.contains("gtp.cfg"));
    write(json!([entry("C"),entry("A"),{"id":"B","name":"Same","command":"engines/fake-katago -config other.cfg"}]));
    let stale = wb.java_engine_repair(updated.id, file, vec![]).unwrap()().unwrap();
    assert!(matches!(wb.finish_java_engine_repair(stale), CommandResult::Refused { .. }));
    let fresh = java_import::read_engines(wb.java_engine_source(updated.id).unwrap()).unwrap();
    let updated = wb.refresh_java_engines(fresh, Some(updated.id));
    assert!(updated.rows[2].command.contains("other.cfg") && updated.rows[2].previous_index.is_none());
}

/// Entries without a Java id are told apart by name and command. The command saved after a repair
/// is no longer the one in Java, but it still came from that entry.
#[test]
fn a_repaired_entry_without_a_java_id_is_recognized_after_reopening() {
    use lizzie_core::api::{JavaEngineDifference as Diff, JavaEngineRepair as Repair};
    let entry = |command: &str| json!({"name":"Alpha", "command":command});
    // 0: one file; 1: the program folder; 2: a whole moved folder; 3: nothing, a full import.
    for case in 0..4 {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_dir(tmp.path());
        let product = tmp.path().join("product");
        let moved = tmp.path().join("moved");
        std::fs::create_dir_all(moved.join("engines")).unwrap();
        std::fs::write(moved.join("engines/fake-katago"), "x").unwrap();
        std::fs::write(moved.join("a.cfg"), "value").unwrap();
        let second = match case {
            0 | 1 => "engines/fake-katago gtp -config a.cfg".to_owned(),
            2 => format!("engines/fake-katago gtp -config \"{}\"", tmp.path().join("gone/a.cfg").display()),
            _ => "engines/fake-katago gtp -config cfg/gtp.cfg".to_owned(),
        };
        let entries = [entry("engines/fake-katago gtp"), entry(&second)];
        std::fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":entries}}).to_string()).unwrap();
        let source = JavaSource::new(&java, None);
        let read = || java_import::read_engines(&source).unwrap();
        let mut wb = workbench(&product, Recorder::default());
        if case == 3 {
            let id = preview(&mut wb, &java).id;
            wb.apply_java_import(id, &[], false, false, false, None).unwrap().unwrap();
        } else {
            let p = wb.preview_java_engines(read());
            let p = repair(&mut wb, p.id, match case {
                0 => Repair::File { index: 1, reference: 1, path: moved.join("a.cfg").display().to_string(), only: true },
                1 => Repair::Program { path: moved.display().to_string() },
                _ => Repair::Root { old: tmp.path().join("gone").display().to_string(), new: moved.display().to_string() },
            });
            let current = java_import::read_engines(wb.java_engine_source(p.id).unwrap()).unwrap();
            wb.apply_java_engines(p.id, &additions(&[0, 1]), false, None, current).unwrap().unwrap();
            assert_eq!(wb.config().engine.engines[1].name, "Alpha (2)");
        }
        let ids: Vec<_> = wb.config().engine.engines.iter().map(|e| e.id.clone()).collect();
        let mut wb = workbench(&product, Recorder::default());
        let again = wb.preview_java_engines(read());
        for row in 0..2 {
            let local: Vec<_> = again.rows[row].conflicts.iter().filter(|c| c.target_id.is_some()).collect();
            let previous: Vec<_> = local.iter().filter(|c| c.previous_import).map(|c| c.target_id.as_ref().unwrap()).collect();
            assert_eq!(previous, [&ids[row]], "case {case} row {row}");
            let this = local.iter().find(|c| c.previous_import).unwrap();
            // Only the repaired launch differs from what Java has; the automatic name does not.
            let expected: &[Diff] = if row == 1 && case < 3 { &[Diff::Command] } else { &[] };
            assert_eq!(this.differences, expected, "case {case} row {row}");
        }

        // A record from before the original or the fingerprint was kept still loads and matches
        // by its launch.
        if case == 3 {
            drop(wb);
            let file = storage(&product).config_file;
            let mut old: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
            for origin in old["engine"]["javaOrigins"].as_object_mut().unwrap().values_mut() {
                let origin = origin.as_object_mut().unwrap();
                origin.remove("original").unwrap();
                origin.remove("fingerprint");
            }
            std::fs::write(&file, old.to_string()).unwrap();
            let mut wb = workbench(&product, Recorder::default());
            let again = wb.preview_java_engines(read());
            for row in 0..2 {
                assert!(again.rows[row].conflicts.iter().any(|c| c.target_id.as_ref() == Some(&ids[row]) && c.previous_import));
            }
        }
    }
}

/// Imports the chosen rows of preview `id`, copying their files or leaving them in place.
fn import_rows(wb: &mut Workbench, id: u64, rows: &[u32], copy: bool) -> Vec<lizzie_core::api::JavaEngineRow> {
    let plan = copy.then(|| {
        let prepared = wb.java_engine_selection(id, rows, vec![]).unwrap()();
        let lizzie_core::api::CommandResult::JavaEnginesPlan { plan, error: None, .. } = wb.finish_java_engine_selection(prepared) else {
            panic!("no plan")
        };
        let job = wb.selected_engine_copy(id, plan, rows).unwrap();
        assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
        plan
    });
    let current = java_import::read_engines(wb.java_engine_source(id).unwrap()).unwrap();
    wb.apply_java_engines(id, &additions(rows), false, plan, current).unwrap().unwrap()
}

fn write_entries(java: &Path, entries: &[serde_json::Value]) {
    std::fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":entries}}).to_string()).unwrap();
}

/// After a restart: for each Java row, the positions of the local engines it is said to have been
/// imported as. A row without any must still show its conflict.
fn attributed(product: &Path, java: &Path) -> Vec<Vec<usize>> {
    let mut wb = workbench(product, Recorder::default());
    let ids: Vec<_> = wb.config().engine.engines.iter().map(|e| e.id.clone()).collect();
    let view = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(java, None)).unwrap());
    view.rows.iter().map(|row| {
        let targets: Vec<_> = row.conflicts.iter().filter(|c| c.target_id.is_some()).collect();
        assert!(!targets.is_empty(), "{row:?}");
        targets.iter().filter(|c| c.previous_import)
            .map(|c| ids.iter().position(|id| c.target_id.as_ref() == Some(id)).unwrap()).collect()
    }).collect()
}

/// Entries without a Java id that share a name and a command are still separate entries: each
/// imported engine belongs to the one it came from, whichever mode imported it.
#[test]
fn entries_with_one_name_and_command_each_own_only_their_import() {
    use lizzie_core::api::JavaEngineRepair::File;
    for twins in [false, true] {
        for (full, copy) in [(false, false), (false, true), (true, false), (true, true)] {
            let tmp = tempfile::tempdir().unwrap();
            let java = java_dir(tmp.path());
            let product = tmp.path().join("product");
            let config = if full { "cfg/gtp.cfg" } else { "gone.cfg" };
            let entry = |i: usize| json!({"name":"Alpha", "command":format!("engines/fake-katago gtp -config {config}"),
                "initialCommand":format!("time_settings 20 3 {}", if twins { 4 } else { 4 + i })});
            write_entries(&java, &[entry(0), entry(1)]);
            let mut wb = workbench(&product, Recorder::default());
            if full {
                let id = preview(&mut wb, &java).id;
                if copy {
                    let job = wb.java_engine_copy(id, &[]).unwrap().unwrap();
                    assert!(wb.finish_java_engine_copy(id, job.run(|_, _| {})).unwrap());
                }
                wb.apply_java_import(id, &[], false, false, false, None).unwrap().unwrap();
            } else {
                let mut p = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
                for index in 0..2 {
                    let path = java.join(format!("{index}.cfg"));
                    std::fs::write(&path, format!("value{index}")).unwrap();
                    p = repair(&mut wb, p.id, File { index, reference: 1, path: path.display().to_string(), only: true });
                }
                import_rows(&mut wb, p.id, &[0, 1], copy);
            }
            drop(wb);
            let case = format!("twins {twins}, full {full}, copy {copy}");
            assert_eq!(attributed(&product, &java), [[0], [1]], "{case}");
            if twins {
                // Which of the equal entries went or came is unknown: none is claimed.
                for n in [1, 3] {
                    write_entries(&java, &vec![entry(0); n]);
                    assert_eq!(attributed(&product, &java), vec![Vec::<usize>::new(); n], "{case}, now {n}");
                }
            } else {
                for (i, only) in [(0, [0]), (1, [1])] {
                    write_entries(&java, &[entry(i)]);
                    assert_eq!(attributed(&product, &java), [only], "{case}, only {i} left");
                }
                write_entries(&java, &[entry(1), entry(0)]);
                assert_eq!(attributed(&product, &java), [[1], [0]], "{case}, reordered");
            }
        }
    }
}

/// An import stays with its own entry: another one of the same name and command does not inherit
/// it when the original entry is gone, whatever the settings recorded in between.
#[test]
fn a_similar_entry_never_inherits_the_import_of_one_that_is_gone() {
    use lizzie_core::api::JavaEngineDifference as Diff;
    let entry = |moves: u32| json!({"name":"Alpha", "command":"engines/fake-katago gtp", "initialCommand":format!("time_settings 20 3 {moves}")});
    let none = Vec::<usize>::new;
    let import = |product: &Path, java: &Path, row: u32, copy: bool| {
        let mut wb = workbench(product, Recorder::default());
        let id = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(java, None)).unwrap()).id;
        import_rows(&mut wb, id, &[row], copy);
    };
    for copy in [false, true] {
        // Both were there, only one was imported.
        let tmp = tempfile::tempdir().unwrap();
        let java = java_dir(tmp.path());
        let product = tmp.path().join("product");
        write_entries(&java, &[entry(4), entry(5)]);
        import(&product, &java, 0, copy);
        assert_eq!(attributed(&product, &java), [vec![0], none()]);
        // The copied launch is still the same command for the entry that does not own it.
        let mut wb = workbench(&product, Recorder::default());
        let view = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
        assert_eq!(view.rows[1].conflicts[0].differences, [Diff::Initial]);
        drop(wb);
        write_entries(&java, &[entry(5)]);
        assert_eq!(attributed(&product, &java), [none()], "only the other entry is left");

        // It was alone when imported; the similar one came later.
        let tmp = tempfile::tempdir().unwrap();
        let java = java_dir(tmp.path());
        let product = tmp.path().join("product");
        write_entries(&java, &[entry(4)]);
        import(&product, &java, 0, copy);
        write_entries(&java, &[entry(5), entry(4)]);
        assert_eq!(attributed(&product, &java), [none(), vec![0]]);
        import(&product, &java, 0, copy);
        assert_eq!(attributed(&product, &java), [[1], [0]]);
        // The later import is deleted here and the first entry in Java: what was seen counts.
        let mut wb = workbench(&product, Recorder::default());
        let mut engines = wb.config().engine.engines.clone();
        engines.remove(1);
        wb.save_engine_settings(engines, EngineStartup::Empty).unwrap();
        drop(wb);
        write_entries(&java, &[entry(5)]);
        assert_eq!(attributed(&product, &java), [none()], "the family once had two entries");
    }

    // The similar entry could not be imported at the time, or only another engine was.
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let absolute = |width: u32| json!({"name":"Alpha", "width":width,
        "command":format!("\"{}\" gtp", java.join("engines/fake-katago").display())});
    let product = tmp.path().join("unusable");
    write_entries(&java, &[entry(4), absolute(99)]);
    import(&product, &java, 0, false);
    write_entries(&java, &[absolute(13)]);
    assert_eq!(attributed(&product, &java), [none()]);
    let product = tmp.path().join("unrelated");
    write_entries(&java, &[entry(4)]);
    import(&product, &java, 0, false);
    write_entries(&java, &[entry(4), entry(5), json!({"name":"Beta", "command":"engines/fake-katago beta"})]);
    import(&product, &java, 2, false);
    write_entries(&java, &[entry(5)]);
    let mut wb = workbench(&product, Recorder::default());
    let view = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
    assert!(view.rows[0].conflicts.len() == 1 && !view.rows[0].conflicts[0].previous_import);
}

/// What an earlier import noted about a family of similar entries holds for every record that
/// comes after it, however the settings came by that record.
#[test]
fn a_later_record_keeps_what_earlier_ones_noted_about_its_family() {
    use lizzie_core::api::JavaEngineChoice;
    let entry = |moves: u32| json!({"name":"Alpha", "command":"engines/fake-katago gtp", "initialCommand":format!("time_settings 20 3 {moves}")});
    for earlier in ["replaced", "full", "full twice", "kept both"] {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_dir(tmp.path());
        let product = tmp.path().join("product");
        let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
        write_entries(&java, &[entry(4), entry(5)]);
        let mut wb = workbench(&product, Recorder::default());
        let id = wb.preview_java_engines(read()).id;
        import_rows(&mut wb, id, &[0], false);
        write_entries(&java, &[entry(4)]);
        match earlier {
            "replaced" => {
                let replace_id = Some(wb.config().engine.engines[0].id.clone());
                let id = wb.preview_java_engines(read()).id;
                wb.apply_java_engines(id, &[JavaEngineChoice { index: 0, replace_id }], true, None, read()).unwrap().unwrap();
            }
            "kept both" => {
                let id = wb.preview_java_engines(read()).id;
                import_rows(&mut wb, id, &[0], false);
                let engines = wb.config().engine.engines[1..].to_vec();
                wb.save_engine_settings(engines, EngineStartup::Empty).unwrap();
            }
            _ => for _ in 0..earlier.split(' ').count() {
                let id = preview(&mut wb, &java).id;
                wb.apply_java_import(id, &[], false, false, true, None).unwrap().unwrap();
            }
        }
        drop(wb);
        assert_eq!(attributed(&product, &java), [[0]], "{earlier}: the entry itself is still known");
        write_entries(&java, &[entry(5)]);
        assert_eq!(attributed(&product, &java), [Vec::<usize>::new()], "{earlier}: only the other entry is left");
    }
}

/// That a source once listed several similar entries outlives every engine imported from it, so a
/// new import of one of them is not taken for the other. Without that it is the edited entry.
#[test]
fn a_family_is_remembered_after_its_last_imported_engine_is_gone() {
    let entry = |moves: u32| json!({"name":"Alpha", "command":"engines/fake-katago gtp", "initialCommand":format!("time_settings 20 3 {moves}")});
    let other = json!({"name":"Other", "command":"engines/fake-katago other"});
    for several in [true, false] {
        for gone in ["deleted", "unrelated full import", "full import, then deleted"] {
            let tmp = tempfile::tempdir().unwrap();
            let java = java_dir(tmp.path());
            let product = tmp.path().join("product");
            let import = || {
                let mut wb = workbench(&product, Recorder::default());
                let id = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap()).id;
                import_rows(&mut wb, id, &[0], false);
            };
            let full = || {
                let mut wb = workbench(&product, Recorder::default());
                let id = preview(&mut wb, &java).id;
                wb.apply_java_import(id, &[], false, false, true, None).unwrap().unwrap();
            };
            write_entries(&java, &if several { vec![entry(4), entry(5)] } else { vec![entry(4)] });
            import();
            if gone.contains("full import") {
                write_entries(&java, &[if gone.starts_with("unrelated") { other.clone() } else { entry(4) }]);
                full();
            }
            if gone.ends_with("deleted") {
                workbench(&product, Recorder::default()).save_engine_settings(Vec::new(), EngineStartup::Empty).unwrap();
            }
            write_entries(&java, &[entry(4)]);
            import();
            write_entries(&java, &[entry(5)]);
            let mut wb = workbench(&product, Recorder::default());
            let view = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
            assert_eq!(view.rows[0].conflicts.iter().filter(|c| c.previous_import).count(), usize::from(!several), "{gone}, several {several}");
        }
    }
}

/// Similar entries with a credential leave nothing to compare them by, plain ones only once.
#[test]
fn families_are_remembered_without_those_of_credentials() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let entry = |command: &str, moves: u32| json!({"name":"Alpha", "command":command, "initialCommand":format!("time_settings 20 3 {moves}")});
    let secret = "engines/fake-katago gtp --token PRIVATE-VALUE";
    let families = || {
        let mut wb = workbench(&product, Recorder::default());
        let id = preview(&mut wb, &java).id;
        wb.apply_java_import(id, &[], false, false, true, None).unwrap().unwrap();
        let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(storage(&product).config_file).unwrap()).unwrap();
        raw["engine"]["javaFamilies"].as_array().map_or(0, Vec::len)
    };
    write_entries(&java, &[entry(secret, 4), entry(secret, 5)]);
    assert_eq!(families(), 0);
    write_entries(&java, &[entry(secret, 4), entry(secret, 5), entry("engines/fake-katago gtp", 4), entry("engines/fake-katago gtp", 5)]);
    assert_eq!([families(), families()], [1, 1]);
}

/// The only entry of its name and command can change in Java and still be the one imported before,
/// once or several times.
#[test]
fn a_changed_single_entry_keeps_its_imports_and_lists_what_differs() {
    use lizzie_core::api::JavaEngineDifference as Diff;
    let before = json!({"name":"Alpha", "command":"engines/fake-katago gtp", "initialCommand":"time_settings 20 3 4"});
    let after = json!({"name":"Alpha", "command":"engines/fake-katago gtp", "initialCommand":"time_settings 20 3 9", "width":13, "height":13});
    for (full, copy) in [(false, false), (false, true), (true, false), (true, true)] {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_dir(tmp.path());
        let product = tmp.path().join("product");
        write_entries(&java, std::slice::from_ref(&before));
        let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
        let mut wb = workbench(&product, Recorder::default());
        if full {
            let id = preview(&mut wb, &java).id;
            if copy {
                let job = wb.java_engine_copy(id, &[]).unwrap().unwrap();
                assert!(wb.finish_java_engine_copy(id, job.run(|_, _| {})).unwrap());
            }
            wb.apply_java_import(id, &[], false, false, false, None).unwrap().unwrap();
        } else {
            let id = wb.preview_java_engines(read()).id;
            import_rows(&mut wb, id, &[0], copy);
        }
        write_entries(&java, std::slice::from_ref(&after));
        let mut wb = workbench(&product, Recorder::default());
        let view = wb.preview_java_engines(read());
        let conflict = &view.rows[0].conflicts[0];
        assert!(conflict.previous_import, "full {full}, copy {copy}");
        assert_eq!(conflict.differences, [Diff::Initial, Diff::Board], "full {full}, copy {copy}");
        import_rows(&mut wb, view.id, &[0], copy);
        drop(wb);
        assert_eq!(attributed(&product, &java), [[0, 1]], "both versions came from it");
    }
}

/// An entry is told apart by what Java wrote, also where this program cannot use it.
#[test]
fn an_added_entry_with_an_unusable_value_does_not_hide_the_unchanged_one() {
    for added in [json!({"width":99}), json!({"height":"x"}), json!({"komi":"x"}), json!({"threadPolicy":7}), json!({"width":13})] {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_dir(tmp.path());
        let product = tmp.path().join("product");
        let entry = json!({"name":"Alpha", "command":"engines/fake-katago gtp", "width":19, "height":19, "komi":7.5});
        let mut other = entry.clone();
        other.as_object_mut().unwrap().extend(added.as_object().unwrap().clone());
        write_entries(&java, std::slice::from_ref(&entry));
        let mut wb = workbench(&product, Recorder::default());
        let id = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap()).id;
        import_rows(&mut wb, id, &[0], false);
        drop(wb);
        write_entries(&java, &[entry, other]);
        let mut wb = workbench(&product, Recorder::default());
        let view = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
        let imported: Vec<_> = view.rows.iter().map(|r| r.conflicts.iter().any(|c| c.previous_import)).collect();
        assert_eq!(imported, [true, false], "{added}");
    }
}

/// A full import saves no private parameter, and an entry whose name holds a credential only once
/// that is allowed. What is shown or logged never holds one.
#[test]
fn a_full_import_leaves_private_parameters_out_and_asks_for_a_name_with_a_credential() {
    for name in ["token=OMIT-NAME", "sshpass -p OMIT-NAME ssh go@offline.invalid"] {
        for allowed in [&[][..], &[1]] {
            let tmp = tempfile::tempdir().unwrap();
            let java = java_dir(tmp.path());
            let product = tmp.path().join("product");
            std::fs::write(java.join("config.txt"), json!({
                "ui":{"engine-pk-black-commands":"engines/fake-katago named", "engine-pk-black-name":name},
                "leelaz":{"engine-settings-list":[
                    {"name":"Private", "command":"engines/fake-katago gtp", "gtpConfigurationProtocol":"p",
                     "gtpConfigurationProfile":{"maxVisits":8, "token":"OMIT-GTP", "search":{"threads":4, "password":"OMIT-GTP"}},
                     "threadPolicy":{"source":"BENCHMARK", "katago-benchmark-threads":8, "environment":{"cpu":"any", "password":"OMIT-THREAD"}}},
                    {"name":name, "command":"engines/fake-katago named"}]}}).to_string()).unwrap();
            let mut wb = workbench(&product, Recorder::default());
            let p = preview(&mut wb, &java);
            assert!(!serde_json::to_string(&p).unwrap().contains("OMIT"), "the preview");
            assert_eq!(p.engines.iter().map(|e| e.credential).collect::<Vec<_>>(), [false, true]);
            let report = wb.apply_java_import(p.id, allowed, false, false, true, None).unwrap().unwrap();
            assert!(!serde_json::to_string(&report).unwrap().contains("OMIT"), "the report");
            wb.log_java_import(&report);
            assert!(wb.take_logs().iter().all(|l| !l.text.contains("OMIT")), "the log");
            drop(wb);
            let saved = std::fs::read_to_string(storage(&product).config_file).unwrap();
            assert!(!saved.contains("OMIT-GTP") && !saved.contains("OMIT-THREAD"));
            assert_eq!(saved.contains("OMIT-NAME"), !allowed.is_empty(), "{name}, allowed {allowed:?}");
            let config = workbench(&product, Recorder::default()).config().clone();
            assert_eq!(config.engine.engines.len(), 1 + allowed.len());
            assert_eq!(config.matches.first.name == name, !allowed.is_empty());
            let engine = serde_json::to_value(&config.engine.engines[0]).unwrap();
            assert_eq!(engine["gtpConfiguration"]["profile"], json!({"maxVisits":8, "search":{"threads":4}}));
            assert_eq!(engine["threadPolicy"]["environment"], json!({"cpu":"any"}));
            assert_eq!(engine["threadPolicy"]["katago-benchmark-threads"], 8);
        }
    }
}

/// Records of earlier versions load. Without what tells entries apart they are only matched while
/// one entry can be meant.
#[test]
fn earlier_origin_records_are_matched_only_while_one_entry_can_be_meant() {
    let entry = |moves: u32| json!({"name":"Alpha", "command":"engines/fake-katago gtp", "initialCommand":format!("time_settings 20 3 {moves}")});
    let none = Vec::<usize>::new;
    for missing in [&["fingerprint", "similar"][..], &["fingerprint", "similar", "original"]] {
        let import = |entries: &[serde_json::Value]| {
            let tmp = tempfile::tempdir().unwrap();
            let java = java_dir(tmp.path());
            let product = tmp.path().join("product");
            write_entries(&java, entries);
            let mut wb = workbench(&product, Recorder::default());
            let id = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap()).id;
            let rows: Vec<u32> = (0..entries.len() as u32).collect();
            import_rows(&mut wb, id, &rows, false);
            drop(wb);
            let file = storage(&product).config_file;
            let mut old: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
            old["engine"].as_object_mut().unwrap().remove("javaFamilies");
            for origin in old["engine"]["javaOrigins"].as_object_mut().unwrap().values_mut() {
                for field in missing { origin.as_object_mut().unwrap().remove(*field); }
            }
            std::fs::write(&file, old.to_string()).unwrap();
            (tmp, java, product)
        };
        let (_one, java, product) = import(&[entry(4)]);
        assert_eq!(attributed(&product, &java), [[0]]);
        write_entries(&java, &[entry(6)]);
        assert_eq!(attributed(&product, &java), [[0]], "changed since");
        write_entries(&java, &[entry(4), entry(5)]);
        assert_eq!(attributed(&product, &java), [none(), none()], "two candidates");

        let (_two, java, product) = import(&[entry(4), entry(5)]);
        assert_eq!(attributed(&product, &java), [none(), none()]);
        write_entries(&java, &[entry(5)]);
        assert_eq!(attributed(&product, &java), [none()], "two records, one entry");
        let mut wb = workbench(&product, Recorder::default());
        let engines = wb.config().engine.engines[..1].to_vec();
        wb.save_engine_settings(engines, EngineStartup::Empty).unwrap();
        drop(wb);
        assert_eq!(attributed(&product, &java), [none()], "one of the two is deleted");
        let mut wb = workbench(&product, Recorder::default());
        wb.save_engine_settings(Vec::new(), EngineStartup::Empty).unwrap();
        write_entries(&java, &[entry(4)]);
        let id = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap()).id;
        import_rows(&mut wb, id, &[0], false);
        drop(wb);
        write_entries(&java, &[entry(5)]);
        assert_eq!(attributed(&product, &java), [none()], "both are deleted, then one entry is imported anew");
    }
}

/// Nothing the settings keep about an entry's origin depends on a credential, so entries that
/// differ only in one cannot be told apart by their records.
#[test]
fn origin_records_do_not_depend_on_credentials() {
    // The records name the source by its path, which has to be the same in both runs.
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    std::fs::write(java.join("engines/ikatago"), "client").unwrap();
    let origins = |name: &str, full: bool, entries: &[serde_json::Value]| {
        let product = tmp.path().join(name);
        write_entries(&java, entries);
        let mut wb = workbench(&product, Recorder::default());
        if full {
            let p = preview(&mut wb, &java);
            let secret: Vec<u32> = p.engines.iter().filter(|e| e.credential).map(|e| e.index).collect();
            wb.apply_java_import(p.id, &secret, false, false, false, None).unwrap().unwrap();
        } else {
            let p = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
            let rows: Vec<u32> = p.rows.iter().filter(|r| r.skip.is_none() || !r.conflicts.is_empty()).map(|r| r.index).collect();
            import_rows(&mut wb, p.id, &rows, false);
        }
        let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(storage(&product).config_file).unwrap()).unwrap();
        let kept = &raw["engine"]["javaOrigins"];
        raw["engine"]["engines"].as_array().unwrap().iter().map(|e| kept[e["id"].as_str().unwrap()].clone()).collect::<Vec<_>>()
    };
    let client = |password: &str| json!({"name":"Client", "command":format!("engines/ikatago --username Alice --password {password} --platform all")});
    let private = |token: &str| json!({"name":"Private", "command":"engines/fake-katago gtp", "gtpConfigurationProtocol":"p",
        "gtpConfigurationProfile":{"maxVisits":8, "token":token},
        "threadPolicy":{"source":"BENCHMARK", "environment":{"cpu":"any", "password":token}}});
    let remote = |password: &str| json!({"name":"Remote", "command":"katago gtp", "useJavaSSH":true, "ip":"offline.invalid", "userName":"go", "password":password});
    let named = |token: &str| json!({"name":format!("token={token}"), "command":"engines/fake-katago named"});
    let wrapper = |password: &str| json!({"name":format!("sshpass -p {password} ssh go@offline.invalid"), "command":"engines/fake-katago wrapped"});

    let first = origins("a", false, &[client("OMIT-ONE"), client("OMIT-TWO"), remote("QUJD")]);
    assert_eq!(first, origins("b", false, &[client("OMIT-SIX"), client("OMIT-ONE"), remote("REVG")]));
    let prints: Vec<_> = first.iter().map(|o| o["fingerprint"].as_str().unwrap()).collect();
    assert_eq!(prints.iter().collect::<std::collections::HashSet<_>>().len(), 3, "still told apart by their place");

    let first = origins("c", true, &[private("OMIT-ONE"), client("OMIT-ONE"), remote("QUJD"), named("OMIT-ONE"), wrapper("OMIT-ONE")]);
    assert_eq!(first, origins("d", true, &[private("OMIT-TWO"), client("OMIT-TWO"), remote("REVG"), named("OMIT-TWO"), wrapper("OMIT-TWO")]));
    assert!(first[0]["fingerprint"].is_string());
    assert!(first[1..].iter().all(serde_json::Value::is_null), "no comparison key for entries with credentials");

    write_entries(&java, &[named("OMIT-ONE"), wrapper("OMIT-ONE")]);
    let mut wb = workbench(&tmp.path().join("e"), Recorder::default());
    let view = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
    assert!(view.rows.iter().all(|r| r.skip == Some(lizzie_core::api::JavaEngineSkip::Credentials)));
    assert!(!serde_json::to_string(&view).unwrap().contains("OMIT"));
}

/// `config.txt` can be out of reach both when a submission re-reads it and when the form then
/// refreshes. Once it is back, the same draft must be able to read it again.
#[test]
fn a_source_that_was_unreadable_twice_can_be_read_again_by_the_same_draft_only() {
    use lizzie_core::api::{CommandResult, JavaEngineRepair};
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let config = java.join("config.txt");
    let away = java.join("away");
    let entry = |id: &str, file: &str| json!({"id":id, "name":id, "command":format!("engines/fake-katago -config {file}")});
    let write = |rows| std::fs::write(&config, json!({"leelaz":{"engine-settings-list":rows}}).to_string()).unwrap();
    write(json!([entry("A", "missing.cfg"), entry("B", "cfg/gtp.cfg")]));
    let source = JavaSource::new(&java, None);
    let first = wb.preview_java_engines(java_import::read_engines(&source).unwrap());
    let p = repair(&mut wb, first.id, JavaEngineRepair::File {
        index: 0, reference: 1, path: java.join("cfg/gtp.cfg").display().to_string(), only: true,
    });
    let planned = |wb: &mut Workbench, id| {
        let plan = wb.java_engine_selection(id, &[0], vec![]).unwrap()();
        let CommandResult::JavaEnginesPlan { plan, .. } = wb.finish_java_engine_selection(plan) else { panic!() };
        plan
    };
    let old_plan = planned(&mut wb, p.id);
    let before = wb.config().clone();
    std::fs::rename(&config, &away).unwrap();
    for _ in 0..2 {
        let (request, again) = wb.begin_java_engine_reread(p.id, &source).unwrap();
        assert!(java_import::read_engines(&again).is_err());
        assert!(wb.java_preview_current(request));
        // The unread preview keeps no authority: neither its plan nor a new one can be used.
        assert!(wb.begin_selected_engine_import(p.id, old_plan, &additions(&[0])).is_none());
        assert!(wb.java_engine_selection(p.id, &[0], vec![]).is_none());
        assert!(wb.java_engine_source(p.id).is_none());
    }
    assert!(wb.begin_java_engine_reread(first.id, &source).is_none());
    assert!(wb.begin_java_engine_reread(p.id, &JavaSource::new(&java, Some(tmp.path()))).is_none());
    // The other entry changed meanwhile: only that one loses its place in the draft.
    std::fs::rename(&away, &config).unwrap();
    write(json!([entry("A", "missing.cfg"), entry("B", "cfg/gtp.cfg -changed")]));
    let (late, _) = wb.begin_java_engine_reread(p.id, &source).unwrap();
    let (request, again) = wb.begin_java_engine_reread(p.id, &source).unwrap();
    assert!(!wb.java_preview_current(late) && wb.java_preview_current(request));
    let fresh = wb.refresh_java_engines(java_import::read_engines(&again).unwrap(), Some(p.id));
    assert_eq!(fresh.rows.iter().map(|r| r.previous_index).collect::<Vec<_>>(), [Some(0), None]);
    assert!(fresh.rows[0].command.contains("gtp.cfg") && !fresh.rows[0].can_keep_missing);
    assert_eq!(wb.config(), &before);
    assert!(wb.begin_selected_engine_import(fresh.id, old_plan, &additions(&[0])).is_none());
    let plan = planned(&mut wb, fresh.id);
    wb.begin_selected_engine_import(fresh.id, plan, &additions(&[0])).unwrap();
    let current = java_import::read_engines(wb.java_engine_source(fresh.id).unwrap()).unwrap();
    wb.apply_java_engines(fresh.id, &additions(&[0]), false, None, current).unwrap().unwrap();
    assert!(wb.begin_java_engine_reread(fresh.id, &source).is_none());
    assert_eq!(saved_config(&product).engine.engines.len(), 1);

    // A preview of something else, even one that failed, is the later request.
    for other in [false, true] {
        let p = wb.preview_java_engines(java_import::read_engines(&source).unwrap());
        if other { wb.begin_java_engine_reread(p.id, &source).unwrap(); }
        wb.begin_java_preview();
        assert!(wb.begin_java_engine_reread(p.id, &source).is_none());
    }
}

#[test]
fn a_single_repair_cannot_migrate_when_an_identical_entry_disappears_or_appears() {
    use lizzie_core::api::JavaEngineRepair;
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let entry = json!({"name":"Twin", "command":"engines/fake-katago -config missing.cfg"});
    let write = |n| std::fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":vec![entry.clone();n]}}).to_string()).unwrap();
    let source = JavaSource::new(&java, None);
    for n in [1, 3] {
        write(2);
        let p = wb.preview_java_engines(java_import::read_engines(&source).unwrap());
        let p = repair(&mut wb, p.id, JavaEngineRepair::File {
            index: 1, reference: 1, path: java.join("cfg/gtp.cfg").display().to_string(), only: true,
        });
        assert!(p.rows[0].can_keep_missing && p.rows[1].command.contains("gtp.cfg"));
        write(n);
        let fresh = java_import::read_engines(wb.java_engine_source(p.id).unwrap()).unwrap();
        let updated = wb.refresh_java_engines(fresh, Some(p.id));
        assert!(updated.rows.iter().all(|r| r.previous_index.is_none() && r.can_keep_missing && r.command.contains("missing.cfg")));
    }
}

#[cfg(unix)]
#[test]
fn moving_a_tree_does_not_follow_a_later_link_to_a_different_target() {
    use lizzie_core::api::JavaEngineRepair;
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let old = java.join("old");
    let new = java.join("new");
    std::fs::create_dir_all(new.join("sub")).unwrap();
    std::fs::write(new.join("sub/gtp.cfg"), "ok").unwrap();
    let command = format!(r#"engines/fake-katago -config "{}/sub/gtp.cfg""#, old.display());
    std::fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[{"name":"A","command":command}]}}).to_string()).unwrap();
    let p = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
    let p = repair(&mut wb, p.id, JavaEngineRepair::Root { old: old.display().to_string(), new: new.display().to_string() });
    assert!(!p.rows[0].can_keep_missing && p.rows[0].command.contains("new/sub/gtp.cfg"));
    std::fs::rename(new.join("sub"), new.join("aside")).unwrap();
    std::os::unix::fs::symlink(java.join("cfg"), new.join("sub")).unwrap();
    let fresh = java_import::read_engines(wb.java_engine_source(p.id).unwrap()).unwrap();
    let updated = wb.refresh_java_engines(fresh, Some(p.id));
    assert!(updated.rows[0].previous_index.is_none() && updated.rows[0].can_keep_missing);
    assert!(updated.rows[0].command.contains("old/sub/gtp.cfg"));
}

#[test]
fn engine_selection_tracks_shared_inline_files_even_with_independent_external_programs() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let mut entries = Vec::new();
    for (i, args) in [
        "-model=weights/model.bin.gz", "--weights weights/model.bin.gz -config=cfg/gtp.cfg", "--config cfg/gtp.cfg", "gtp",
    ].iter().enumerate() {
        let program = tmp.path().join(format!("engine-{i}"));
        std::fs::write(&program, "offline").unwrap();
        entries.push(json!({"name":format!("Engine {i}"), "command":format!(r#""{}" {args}"#, program.display())}));
    }
    std::fs::write(java.join("config.txt"), json!({"leelaz":{"engine-settings-list":entries}}).to_string()).unwrap();
    let source = JavaSource::new(&java, None);
    let read = || java_import::read_engines(&source).unwrap();
    let p = wb.preview_java_engines(read());
    assert_eq!(p.rows[0].shared_with, [1]);
    assert_eq!(p.rows[1].shared_with, [0, 2]);
    assert_eq!(p.rows[2].shared_with, [1]);
    assert!(p.rows[3].shared_with.is_empty());
    assert!(p.rows[..3].iter().all(|r| r.depends_on_java && r.skip.is_none()));
    assert!(!p.rows[3].depends_on_java);
    std::fs::remove_file(java.join("weights/model.bin.gz")).unwrap();
    assert_eq!(wb.apply_java_engines(p.id, &additions(&[0, 1]), false, None, read()).unwrap(), Err(IMPORT_STALE));
    assert!(wb.config().engine.engines.is_empty());
}

#[test]
fn engine_selection_respects_a_remote_default_after_blank_entries() {
    use lizzie_core::engine::cloud::{CloudLaunch, CloudProvider};
    let tmp = tempfile::tempdir().unwrap();
    let source = JavaSource::new(&java_dir(tmp.path()), None);
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let remote = EngineProfile {
        id: "cloud".into(), cloud: Some(CloudLaunch {
            provider: CloudProvider::Custom, identifier: "profile".into(), args: String::new(), url: "https://example.invalid".into(),
        }), ..EngineProfile::default()
    };
    wb.save_engine_settings(vec![EngineProfile::default(), remote], EngineStartup::Default).unwrap();
    let p = wb.preview_java_engines(java_import::read_engines(&source).unwrap());
    wb.apply_java_engines(p.id, &additions(&[0]), false, None, java_import::read_engines(&source).unwrap()).unwrap().unwrap();
    let saved = saved_config(&product).engine;
    assert_eq!(saved.default_index(), Some(1));
    assert_eq!(saved.engines[1].id, "cloud");
    assert_eq!(saved.last_engine, None);
}
#[test]
fn imports_basic_settings_and_reports_every_other_java_setting() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let before = snapshot(&java);
    let product = tmp.path().join("product");
    let recorder = Recorder::default();
    let mut wb = workbench(&product, recorder.clone());

    let p = preview(&mut wb, &java);
    let shown = serde_json::to_string(&p).unwrap();
    for secret in SECRETS {
        assert!(!shown.contains(secret), "{secret} must not appear in the preview");
    }
    assert!(p.replaces.is_empty(), "nothing chosen in this product yet");
    let status = |key: &str| item(&p.items, key).status;
    assert_eq!(status("ui.read-komi"), ImportStatus::Imported);
    assert_eq!(item(&p.items, "ui.limit-playout").value.as_deref(), Some("true"));
    assert_eq!(status("leelaz.limit-max-suggestion"), ImportStatus::Incompatible);
    assert_eq!(status("ui.board-theme"), ImportStatus::NotMigrated);
    let upload = item(&p.items, "ui.up-load-passwd");
    assert_eq!(
        (upload.status, upload.reason, upload.credential),
        (ImportStatus::NotMigrated, Some(ImportReason::Credential), true)
    );
    assert_eq!(status("logging.diagnosticsEnabled"), ImportStatus::NotMigrated);
    assert_eq!(status("persist:filesystem.last-folder"), ImportStatus::Imported);
    let images = item(&p.items, "persist:filesystem.last-image-folder");
    assert_eq!(
        (images.status, images.value.as_deref()),
        (ImportStatus::Imported, Some("/images"))
    );
    let window = item(&p.items, "persist:ui-persist.main-window-position");
    assert_eq!(
        (window.status, window.reason),
        (ImportStatus::Incompatible, Some(ImportReason::WindowCoordinates))
    );
    // An empty save folder holds no 存档与读档 slots.
    assert!(p.recovery.is_empty());

    // Engines: Java-relative paths resolved against the Java folder; problems found without
    // starting anything; the remote engine and the one with a token need confirmation.
    let local = &p.engines[0];
    let tokens = split_command(&local.command);
    assert_eq!(tokens[0], java.join("engines/fake-katago").to_string_lossy());
    assert_eq!(tokens[3], java.join("weights/model.bin.gz").to_string_lossy());
    assert!(local.problems.is_empty() && local.is_default && local.unmigrated_fields.is_empty());
    assert_eq!(
        local.incompatible_fields,
        ["managedProfileCommand", "managedProfileType"]
    );
    for key in [
        "ui.enable-startup-benchmark",
        "ui.network-proxy-mode",
        "ui.win-rate-always-black",
        "ui.show-katago-score-lead-with-komi",
        "ui.network-proxy-port",
    ] {
        assert_eq!(status(key), ImportStatus::Imported, "{key}");
    }
    assert!(p.engines[1].problems.contains(&EngineProblem::ProgramNotFound {
        path: "/nonexistent/katago".into()
    }));
    assert!(p.engines[1].problems.contains(&EngineProblem::FileNotFound {
        option: "-model".into(),
        path: "/nonexistent/model.bin.gz".into()
    }));
    assert!(p.engines[1]
        .problems
        .contains(&EngineProblem::InvalidValue { field: "height".into() }));
    // The remote engine's command runs on its SSH host as written; its password needs consent.
    let remote = &p.engines[2];
    assert_eq!(
        (remote.status, remote.reason, remote.command.as_str()),
        (ImportStatus::Imported, None, "katago gtp")
    );
    assert!(remote.credential && remote.problems.is_empty());
    assert!(p.engines[3].credential);

    let report = wb.apply_java_import(p.id, &[], false, false, false, None).unwrap().unwrap();
    assert!(report.restart_required, "English applies after a restart");
    for left_out in [2, 3] {
        assert_eq!(
            (report.engines[left_out].status, report.engines[left_out].reason),
            (ImportStatus::NotMigrated, Some(ImportReason::CredentialNotConfirmed))
        );
    }
    let shown = serde_json::to_string(&report).unwrap();
    assert!(SECRETS.iter().all(|s| !shown.contains(s)));
    // 五子棋无提子规则 is not taken over; the report says where Gomoku went.
    let no_capture = item(&report.items, "ui.no-capture");
    assert_eq!(
        (no_capture.status, no_capture.reason, no_capture.target),
        (ImportStatus::NotMigrated, Some(ImportReason::GomokuRecord), None)
    );

    let c = saved_config(&product);
    assert_eq!(c.ui.language, Language::EnUs);
    assert!(!c.record.read_komi && c.record.load_sgf_last && !c.record.show_replace_file_hint && !c.ui.play_sound);
    assert!(!c.record.append_winrate_to_comment);
    // 自动快析, 精析设置 (a relative command resolved in the Java folder), 轻量模型, 问题手.
    assert!(!c.record.auto_quick_analyze_on_load);
    let ae = &c.analysis_engine;
    let analysis = split_command(&ae.command);
    assert_eq!(
        (Path::new(&analysis[0]), analysis[1].as_str()),
        (java.join("engines/fake-katago").as_path(), "analysis"),
        "{}",
        ae.command
    );
    assert!(ae.command_customized && ae.reuse_current_engine && ae.max_visits == 1);
    assert_eq!(ae.batch_visits, 300, "批量精析 每手总计算量");
    assert!(c.quick_model.enabled);
    let pl = &c.problems;
    assert!(pl.showing && pl.side == ProblemSide::White && pl.sort == ProblemSort::MoveDesc);
    assert_eq!(pl.winrate_threshold, 5.5);
    assert_eq!(
        c.recent_files,
        (2..=6).map(|i| format!("/games/{i}.sgf")).collect::<Vec<_>>()
    );
    let a = &c.engine.analysis;
    assert_eq!(
        (
            a.limit_time,
            a.limit_playout,
            a.limit_playouts,
            a.max_analyze_time_seconds
        ),
        (false, true, 5000, 30)
    );
    assert_eq!(
        (a.limit_max_suggestion, a.limit_branch_length, a.interval_centisec),
        (10, 8, 20)
    );
    assert!(!a.fast_engine_change && !a.show_ponder_limited_tips && !a.auto_check_engine_alive);
    assert!(!a.enable_lizzie_cache && a.stop_at_empty_board && !a.always_gtp);
    assert_eq!(
        c.display,
        DisplaySettings {
            winrate_always_black: true,
            score_lead_with_komi: true,
            ..DisplaySettings::default()
        }
    );
    assert_eq!(
        (c.engine.kata_rules.as_str(), c.engine.auto_load_kata_rules),
        ("japanese", true)
    );
    assert_eq!((c.engine.kata_pda, c.engine.kata_pda_enabled), (Some(0.5), true));
    let names: Vec<&str> = c.engine.engines.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Local", "Broken"]);
    let local = &c.engine.engines[0];
    assert_eq!(
        (local.komi, local.initial_command.as_str(), local.is_default),
        (EngineKomi::Fixed(6.5), "time_settings 0 1 0", true)
    );
    // Thread policy with its benchmark results and the GTP configuration profile come along; the
    // Java package-management marker does not (this client did not install those files).
    let policy = local.thread_policy.as_ref().expect("thread policy");
    assert_eq!(
        (policy.source_revision, policy.threads, policy.backend.as_str()),
        (3, 12, "CUDA")
    );
    assert!(policy.environment.is_some());
    let gtp = local.gtp_configuration.as_ref().expect("gtp configuration");
    assert_eq!(
        (gtp.protocol.as_str(), gtp.profile.get("maxVisits")),
        ("katago-gtp-config-v1", Some(&json!(800)))
    );
    assert!(local.managed.is_none());
    assert!(c.engine.startup_benchmark);
    assert_eq!(
        (
            c.network.proxy_mode,
            c.network.proxy_host.as_str(),
            c.network.proxy_port
        ),
        (ProxyMode::Manual, "127.0.0.1", 7897)
    );
    assert_eq!((c.engine.engines[1].width, c.engine.engines[1].height), (9, 19));
    let e = &c.edit;
    assert_eq!(
        (e.allow_double_click, e.allow_drag, e.show_right_menu, e.show_new_board_hint, e.show_markup_tools),
        (false, true, false, false, true)
    );
    assert_eq!(
        (c.live.always_goto_last, c.live.open_html_on_live),
        (true, false),
        "both differ from the defaults"
    );
    assert_eq!(
        (e.other_size_width, e.other_size_height),
        (7, 21),
        "a size Java's dialog cannot hold is not taken over"
    );
    assert_eq!(
        (c.engine.startup, c.engine.last_engine.as_deref()),
        (EngineStartup::Last, Some("java-0"))
    );
    let persisted: Persisted = serde_json::from_slice(&std::fs::read(storage(&product).persist_file).unwrap()).unwrap();
    assert_eq!(persisted.last_folder.as_deref(), Some("/games"));
    assert!(!std::fs::read_to_string(storage(&product).config_file)
        .unwrap()
        .contains("SECRET"));

    // The Java folder is exactly as it was.
    assert_eq!(snapshot(&java), before);

    // This new profile's first-use guide is in progress: its import starts no engine. The guide's
    // end starts the imported engine, and so does a restart, from the Java engine's files.
    assert!(recorder.0.lock().unwrap().is_empty(), "nothing starts while the guide is in progress");
    wb.set_onboarding(Onboarding::Completed).unwrap();
    let launched = recorder.0.lock().unwrap().clone();
    assert_eq!(
        launched.last().unwrap().program,
        java.join("engines/fake-katago").to_string_lossy()
    );
    let again = Recorder::default();
    let mut wb2 = workbench(&product, again.clone());
    wb2.start_engines();
    assert_eq!(
        again.0.lock().unwrap()[0].program,
        java.join("engines/fake-katago").to_string_lossy()
    );
    assert_eq!(wb2.view(false).settings.active_language, Language::EnUs);
}

#[test]
fn credentials_are_copied_only_when_confirmed() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let report = wb.apply_java_import(p.id, &[3], false, false, false, None).unwrap().unwrap();
    assert_eq!(report.engines[3].status, ImportStatus::Imported);
    let c = saved_config(&product);
    let proxy = c.engine.engines.iter().find(|e| e.name == "Proxy").unwrap();
    assert!(
        proxy.command.ends_with(SECRETS[2]),
        "the confirmed command is kept as written"
    );
    // A preview is applied once.
    assert_eq!(wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(), Err(IMPORT_STALE));
}

#[test]
fn a_staged_copy_cannot_authorize_a_different_credential_selection() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert!(p.engines[2].files.is_empty(), "SSH paths are never local resources");
    std::fs::create_dir_all(&product).unwrap();
    let before = snapshot(&product);
    let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
    assert!(wb.finish_java_engine_copy(p.id, job.run(|_, _| {})).unwrap());
    assert_eq!(wb.apply_java_import(p.id, &[3], false, false, true, None).unwrap(), Err(IMPORT_STALE));
    assert_eq!(snapshot(&product), before);
    let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
    assert!(wb.finish_java_engine_copy(p.id, job.run(|_, _| {})).unwrap());
    let report = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(report.engines[3].status, ImportStatus::NotMigrated);
    assert!(report.engines[3].files.is_empty());
    assert!(report.engines[0].files.iter().all(|file| !file.users.contains(&3)));
    let history = snapshot(&storage(&product).resources_dir.join("java-import/history"));
    assert_eq!(history.len(), 1);
    let receipt = std::str::from_utf8(&history[0].1).unwrap();
    let shown = serde_json::to_string(&report).unwrap();
    for secret in SECRETS {
        assert!(!receipt.contains(secret) && !shown.contains(secret));
    }
    assert!(!saved_config(&product).engine.engines.iter().any(|e| e.name == "Proxy"));
}

#[test]
fn settings_chosen_in_this_product_are_replaced_only_after_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    // The guide is finished: the settings are the user's own.
    wb.set_onboarding(Onboarding::Completed).unwrap();
    let mine = EngineProfile {
        name: "Mine".into(),
        command: "mine gtp".into(),
        ..EngineProfile::default()
    };
    wb.save_engine_settings(vec![mine], EngineStartup::Empty).unwrap();
    wb.set_play_sound(false).unwrap();
    let before = std::fs::read(storage(&product).config_file).unwrap();

    let p = preview(&mut wb, &java);
    assert!(p.replaces.contains(&ImportTarget::Engines));
    assert!(p.replaces.contains(&ImportTarget::EngineStartup));
    assert!(
        !p.replaces.contains(&ImportTarget::PlaySound),
        "same value as Java: nothing to replace"
    );
    assert_eq!(
        wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(),
        Err(IMPORT_NEEDS_REPLACE)
    );
    assert_eq!(std::fs::read(storage(&product).config_file).unwrap(), before);
    assert_eq!(wb.config().engine.engines[0].name, "Mine");

    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(wb.config().engine.engines[0].name, "Local");
}

#[test]
fn a_failed_write_leaves_both_settings_files_and_the_session_unchanged() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    wb.set_play_sound(false).unwrap();
    let config_before = std::fs::read(storage(&product).config_file).unwrap();
    // persist.json cannot be replaced: a directory is in its place.
    std::fs::create_dir_all(storage(&product).persist_file.join("blocker")).unwrap();

    let p = preview(&mut wb, &java);
    assert!(wb.apply_java_import(p.id, &[], false, false, true, None).is_err());
    assert_eq!(std::fs::read(storage(&product).config_file).unwrap(), config_before);
    assert_eq!(wb.config().ui.language, Language::System);
    assert!(wb.config().engine.engines.is_empty());
    let leftovers: Vec<_> = std::fs::read_dir(product.join("config"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");

    // Once the obstacle is gone the same preview imports.
    std::fs::remove_dir_all(storage(&product).persist_file).unwrap();
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(wb.config().ui.language, Language::EnUs);
}

#[cfg(unix)]
#[test]
fn a_settings_file_that_cannot_be_kept_is_not_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    wb.set_play_sound(false).unwrap();
    let config_file = storage(&product).config_file;
    let before = std::fs::read(&config_file).unwrap();
    std::fs::set_permissions(&config_file, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&config_file).is_ok() {
        return; // running with privileges that read anything: nothing to show
    }
    std::fs::create_dir_all(storage(&product).persist_file.join("blocker")).unwrap();
    let p = preview(&mut wb, &java);
    assert!(wb.apply_java_import(p.id, &[], false, false, true, None).is_err());
    std::fs::set_permissions(&config_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        std::fs::read(&config_file).unwrap(),
        before,
        "the existing settings file is kept"
    );
}

#[test]
fn diagnostics_and_rejected_values_never_show_credentials() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = json!({
        "ui": { "kata-rules": "japanese", "recent-file-paths": [{ "path": "https://bob:RECENT-SECRET@example.invalid/a.sgf" }] },
        "leelaz": { "engine-settings-list": [{
            "name": "Missing",
            "command": "/missing/katago gtp -model https://alice:URL-SECRET@example.invalid/m.bin.gz",
        }] },
    });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert!(!p.engines[0].problems.is_empty());
    let shown = serde_json::to_string(&p).unwrap();
    assert!(
        !shown.contains("URL-SECRET") && !shown.contains("RECENT-SECRET"),
        "{shown}"
    );

    // A malformed engine list is reported without its content.
    let broken = json!({ "leelaz": { "engine-settings-list": { "password": "OBJECT-SECRET" } } });
    std::fs::write(java.join("config.txt"), broken.to_string()).unwrap();
    let p = preview(&mut wb, &java);
    let list = item(&p.items, "leelaz.engine-settings-list");
    assert_eq!(list.status, ImportStatus::Incompatible);
    assert!(!serde_json::to_string(&p).unwrap().contains("OBJECT-SECRET"));
}

#[test]
fn once_this_product_has_settings_every_change_needs_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    // The guide is finished: the settings are the user's own.
    wb.set_onboarding(Onboarding::Completed).unwrap();
    // Chosen explicitly, even though it equals the default.
    wb.set_play_sound(false).unwrap();
    wb.set_play_sound(true).unwrap();
    let p = preview(&mut wb, &java);
    assert!(p.replaces.contains(&ImportTarget::PlaySound), "{:?}", p.replaces);
    assert_eq!(
        wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(),
        Err(IMPORT_NEEDS_REPLACE)
    );
    assert!(wb.config().ui.play_sound);
}

#[test]
fn engine_paths_resolve_like_java_launches_them() {
    // `CommandLaunchHelper`: a bare program name is looked up on PATH, its relative resources
    // in the Java folder; a Java engine's relative `-jar` file is resolved too.
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    std::fs::write(java.join("engines/leela.jar"), "x").unwrap();
    let config = json!({ "leelaz": { "engine-settings-list": [
        { "name": "OnPath", "command": "katago-on-path gtp -model weights/model.bin.gz" },
        { "name": "Jar", "command": "java -jar engines/leela.jar gtp" },
    ] } });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let c = java_import::read(&JavaSource::new(&java, None)).unwrap();
    let engines: Vec<_> = c
        .mapped
        .engines
        .unwrap()
        .into_iter()
        .map(|m| m.profile.command)
        .collect();
    let model = java.join("weights/model.bin.gz").to_string_lossy().into_owned();
    let jar = java.join("engines/leela.jar").to_string_lossy().into_owned();
    assert_eq!(
        split_command(&engines[0]),
        ["katago-on-path", "gtp", "-model", model.as_str()]
    );
    assert_eq!(split_command(&engines[1]), ["java", "-jar", jar.as_str(), "gtp"]);
}

#[test]
fn after_resetting_the_interface_position_only_the_imported_folder_is_saved() {
    // `Config.deletePersist`: the reset placement stays gone until the next start; the folder
    // the user imports is kept, even when it equals the folder used before the reset.
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let st = storage(&product);
    std::fs::create_dir_all(st.persist_file.parent().unwrap()).unwrap();
    let saved = json!({ "lastFolder": "/games", "window": { "x": 5, "y": 6, "width": 900, "height": 700, "maximized": false } });
    std::fs::write(&st.persist_file, saved.to_string()).unwrap();
    let mut wb = workbench(&product, Recorder::default());
    wb.reset_ui_position().unwrap();
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let reopened = workbench(&product, Recorder::default());
    assert_eq!(reopened.persisted().last_folder.as_deref(), Some("/games"));
    assert_eq!(
        reopened.persisted().window,
        None,
        "the reset placement is not written back"
    );
}

#[test]
fn a_different_last_engine_choice_needs_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[2, 3], false, false, false, None).unwrap().unwrap();
    // The guide is finished: the imported settings are the user's own.
    wb.set_onboarding(Onboarding::Completed).unwrap();
    // The same Java settings, except the engine used last.
    let config = std::fs::read_to_string(java.join("config.txt")).unwrap();
    std::fs::write(
        java.join("config.txt"),
        config.replace("\"last-engine\": 0", "\"last-engine\": 1"),
    )
    .unwrap();
    let p = preview(&mut wb, &java);
    // The credentials are chosen after the preview: copying none of them would also leave out
    // the two engines carrying them.
    assert_eq!(p.replaces, [ImportTarget::LastEngine, ImportTarget::Engines]);
    for copy in [&[2, 3][..], &[]] {
        assert_eq!(
            wb.apply_java_import(p.id, copy, false, false, false, None).unwrap(),
            Err(IMPORT_NEEDS_REPLACE)
        );
    }
    assert_eq!(wb.config().engine.last_engine.as_deref(), Some("java-0"));
}

#[test]
fn engines_left_out_for_their_credentials_on_a_later_import_need_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = json!({
        "ui": { "autoload-empty": true, "last-engine": 0 },
        "leelaz": { "engine-settings-list": [
            { "id": "proxy-1", "name": "Proxy", "command": format!("katago gtp --token {}", SECRETS[2]), "isDefault": false },
        ] },
    });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    // The first import needs no replace confirmation; the credential copy is confirmed.
    let p = preview(&mut wb, &java);
    assert!(p.replaces.is_empty());
    wb.apply_java_import(p.id, &[0], false, false, false, None).unwrap().unwrap();
    // The guide is finished: the imported settings are the user's own.
    wb.set_onboarding(Onboarding::Completed).unwrap();
    let before = std::fs::read(storage(&product).config_file).unwrap();

    // The same Java settings again: leaving the credential unticked would remove the engine.
    let p = preview(&mut wb, &java);
    assert_eq!(p.replaces, [ImportTarget::Engines, ImportTarget::LastEngine]);
    assert_eq!(wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(), Err(IMPORT_NEEDS_REPLACE));
    assert_eq!(std::fs::read(storage(&product).config_file).unwrap(), before);
    assert_eq!(wb.config().engine.engines.len(), 1);
    assert_eq!(wb.config().engine.last_engine.as_deref(), Some("proxy-1"));
    // Copying it again changes nothing, so no confirmation is needed.
    wb.apply_java_import(p.id, &[0], false, false, false, None).unwrap().unwrap();
    assert_eq!(wb.config().engine.engines.len(), 1);
}

#[test]
fn a_different_dismissed_startup_benchmark_prompt_needs_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let write = |signature: &str, version: u32| {
        let ui = json!({ "ui": {
            "katago-startup-benchmark-dismissed-signature": signature,
            "katago-startup-benchmark-dismissed-version": version,
        } });
        std::fs::write(java.join("config.txt"), ui.to_string()).unwrap();
    };
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    write("sig-a", 1);
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, false, None).unwrap().unwrap();
    // The guide is finished: the imported settings are the user's own.
    wb.set_onboarding(Onboarding::Completed).unwrap();
    for (signature, version) in [("sig-b", 1), ("sig-a", 2)] {
        write(signature, version);
        let p = preview(&mut wb, &java);
        assert_eq!(p.replaces, [ImportTarget::StartupBenchmark], "{signature} {version}");
        assert_eq!(wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(), Err(IMPORT_NEEDS_REPLACE));
        assert_eq!(wb.config().engine.startup_benchmark_dismissed_signature, "sig-a");
        assert_eq!(wb.config().engine.startup_benchmark_dismissed_version, 1);
    }
}

#[test]
fn after_resetting_the_interface_position_an_imported_picture_folder_is_kept() {
    // A Java profile that saved a picture but never opened a game record (`last-folder` "").
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), json!({ "ui": {} }).to_string()).unwrap();
    let persist = json!({ "filesystem": { "last-folder": "", "last-image-folder": "/pictures" } });
    std::fs::write(java.join("persist"), persist.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    wb.reset_ui_position().unwrap();
    let p = preview(&mut wb, &java);
    assert_eq!(item(&p.items, "persist:filesystem.last-image-folder").status, ImportStatus::Imported);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    drop(wb);
    let reopened = workbench(&product, Recorder::default());
    assert_eq!(reopened.persisted().last_image_folder.as_deref(), Some("/pictures"));
    assert_eq!(reopened.persisted().last_folder, None);
}

#[test]
fn a_placement_reset_before_an_import_does_not_come_back() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), "{}").unwrap();
    std::fs::write(java.join("persist"), json!({"filesystem": {"last-folder": "/imported-games"}}).to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let frame = FramePlacement { x: 11, y: 22, width: 333, height: 444, columns: vec![35, 20, 40, 70, 35, 50, 35] };
    let window = WindowPlacement { x: 5, y: 6, width: 900, height: 700, maximized: false };
    wb.persist_ui(Some(window), Some(frame), Some(vec![10, 30, 30, 45, 30])).unwrap();
    drop(wb);
    let mut wb = workbench(&product, Recorder::default());
    assert!(wb.persisted().suggestions_frame_7.is_some());
    wb.reset_ui_position().unwrap();
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    drop(wb);
    let reopened = workbench(&product, Recorder::default());
    let persisted = reopened.persisted();
    assert_eq!(persisted.last_folder.as_deref(), Some("/imported-games"));
    assert_eq!(persisted.window, None);
    assert_eq!(persisted.suggestions_frame_7, None);
    assert_eq!(persisted.main_list_columns, None);
}

#[test]
fn imports_after_one_interface_reset_keep_each_others_folders() {
    // One 重置界面位置, then a Java profile holding only a picture folder and one holding only a
    // game record folder, in either order: after a restart both folders are there and the reset
    // placement and column widths stay gone.
    for pictures_first in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let pictures = tmp.path().join("java-pictures");
        let games = tmp.path().join("java-games");
        for (dir, folders) in [
            (&pictures, json!({ "last-folder": "", "last-image-folder": "/pictures" })),
            (&games, json!({ "last-folder": "/games" })),
        ] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("config.txt"), "{}").unwrap();
            std::fs::write(dir.join("persist"), json!({ "filesystem": folders }).to_string()).unwrap();
        }
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        let frame = FramePlacement { x: 11, y: 22, width: 333, height: 444, columns: vec![35, 20, 40, 70, 35, 50, 35] };
        let window = WindowPlacement { x: 5, y: 6, width: 900, height: 700, maximized: false };
        wb.persist_ui(Some(window), Some(frame), Some(vec![10, 30, 30, 45, 30])).unwrap();
        drop(wb);
        let mut wb = workbench(&product, Recorder::default());
        wb.reset_ui_position().unwrap();
        let order = if pictures_first { [&pictures, &games] } else { [&games, &pictures] };
        for java in order {
            let p = preview(&mut wb, java);
            assert!(p.replaces.is_empty(), "pictures first {pictures_first}: {:?}", p.replaces);
            wb.apply_java_import(p.id, &[], false, false, false, None).unwrap().unwrap();
        }
        drop(wb);
        let reopened = workbench(&product, Recorder::default());
        let persisted = reopened.persisted();
        assert_eq!(persisted.last_image_folder.as_deref(), Some("/pictures"), "pictures first {pictures_first}");
        assert_eq!(persisted.last_folder.as_deref(), Some("/games"), "pictures first {pictures_first}");
        assert_eq!(persisted.window, None);
        assert_eq!(persisted.suggestions_frame_7, None);
        assert_eq!(persisted.main_list_columns, None);
    }
}

#[test]
fn after_an_interface_reset_a_different_imported_folder_still_needs_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), "{}").unwrap();
    let folders = |games: &str, pictures: &str| {
        let persist = json!({ "filesystem": { "last-folder": games, "last-image-folder": pictures } });
        std::fs::write(java.join("persist"), persist.to_string()).unwrap();
    };
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    wb.reset_ui_position().unwrap();
    folders("/games", "/pictures");
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, false, None).unwrap().unwrap();

    // Another picture folder replaces the one imported: refused until confirmed.
    folders("", "/other-pictures");
    let p = preview(&mut wb, &java);
    assert_eq!(p.replaces, [ImportTarget::LastImageFolder]);
    assert_eq!(wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(), Err(IMPORT_NEEDS_REPLACE));
    assert_eq!(workbench(&product, Recorder::default()).persisted().last_image_folder.as_deref(), Some("/pictures"));
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    drop(wb);
    let reopened = workbench(&product, Recorder::default());
    assert_eq!(reopened.persisted().last_image_folder.as_deref(), Some("/other-pictures"));
    assert_eq!(reopened.persisted().last_folder.as_deref(), Some("/games"));
}

#[test]
fn commands_carrying_unconfirmed_credentials_are_not_saved() {
    const MARKER: &str = "TEST_MARKER";
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let engine = format!("katago gtp --token {MARKER}");
    let config = json!({
        "ui": {
            "analysis-engine-command": format!("katago analysis --token {MARKER} -model m.bin.gz -config a.cfg"),
            "analysis-engine-command-customized": true,
            "engine-pk-black-commands": engine,
            "engine-pk-black-name": "Proxy",
            "engine-pk-white-commands": engine,
        },
        "leelaz": { "engine-settings-list": [
            { "id": "proxy-1", "name": "Proxy", "command": engine, "isDefault": false },
        ] },
    });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    for copy in [&[][..], &[0]] {
        let product = tmp.path().join(format!("product-{}", copy.len()));
        let mut wb = workbench(&product, Recorder::default());
        let analysis_before = wb.config().analysis_engine.clone();
        let p = preview(&mut wb, &java);
        assert!(!serde_json::to_string(&p).unwrap().contains(MARKER));
        let report = wb.apply_java_import(p.id, copy, false, false, true, None).unwrap().unwrap();
        assert!(!serde_json::to_string(&report).unwrap().contains(MARKER));
        // 精析设置 has no confirmation of its own: its command and flag stay this product's.
        assert_eq!(wb.config().analysis_engine.command, analysis_before.command);
        assert_eq!(wb.config().analysis_engine.command_customized, analysis_before.command_customized);
        for key in ["ui.analysis-engine-command", "ui.analysis-engine-command-customized"] {
            let it = item(&report.items, key);
            assert_eq!((it.status, it.reason), (ImportStatus::NotMigrated, Some(ImportReason::Credential)), "{key}");
        }
        // A side's command comes over with the engine it names, so only with its credentials.
        let sides = &wb.config().matches;
        let saved = std::fs::read_to_string(storage(&product).config_file).unwrap();
        if copy.is_empty() {
            assert!(!saved.contains(MARKER), "nothing confirmed, nothing saved");
            assert_eq!((sides.first.commands.as_str(), sides.second.commands.as_str()), ("", ""));
            for key in ["ui.engine-pk-black-commands", "ui.engine-pk-white-commands"] {
                let it = item(&report.items, key);
                assert_eq!((it.status, it.reason), (ImportStatus::NotMigrated, Some(ImportReason::CredentialNotConfirmed)), "{key}");
            }
        } else {
            assert_eq!((sides.first.commands.as_str(), sides.second.commands.as_str()), (engine.as_str(), engine.as_str()));
            assert_eq!(item(&report.items, "ui.engine-pk-black-commands").status, ImportStatus::Imported);
        }
        assert_eq!(sides.first.name, "Proxy");
    }
}

#[test]
fn analysis_and_match_commands_without_credentials_still_come_over() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = json!({ "ui": {
        "analysis-engine-command": "katago analysis -model /m.bin.gz -config /a.cfg",
        "analysis-engine-command-customized": true,
        "engine-pk-black-commands": "katago gtp -model /m.bin.gz",
        "engine-pk-white-commands": "leelaz --gtp",
    } });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    let report = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    for key in ["ui.analysis-engine-command", "ui.engine-pk-black-commands", "ui.engine-pk-white-commands"] {
        assert_eq!(item(&report.items, key).status, ImportStatus::Imported, "{key}");
    }
    let c = wb.config();
    assert_eq!(c.analysis_engine.command, "katago analysis -model /m.bin.gz -config /a.cfg");
    assert!(c.analysis_engine.command_customized);
    assert_eq!(c.matches.first.commands, "katago gtp -model /m.bin.gz");
    assert_eq!(c.matches.second.commands, "leelaz --gtp");
}

/// Java's sides replace the entries remembered here, which are remembered by their ids too.
#[test]
fn a_confirmed_java_reimport_replaces_the_remembered_match_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = json!({
        "ui": {
            "engine-pk-black-commands": "b gtp", "engine-pk-black-name": "B",
            "engine-pk-white-commands": "b gtp", "engine-pk-white-name": "B",
        },
        "leelaz": { "engine-settings-list": [
            { "id": "a", "name": "A", "command": "a gtp", "isDefault": true },
            { "id": "b", "name": "B", "command": "b gtp", "isDefault": false },
        ] },
    });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    // What is chosen after each import: A for both sides, then only for Black, so that the last
    // import leaves White's choice as it is.
    for (round, white) in [("first import", 0), ("import again", 1), ("import with White unchanged", 1)] {
        let p = preview(&mut wb, &java);
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        let matches = wb.view(false).settings.matches;
        assert_eq!((matches.first_engine, matches.second_engine), (Some(1), Some(1)), "{round}");
        let chosen = |k: usize| MatchIdentity::of(&wb.config().engine.engines[k]);
        let settings = MatchSettings { first: chosen(0), second: chosen(white), ..matches.settings };
        wb.engine_match(MatchCommand::SetValues { settings, session: matches.session }).unwrap();
        let matches = wb.view(false).settings.matches;
        assert_eq!((matches.first_engine, matches.second_engine), (Some(0), Some(white as u32)));
    }
}

#[test]
fn commands_with_unc_paths_or_escaped_quotes_are_not_taken_for_credentials() {
    let analysis = r#"\\srv\Users\katago.exe analysis -config \"C:\Program Files\a.cfg\""#;
    let black = r"\\srv\Users\katago.exe gtp -model \\srv\Users\m.bin.gz";
    let white = r#"katago.exe gtp -config \"C:\a b\x.cfg\""#;
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = json!({
        "ui": {
            "analysis-engine-command": analysis,
            "analysis-engine-command-customized": true,
            "engine-pk-black-commands": black,
            "engine-pk-white-commands": white,
        },
        "leelaz": { "engine-settings-list": [
            { "id": "unc-1", "name": "Unc", "command": black, "isDefault": false },
        ] },
    });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    let report = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let keys = ["ui.analysis-engine-command", "ui.engine-pk-black-commands", "ui.engine-pk-white-commands"];
    let shown: Vec<_> = keys
        .iter()
        .map(|&key| {
            let it = item(&report.items, key);
            (key, it.status, it.credential)
        })
        .collect();
    assert_eq!(shown, keys.map(|key| (key, ImportStatus::Imported, false)));
    let c = wb.config();
    assert_eq!(c.analysis_engine.command, analysis);
    assert!(c.analysis_engine.command_customized);
    assert_eq!((c.matches.first.commands.as_str(), c.matches.second.commands.as_str()), (black, white));
    assert!(!p.engines[0].credential);
}

#[test]
fn commands_hiding_credentials_behind_escapes_are_still_taken_for_credentials() {
    const MARKER: &str = "TEST_MARKER";
    let engine = format!(r"\\srv\Users\katago.exe gtp --t\u006fken {MARKER}");
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = json!({
        "ui": {
            "analysis-engine-command": format!(r"\\srv\Users\katago.exe analysis -override-config passw\u006frd={MARKER}"),
            "analysis-engine-command-customized": true,
            "engine-pk-black-commands": engine,
            "engine-pk-white-commands": engine,
        },
        "leelaz": { "engine-settings-list": [
            { "id": "hidden-1", "name": "Hidden", "command": engine, "isDefault": false },
        ] },
    });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let analysis_before = wb.config().analysis_engine.clone();
    let p = preview(&mut wb, &java);
    assert!(!serde_json::to_string(&p).unwrap().contains(MARKER));
    assert!(p.engines[0].credential);
    let report = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert!(!serde_json::to_string(&report).unwrap().contains(MARKER));
    for key in ["ui.analysis-engine-command", "ui.analysis-engine-command-customized"] {
        let it = item(&report.items, key);
        assert_eq!((it.status, it.reason), (ImportStatus::NotMigrated, Some(ImportReason::Credential)), "{key}");
    }
    for key in ["ui.engine-pk-black-commands", "ui.engine-pk-white-commands"] {
        let it = item(&report.items, key);
        assert_eq!((it.status, it.reason), (ImportStatus::NotMigrated, Some(ImportReason::CredentialNotConfirmed)), "{key}");
    }
    let c = wb.config();
    assert_eq!(c.analysis_engine.command, analysis_before.command);
    assert_eq!((c.matches.first.commands.as_str(), c.matches.second.commands.as_str()), ("", ""));
    assert!(!std::fs::read_to_string(storage(&product).config_file).unwrap().contains(MARKER));
}

#[test]
fn a_board_size_this_product_does_not_open_is_reported_and_left_alone() {
    // Java's 综合设置 saves 53 (ConfigDialog2 only corrects values below 2).
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = json!({ "ui": { "other-size-width": 53, "other-size-height": 13 } });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let before = wb.config().edit.other_size_width;
    let p = preview(&mut wb, &java);
    let report = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    for items in [&p.items, &report.items] {
        let width = item(items, "ui.other-size-width");
        assert_eq!((width.status, width.reason), (ImportStatus::Incompatible, Some(ImportReason::InvalidValue)));
        assert_eq!(item(items, "ui.other-size-height").status, ImportStatus::Imported);
    }
    assert_eq!(wb.config().edit.other_size_width, before);
    assert_eq!(wb.config().edit.other_size_height, 13);
}

#[test]
fn java_migration_markers_are_reported_once_as_java_state() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = json!({ "ui": {
        "show-blunder-bar": true,
        "migrated-hide-blunder-bar-default-v1": true,
        "migrated-windows-portable-user-state-v2": true,
    } });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    let report = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    for items in [&p.items, &report.items] {
        for key in ["ui.migrated-hide-blunder-bar-default-v1", "ui.migrated-windows-portable-user-state-v2"] {
            let rows: Vec<_> = items.iter().filter(|i| i.key == key).map(|i| (i.status, i.reason)).collect();
            assert_eq!(rows, [(ImportStatus::NotMigrated, Some(ImportReason::JavaState))], "{key}");
        }
    }
    // The marker still decides how the blunder bar comes over.
    assert!(wb.config().display.blunder_bar);
}

#[test]
fn an_unchecked_auto_replay_box_turns_the_setting_off_unless_java_starts_it_anyway() {
    // Java saves -1 for the unchecked 自动播放分支 box (Config.java:3395-3396); an explicit
    // `ui.auto-replay-branch` still starts it (Lizzie.java:488).
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let toolbar = vec![json!(-1); 51];
    std::fs::write(java.join("persist"), json!({"ui-persist": {"toolbar-parameter": toolbar}}).to_string()).unwrap();
    for (ui, expected) in [(json!({}), false), (json!({"auto-replay-branch": true}), true)] {
        std::fs::write(java.join("config.txt"), json!({ "ui": ui }).to_string()).unwrap();
        let product = tmp.path().join(format!("product-{expected}"));
        let mut wb = workbench(&product, Recorder::default());
        let mut display = wb.config().display.clone();
        display.auto_replay_branch = !expected;
        wb.set_display_settings(display).unwrap();
        let p = preview(&mut wb, &java);
        let report = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        for items in [&p.items, &report.items] {
            let slot = item(items, "persist:ui-persist.toolbar-parameter[39]");
            assert_eq!((slot.status, slot.target), (ImportStatus::Imported, Some(ImportTarget::Suggestions)), "{ui}");
        }
        drop(wb);
        assert_eq!(workbench(&product, Recorder::default()).config().display.auto_replay_branch, expected, "{ui}");
    }
}

#[test]
fn startup_choices_of_left_out_engines_are_reported_as_left_out() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = json!({
        "ui": { "autoload-last": true, "last-engine": 1, "default-engine": 0 },
        "leelaz": { "engine-settings-list": [
            { "name": "Proxy", "command": "katago gtp --token TOKEN-SECRET", "isDefault": true },
            { "name": "Remote", "command": "katago gtp", "useJavaSSH": true, "ip": "h", "userName": "u", "password": "SSH-SECRET" },
        ] },
    });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert_eq!(item(&p.items, "ui.last-engine").status, ImportStatus::Imported);
    let report = wb.apply_java_import(p.id, &[], false, false, false, None).unwrap().unwrap();
    for key in ["ui.default-engine", "ui.last-engine"] {
        let choice = item(&report.items, key);
        assert_eq!(
            (choice.status, choice.reason),
            (ImportStatus::NotMigrated, Some(ImportReason::CredentialNotConfirmed)),
            "{key}"
        );
    }
    assert!(wb.config().engine.engines.is_empty() && wb.config().engine.last_engine.is_none());
}

/// `Utils.doEncrypt("p@ss w0rd/围棋")` as the fixed Java writes it (run against its
/// `Base64AesEncrypt`, trailing CRLF included).
const JAVA_ENCRYPTED: &str = "S2rB+6fIpljxobY0+9mBZ0zHZ66UlgIBYUIOewQf49Q=\r\n";

#[test]
fn remote_engines_and_their_passwords_come_over_only_when_confirmed() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = json!({
        "ui": { "analysis-engine-command": "katago analysis -model /remote/m.bin.gz -config /remote/a.cfg" },
        "leelaz": {
            "analyze-update-interval-centisecssh": 25,
            "analysis-engine-ssh-info": {
                "useJavaSSH": true, "ip": "10.0.0.9", "port": "2222", "userName": "go",
                "password": JAVA_ENCRYPTED, "useKeyGen": false, "keyGenPath": "",
            },
            "engine-settings-list": [
                { "name": "Password", "command": "/remote/katago gtp -model /remote/m.bin.gz", "useJavaSSH": true,
                  "ip": "10.0.0.1", "port": "x", "userName": "go", "password": JAVA_ENCRYPTED },
                { "name": "Key", "command": "katago gtp", "useJavaSSH": true, "ip": "10.0.0.2", "port": "22",
                  "userName": "go", "useKeyGen": true, "keyGenPath": "/nonexistent/id_ed25519", "password": JAVA_ENCRYPTED },
            ],
        },
    });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert!(!serde_json::to_string(&p).unwrap().contains("p@ss"));
    // Remote paths are the host's: not resolved or checked here. A key login needs no password,
    // but its key file must exist on this machine.
    assert!(p.engines[0].credential && p.engines[0].problems.is_empty());
    assert_eq!(p.engines[0].command, "/remote/katago gtp -model /remote/m.bin.gz");
    assert!(!p.engines[1].credential);
    assert!(matches!(&p.engines[1].problems[..], [EngineProblem::FileNotFound { path, .. }] if path == "/nonexistent/id_ed25519"));
    assert_eq!(p.analysis_ssh_credential.as_deref(), Some("go@10.0.0.9:2222"));

    // Only the confirmed passwords are handed to the credential store, decrypted like Java.
    assert!(wb.java_ssh_passwords(p.id, &[], false, false).is_empty());
    assert_eq!(
        wb.java_ssh_passwords(p.id, &[0, 1], true, false),
        [
            ("go@10.0.0.1:22".to_string(), "p@ss w0rd/围棋".to_string()),
            ("go@10.0.0.9:2222".to_string(), "p@ss w0rd/围棋".to_string()),
        ]
    );
    let report = wb.apply_java_import(p.id, &[0], false, false, false, None).unwrap().unwrap();
    assert_eq!(report.engines[0].status, ImportStatus::Imported);
    let c = wb.config();
    let ssh = c.engine.engines[0].ssh.as_ref().expect("remote engine");
    assert_eq!((ssh.host.as_str(), ssh.port.as_str(), ssh.user.as_str(), ssh.use_key), ("10.0.0.1", "x", "go", false));
    assert_eq!(c.engine.engines[0].command, "/remote/katago gtp -model /remote/m.bin.gz");
    assert!(c.analysis_engine.use_ssh && c.analysis_engine.ssh.account() == "go@10.0.0.9:2222");
    assert_eq!(c.analysis_engine.command, "katago analysis -model /remote/m.bin.gz -config /remote/a.cfg");
    assert_eq!(c.engine.analysis.interval_centisec_ssh, 25);
    let saved = std::fs::read_to_string(storage(&product).config_file).unwrap();
    assert!(!saved.contains("p@ss") && !saved.contains(JAVA_ENCRYPTED.trim()));
}

/// The Java 跑谱贡献 settings (`ContributeSettings`, `ContributeView`) with an account, a custom
/// command carrying a password and a 远程SSH password.
fn contribution_java(root: &Path) -> PathBuf {
    let java = root.join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = json!({
        "ui": {
            "contribute-engine-path": "/opt/katago",
            "contribute-config-path": "contribute.cfg",
            "contribute-user-name": "trainer",
            "contribute-password": "TRAIN-SECRET",
            "contribute-batch-games": "12",
            "contribute-show-estimate": true,
            "contribute-disable-rating-matches": true,
            "contribute-use-command": true,
            "contribute-command": "katago contribute -config c.cfg -override-config password=CMD-SECRET",
            "contribute-use-pure-command": false,
            "contribute-auto-save": true,
            "contribute-watch-auto-play": false,
            "contribute-watch-auto-play-interval": 3.5,
            "contribute-watch-skip-none-19": true,
            "contribute-always-top": false,
            "show-Contribute": false,
        },
        "leelaz": {
            "contribute-engine-ssh-info": {
                "useJavaSSH": true, "ip": "10.0.0.7", "port": "2200", "userName": "go",
                "password": JAVA_ENCRYPTED, "useKeyGen": false, "keyGenPath": "",
            },
        },
    });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    java
}

#[test]
fn contribution_settings_come_over_and_its_account_only_when_confirmed() {
    let tmp = tempfile::tempdir().unwrap();
    let java = contribution_java(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let shown = serde_json::to_string(&p).unwrap();
    for secret in ["trainer", "TRAIN-SECRET", "CMD-SECRET", "p@ss"] {
        assert!(!shown.contains(secret), "{secret} in the preview");
    }
    assert!(p.contribution_credential);
    for key in ["ui.contribute-user-name", "ui.contribute-password", "ui.contribute-command"] {
        let it = item(&p.items, key);
        assert!(it.credential && it.value.is_none(), "{key}");
    }
    assert_eq!(item(&p.items, "ui.contribute-batch-games").target, Some(ImportTarget::Contribution));

    // Not confirmed: the settings come over, the account, its password and the command do not.
    assert!(wb.java_contribution_credentials(p.id, false).is_none());
    assert!(wb.java_ssh_passwords(p.id, &[], false, false).is_empty());
    let report = wb.apply_java_import(p.id, &[], false, false, false, None).unwrap().unwrap();
    for key in ["ui.contribute-user-name", "ui.contribute-password", "ui.contribute-command"] {
        let it = item(&report.items, key);
        assert_eq!((it.status, it.reason), (ImportStatus::NotMigrated, Some(ImportReason::CredentialNotConfirmed)), "{key}");
    }
    let c = saved_config(&product).contribution;
    assert_eq!((c.engine_path.as_str(), c.config_path.as_str(), c.batch_games.as_str()), ("/opt/katago", "contribute.cfg", "12"));
    assert!(c.show_estimate && c.disable_rating_matches && c.use_command && c.auto_save && !c.show_menu);
    assert!(!c.watch.auto_play && c.watch.skip_non19 && !c.watch.always_top && c.watch.auto_play_interval == 3.5);
    assert!(c.remote && c.ssh.account() == "go@10.0.0.7:2200");
    assert_eq!((c.user_name.as_str(), c.command.as_str()), ("", ""));

    // Confirmed: the account, the command concealed as saved, and the passwords for the store.
    let tmp = tempfile::tempdir().unwrap();
    let java = contribution_java(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let credentials = wb.java_contribution_credentials(p.id, true).unwrap();
    assert_eq!((credentials.user_name.as_str(), credentials.password.as_str()), ("trainer", "TRAIN-SECRET"));
    assert_eq!(credentials.command.as_deref(), Some("katago contribute -config c.cfg -override-config password=CMD-SECRET"));
    assert_eq!(wb.java_ssh_passwords(p.id, &[], false, true), [("go@10.0.0.7:2200".to_string(), "p@ss w0rd/围棋".to_string())]);
    let report = wb.apply_java_import(p.id, &[], true, false, false, None).unwrap().unwrap();
    assert_eq!(item(&report.items, "ui.contribute-user-name").status, ImportStatus::Imported);
    let c = saved_config(&product).contribution;
    assert_eq!(c.user_name, "trainer");
    assert_eq!(c.command, "katago contribute -config c.cfg -override-config password=******");
    let saved = std::fs::read_to_string(storage(&product).config_file).unwrap();
    for secret in ["TRAIN-SECRET", "CMD-SECRET", "p@ss", JAVA_ENCRYPTED.trim()] {
        assert!(!saved.contains(secret), "{secret} saved");
    }
}

#[test]
fn java_keys_without_a_setting_say_why() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = json!({
        "ui": { "first-time-load": false, "use-factor": true, "always-gtp": "sometimes", "use-java-looks": true, "save-kata-estimate-status": true },
        "leelaz": { "engine-settings-list": [], "engine-command": "old-katago gtp" },
    });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let persist = json!({ "ui-persist": { "gtp-console-position": [1, 2, 3, 4] }, "first-time-factor": false });
    std::fs::write(java.join("persist"), persist.to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    let reason = |key: &str| (item(&p.items, key).status, item(&p.items, key).reason);
    // Java reads the older engine keys only without `engine-settings-list`.
    assert_eq!(reason("leelaz.engine-command"), (ImportStatus::NotMigrated, Some(ImportReason::Obsolete)));
    assert_eq!(reason("ui.use-factor"), (ImportStatus::NotMigrated, Some(ImportReason::Obsolete)));
    // Java still uses the Swing look; this product leaves it out by decision.
    assert_eq!(reason("ui.use-java-looks"), (ImportStatus::NotMigrated, Some(ImportReason::NotCarriedOver)));
    assert_eq!(reason("ui.save-kata-estimate-status"), (ImportStatus::NotMigrated, Some(ImportReason::NotCarriedOver)));
    assert_eq!(reason("ui.first-time-load"), (ImportStatus::NotMigrated, Some(ImportReason::JavaState)));
    assert_eq!(reason("persist:first-time-factor"), (ImportStatus::NotMigrated, Some(ImportReason::JavaState)));
    assert_eq!(
        reason("persist:ui-persist.gtp-console-position"),
        (ImportStatus::Incompatible, Some(ImportReason::WindowCoordinates))
    );
    // A value Java's optBoolean would not read is reported, not guessed.
    assert_eq!(reason("ui.always-gtp"), (ImportStatus::Incompatible, Some(ImportReason::InvalidValue)));
}

#[test]
fn keys_earlier_java_versions_wrote_are_no_longer_used() {
    // Java removed the Zen 形势判断 (04a3cc38), the auto setup's weight name (6846db3a) and
    // 搜索线程数's text (d25e1835) but keeps their keys in config.txt; it reads the thread
    // switches only to migrate them once (EngineThreadPolicy.migrateLegacyEntries).
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let removed = ["use-zen-estimate", "estimate-command", "load-estimate-engine", "estimate-area", "katago-auto-setup-weight-name", "txt-kata-engine-threads"];
    let mut ui: serde_json::Map<String, serde_json::Value> = removed.iter().map(|k| (k.to_string(), json!("x"))).collect();
    ui.insert("autoload-kata-engine-threads".into(), json!(true));
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    for migrated in [false, true] {
        ui.insert("engine-thread-policy-migrated".into(), json!(migrated));
        std::fs::write(java.join("config.txt"), json!({ "ui": ui }).to_string()).unwrap();
        let p = preview(&mut wb, &java);
        let reason = |key: &str| item(&p.items, key).reason;
        for key in removed {
            assert_eq!(reason(&format!("ui.{key}")), Some(ImportReason::Obsolete), "{key}");
        }
        let threads = if migrated { ImportReason::Obsolete } else { ImportReason::NotYetAvailable };
        assert_eq!(reason("ui.autoload-kata-engine-threads"), Some(threads), "migrated {migrated}");
    }
}

#[test]
fn the_import_writes_what_happened_to_each_setting_to_the_log() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    wb.take_logs();
    let report = wb.apply_java_import(p.id, &[], false, false, false, None).unwrap().unwrap();
    wb.log_java_import(&report);
    let logs: Vec<String> = wb.take_logs().into_iter().map(|l| l.text).collect();
    for i in &report.items {
        let line = format!("java import item {}: {:?}", i.key, i.status);
        assert!(logs.iter().any(|l| l.starts_with(&line)), "{line}");
    }
    for e in &report.engines {
        assert!(logs.iter().any(|l| l.starts_with(&format!("java import engine {} {}:", e.index + 1, e.name))), "{}", e.name);
    }
    for secret in SECRETS {
        assert!(logs.iter().all(|l| !l.contains(secret)), "{secret} logged");
    }
}

/// A Java work directory that remembered both 智子 credentials.
fn java_with_cloud_account(work: &Path) {
    std::fs::create_dir_all(work).unwrap();
    std::fs::write(work.join("config.txt"), json!({ "leelaz": { "remote-compute": {
        "provider": "zhizi", "zhizi-identifier": "user@example.invalid",
        "remember-zhizi-token": true, "remember-zhizi-password": true,
    } } }).to_string()).unwrap();
}

/// The adapter settles the credentials it copies after the settings are written and only then
/// has the report logged: each entry and the totals in the log are the report's.
#[test]
fn the_import_log_agrees_with_the_report_once_the_credentials_are_settled() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    java_with_cloud_account(&java);
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    wb.take_logs();
    let mut report = wb.apply_java_import(p.id, &[], false, false, false, None).unwrap().unwrap();
    let early: Vec<String> = wb.take_logs().into_iter().map(|l| l.text).collect();
    assert!(early.iter().all(|l| !l.starts_with("java import")), "nothing is logged before the settlement: {early:?}");
    // What the adapter's settlement does to the entry of a token its store kept.
    let token = report.items.iter_mut().find(|i| i.key == "credential:cloud-token").unwrap();
    assert_eq!(token.status, ImportStatus::NotMigrated);
    (token.status, token.reason, token.detail) = (ImportStatus::Imported, None, Some("system credential store".into()));
    wb.log_java_import(&report);
    let logs: Vec<String> = wb.take_logs().into_iter().map(|l| l.text).collect();
    let count = |status| report.items.iter().filter(|i| i.status == status).count();
    let totals = format!(
        ": {} imported, {} incompatible, {} not migrated;",
        count(ImportStatus::Imported), count(ImportStatus::Incompatible), count(ImportStatus::NotMigrated)
    );
    assert!(logs[0].starts_with("java import from ") && logs[0].contains(&totals), "{}", logs[0]);
    for i in &report.items {
        let said: Vec<&String> = logs.iter().filter(|l| l.starts_with(&format!("java import item {}:", i.key))).collect();
        assert_eq!(said.len(), 1, "{}", i.key);
        assert!(said[0].starts_with(&format!("java import item {}: {:?}", i.key, i.status)), "{}", said[0]);
    }
}

/// Windows: Java started with its work directory outside its portable package still finds the
/// package's older 智子 credential folders from where its program is. When Java remembered a
/// token or password and the preview's lookup did not find it, the preview of such a work
/// directory asks for the program folder; with it those folders are searched, after the system
/// folder.
#[test]
fn a_remembered_credential_not_found_outside_the_portable_package_asks_for_the_program_folder() {
    use lizzie_core::java_import::WindowsCredentialEnv;
    let tmp = tempfile::tempdir().unwrap();
    let package = tmp.path().join("LizzieYzy Next portable");
    let portable = package.join("secure-credentials");
    std::fs::create_dir_all(&portable).unwrap();
    std::fs::create_dir_all(package.join("app")).unwrap();
    std::fs::write(package.join(".lizzie-portable"), "").unwrap();
    let outside = tmp.path().join("elsewhere").join("work");
    java_with_cloud_account(&outside);
    let inside = package.join("user-data");
    java_with_cloud_account(&inside);
    let never = tmp.path().join("elsewhere").join("never signed in");
    std::fs::create_dir_all(&never).unwrap();
    std::fs::write(never.join("config.txt"), json!({ "leelaz": { "remote-compute": {
        "provider": "zhizi", "zhizi-identifier": "user@example.invalid",
    } } }).to_string()).unwrap();
    let env = WindowsCredentialEnv {
        app_data: tmp.path().join("Roaming").to_string_lossy().into_owned(),
        home: tmp.path().join("home").to_string_lossy().into_owned(),
        ..Default::default()
    };
    let system = tmp.path().join("Roaming").join("LizzieYzy Next").join("secure-credentials");
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    // The preview as the adapter makes it: on Windows its lookup found `found` (token, password)
    // and withdraws the rest; the other systems (`None`) look nothing up.
    let mut asks = |source: &JavaSource, found: Option<(bool, bool)>| {
        let mut candidate = java_import::read(source).unwrap();
        if let Some((token, password)) = found {
            if !token { candidate.set_cloud_credential_unavailable(false); }
            if !password { candidate.set_cloud_credential_unavailable(true); }
            candidate.note_windows_credential_folders();
        }
        wb.preview_java_import(candidate).program_dir_for_credentials
    };

    let alone = JavaSource::new(&outside, None);
    assert_eq!(java_import::windows_cloud_credential_dirs(&alone, &env), [system.clone()]);
    assert!(asks(&alone, Some((false, false))), "remembered, not found");
    assert!(asks(&alone, Some((true, false))), "one remembered kind not found");
    assert!(!asks(&alone, Some((true, true))), "found in the system folder");
    assert!(!asks(&JavaSource::new(&never, None), Some((false, false))), "Java remembered nothing");
    assert!(!asks(&alone, None), "only Windows keeps the credentials in folders");

    let with_program = JavaSource::new(&outside, Some(&package.join("app")));
    assert_eq!(java_import::windows_cloud_credential_dirs(&with_program, &env), [system.clone(), portable.clone()]);

    // Inside the package the folders are found from the work directory, as before.
    let packaged = JavaSource::new(&inside, None);
    assert_eq!(java_import::windows_cloud_credential_dirs(&packaged, &env), [system, portable]);
    assert!(!asks(&packaged, Some((false, false))));
}

#[test]
fn unreadable_java_files_are_diagnosed_without_changing_anything() {
    let tmp = tempfile::tempdir().unwrap();
    let empty = tmp.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(matches!(
        java_import::read(&JavaSource::new(&empty, None)),
        Err(ImportFailure::NoConfig { .. })
    ));

    let broken = tmp.path().join("broken");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join("config.txt"), "{\"ui\": {\"read-komi\": false,\n").unwrap();
    match java_import::read(&JavaSource::new(&broken.join("config.txt"), None)) {
        Err(ImportFailure::Invalid { detail, .. }) => assert!(detail.contains("line 2"), "{detail}"),
        other => panic!("{other:?}"),
    }

    // A broken `persist` only loses its own settings; a BOM is accepted like Java.
    std::fs::write(broken.join("config.txt"), "\u{feff}{\"ui\": {\"read-komi\": false}}").unwrap();
    std::fs::write(broken.join("persist"), "not json").unwrap();
    let c = java_import::read(&JavaSource::new(&broken, None)).unwrap();
    assert_eq!(c.mapped.read_komi, Some(false));
    let persist = c.items.iter().find(|i| i.key == "persist:").unwrap();
    assert_eq!(
        (persist.status, persist.reason),
        (ImportStatus::Incompatible, Some(ImportReason::Unreadable))
    );
}

#[test]
fn engines_from_an_old_java_profile_are_read_like_java() {
    // Before `engine-settings-list`, Java kept parallel lists (`Utils.getEngineDataOld`).
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("old");
    std::fs::create_dir_all(&java).unwrap();
    let config = json!({
        "ui": { "default-engine": 1, "autoload-default": true },
        "leelaz": {
            "engine-command": "first gtp",
            "engine-command-list": ["second gtp", ""],
            "engine-name-list": ["A", "B"],
            "engine-komi-list": [7.5, 0.5],
        },
    });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let c = java_import::read(&JavaSource::new(&java, None)).unwrap();
    let engines: Vec<_> = c.mapped.engines.unwrap().into_iter().map(|m| m.profile).collect();
    assert_eq!(engines.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["A", "B"]);
    // Java's single komi number: the default 7.5 follows the rules, any other stays fixed.
    assert_eq!(
        (engines[0].komi, engines[1].komi, engines[1].is_default, engines[0].is_default),
        (EngineKomi::FollowRules, EngineKomi::Fixed(0.5), true, false)
    );
    assert_eq!(c.mapped.startup, Some(EngineStartup::Default));
    assert!(
        c.items.iter().all(|i| i.status != ImportStatus::NotMigrated),
        "{:?}",
        c.items
    );
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap());
    let program = java.join("new program");
    std::fs::write(&program, b"offline").unwrap();
    let p = repair(&mut wb, p.id, lizzie_core::api::JavaEngineRepair::File {
        index: 1, reference: 0, path: program.display().to_string(), only: true,
    });
    assert_eq!(p.rows[0].command, "first gtp");
    assert_eq!(p.rows[1].command, format!(r#""{}" gtp"#, program.display()));
}

#[test]
fn the_first_use_guide_finds_the_java_folders_and_importing_keeps_its_progress() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    wb.set_java_import_locations(vec![tmp.path().join("missing"), java.clone(), java.clone()]);
    assert_eq!(
        wb.view(false).java_import,
        JavaImportView { candidates: vec![java.to_string_lossy().into_owned()], guide: None, rules_imported: None, copy: None }
    );
    assert_eq!(wb.view(false).settings.onboarding, Onboarding::InProgress { step: OnboardingStep::Welcome, import: None });
    // 开始's 下一步 with 从 LizzieYzy Next 导入 writes the settings file with the guide's progress.
    let at_import = Onboarding::InProgress { step: OnboardingStep::Import, import: Some(OnboardingSource::Full) };
    assert!(wb.set_onboarding(at_import).unwrap());
    // The settings written so far are the guide's own: the import replaces none of the user's.
    let p = preview(&mut wb, &java);
    assert!(!p.replaces.contains(&ImportTarget::ReadKomi), "{:?}", p.replaces);
    let report = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert!(!report.items.is_empty());
    assert!(!wb.config().record.read_komi, "the Java settings came over");
    let after_import = Onboarding::InProgress { step: OnboardingStep::Engine, import: Some(OnboardingSource::Full) };
    assert_eq!(wb.config().onboarding, after_import, "the successful import advances the guide with the settings");
    drop(wb);
    let mut wb = workbench(&product, Recorder::default());
    assert_eq!(wb.view(false).settings.onboarding, after_import, "the next start skips the committed import");
    // 开始使用, 跳过 or the close box end it: the next start opens no guide.
    assert!(wb.set_onboarding(Onboarding::Completed).unwrap());
    assert_eq!(workbench(&product, Recorder::default()).view(false).settings.onboarding, Onboarding::Completed);
}

#[test]
fn the_guide_resumes_after_an_engine_append_only_when_the_batch_was_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let source = JavaSource::new(&java_dir(tmp.path()), None);
    let read = || java_import::read_engines(&source).unwrap();
    let product = tmp.path().join("product");
    let recorder = Recorder::default();
    let mut wb = workbench(&product, recorder.clone());
    wb.save_engine_settings(vec![EngineProfile::default()], EngineStartup::Default).unwrap();
    let choice = Some(OnboardingSource::Engines);
    let at_import = Onboarding::InProgress { step: OnboardingStep::Import, import: choice };
    wb.set_onboarding(at_import).unwrap();
    let p = wb.preview_java_engines(read());
    let failed = without_settings_file(&product, || wb.apply_java_engines(p.id, &additions(&[0]), false, None, read()));
    assert!(failed.is_err());
    assert_eq!(wb.config().onboarding, at_import);
    let rows = wb.apply_java_engines(p.id, &additions(&[0]), false, None, read()).unwrap().unwrap();
    drop(wb);
    let mut wb = workbench(&product, recorder.clone());
    wb.start_engines_outside_guide();
    let view = wb.view(false);
    assert_eq!(view.settings.onboarding, Onboarding::InProgress { step: OnboardingStep::Engine, import: choice });
    assert_eq!(view.settings.engine.default_index, Some(1));
    assert_eq!(view.settings.engine.engines.len(), 2);
    let markers = view.java_import.guide.unwrap();
    assert_eq!(markers.engine_ids, [rows[0].added_id.clone().unwrap()]);
    assert!(!markers.rules && !markers.graph && !markers.perspective);
    assert!(view.settings.read_komi);
    assert!(recorder.0.lock().unwrap().is_empty());
    assert!(wb.set_onboarding(Onboarding::Completed).unwrap());
    assert!(!wb.set_onboarding(Onboarding::Completed).unwrap());
    assert_eq!(recorder.0.lock().unwrap().len(), 1);
    assert!(workbench(&product, recorder).view(false).java_import.guide.is_none());
}

/// A first-use import finds this product's workbench state still at its defaults: nothing the user
/// arranged, so the Java panel sizes, 自动落子, custom layouts and engine match come over without
/// a replacement to confirm.
#[test]
fn a_first_use_import_replaces_no_workbench_state_still_at_its_defaults() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let layout = json!({ "show-subboard": true, "show-winrate-graph": true, "show-comment": true, "show-list-pane": true, "board-position-proportion": 4 });
    let ui = json!({ "custom-layout-1": layout, "engine-pk-black-name": "First", "engine-pk-white-name": "Second" });
    std::fs::write(java.join("config.txt"), json!({ "ui": ui }).to_string()).unwrap();
    let mut toolbar = vec![json!(-1); 51];
    for (index, value) in [1, 1, 1, 6, 1, 300, 1, 100].into_iter().enumerate() {
        toolbar[9 + index] = json!(value);
    }
    let persist = json!({ "ui-persist": { "board-postion-propotion": 2, "toolbar-parameter": toolbar } });
    std::fs::write(java.join("persist"), persist.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    assert!(wb.set_onboarding(Onboarding::InProgress { step: OnboardingStep::Import, import: Some(OnboardingSource::Full) }).unwrap());
    let p = preview(&mut wb, &java);
    for target in [ImportTarget::PanelSizes, ImportTarget::AutoPlay, ImportTarget::WorkbenchPanels, ImportTarget::EngineMatch] {
        assert!(p.items.iter().any(|i| i.status == ImportStatus::Imported && i.target == Some(target)), "{target:?} comes over");
    }
    assert!(p.replaces.is_empty(), "{:?}", p.replaces);
    wb.apply_java_import(p.id, &[], false, false, false, None).unwrap().unwrap();
    assert_eq!(wb.config().layouts.current().sizes.board_position_proportion, 2);
    assert_eq!(&*wb.config().matches.first.name, "First");
}

/// While the first-use guide is in progress no engine starts: not after its import, not at a
/// program start (a language restart, a quit midway); its end (开始使用, 跳过, the close box)
/// starts the startup engine once.
#[test]
fn the_guides_import_starts_no_engine_and_its_end_starts_the_startup_engine_once() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let recorder = Recorder::default();
    let mut wb = workbench(&product, recorder.clone());
    wb.set_onboarding(Onboarding::InProgress { step: OnboardingStep::Import, import: Some(OnboardingSource::Full) }).unwrap();
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert!(!wb.config().engine.engines.is_empty(), "the engines came over");
    assert!(recorder.0.lock().unwrap().is_empty(), "the guide's import starts no engine");
    wb.set_onboarding(Onboarding::InProgress { step: OnboardingStep::Rules, import: Some(OnboardingSource::Full) }).unwrap();
    drop(wb);

    // Started again midway: still none.
    let mut wb = workbench(&product, recorder.clone());
    wb.start_engines_outside_guide();
    assert!(recorder.0.lock().unwrap().is_empty(), "a start with the guide in progress starts no engine");
    wb.set_onboarding(Onboarding::InProgress { step: OnboardingStep::Done, import: Some(OnboardingSource::Full) }).unwrap();
    assert!(recorder.0.lock().unwrap().is_empty(), "moving on in the guide starts none");

    // 开始使用: the startup engine (Java's last engine) starts, once.
    assert!(wb.set_onboarding(Onboarding::Completed).unwrap());
    assert!(!wb.set_onboarding(Onboarding::Completed).unwrap());
    let launched = recorder.0.lock().unwrap().clone();
    assert_eq!(launched.len(), 1, "{launched:?}");
    assert_eq!(launched[0].program, java.join("engines/fake-katago").to_string_lossy());

    // With the guide finished, a program start starts it again as before.
    drop(wb);
    let mut wb = workbench(&product, recorder.clone());
    wb.start_engines_outside_guide();
    assert_eq!(recorder.0.lock().unwrap().len(), 2);
}

/// 帮助 > 从 LizzieYzy Next 导入设置 (the guide finished) starts the imported startup engine at
/// once, as before the guide.
#[test]
fn an_import_with_the_guide_finished_starts_the_startup_engine() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    let product = tmp.path().join("product");
    let recorder = Recorder::default();
    let mut wb = workbench(&product, recorder.clone());
    wb.set_onboarding(Onboarding::Completed).unwrap();
    assert!(recorder.0.lock().unwrap().is_empty(), "no engines yet");
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let launched = recorder.0.lock().unwrap().clone();
    assert_eq!(launched.len(), 1, "{launched:?}");
    assert_eq!(launched[0].program, java.join("engines/fake-katago").to_string_lossy());
}

fn guide_with_java_ui(product: &Path, ui: serde_json::Value) -> Workbench {
    let java = product.join("java");
    std::fs::create_dir(&java).unwrap();
    std::fs::write(java.join("config.txt"), json!({ "ui": ui }).to_string()).unwrap();
    let mut wb = workbench(product, Recorder::default());
    wb.set_onboarding(Onboarding::InProgress { step: OnboardingStep::Import, import: Some(OnboardingSource::Full) }).unwrap();
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    wb
}

#[test]
fn guide_curve_badges_require_a_curve_setting_and_follow_its_saved_choice() {
    for (ui, imported) in [
        (json!({ "show-winrate-graph-fill": true }), false),
        (json!({ "show-mouse-over-winrate-graph": false, "show-win-rate-line": [] }), false),
        (json!({ "show-win-rate-line": true }), true),
        (json!({ "show-score-lead-line": false }), true),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let mut wb = guide_with_java_ui(tmp.path(), ui.clone());
        assert_eq!(wb.view(false).java_import.guide.unwrap().graph, imported, "{ui}");
        drop(wb);
        assert_eq!(workbench(tmp.path(), Recorder::default()).view(false).java_import.guide.unwrap().graph, imported, "{ui}");
    }
    let tmp = tempfile::tempdir().unwrap();
    let mut wb = guide_with_java_ui(tmp.path(), json!({ "show-win-rate-line": true, "win-rate-always-black": true }));
    let mut display = wb.config().display.clone();
    display.winrate_graph_fill = !display.winrate_graph_fill;
    wb.set_display_settings(display.clone()).unwrap();
    assert!(wb.view(false).java_import.guide.unwrap().graph);
    display.winrate_line = false;
    wb.set_display_settings(display.clone()).unwrap();
    let markers = wb.view(false).java_import.guide.unwrap();
    assert!(!markers.graph && markers.perspective);
    display.winrate_always_black = false;
    wb.set_display_settings(display).unwrap();
    drop(wb);
    let saved = workbench(tmp.path(), Recorder::default()).view(false).java_import.guide.unwrap();
    assert!(!saved.graph && !saved.perspective);
}

#[test]
fn guide_rules_badge_survives_an_unchanged_choice_but_not_a_saved_edit() {
    let tmp = tempfile::tempdir().unwrap();
    let mut wb = guide_with_java_ui(tmp.path(), json!({
        "auto-load-kata-rules": true, "kata-rules": "japanese", "rule-preset": "JAPANESE"
    }));
    // Saving the same preset may normalize a Java preset name to JSON.
    wb.save_startup_rules(Some("JAPANESE")).unwrap();
    drop(wb);
    let mut wb = workbench(tmp.path(), Recorder::default());
    assert!(wb.view(false).java_import.guide.unwrap().rules);
    assert!(without_settings_file(tmp.path(), || wb.save_startup_rules(Some("CHINESE_2027"))).is_err());
    assert!(wb.view(false).java_import.guide.unwrap().rules);
    wb.save_startup_rules(Some("CHINESE_2027")).unwrap();
    assert!(!wb.view(false).java_import.guide.unwrap().rules);
    drop(wb);
    let mut wb = workbench(tmp.path(), Recorder::default());
    assert_eq!(wb.config().engine.rule_set.as_deref(), Some("CHINESE_2027"));
    assert!(!wb.view(false).java_import.guide.unwrap().rules);
}

#[test]
fn guide_rule_choices_distinguish_missing_settings_from_an_explicit_off_switch() {
    for (ui, badge, configured) in [
        (json!({ "play-sound": false }), false, false),
        (json!({ "auto-load-kata-rules": false }), true, true),
        (json!({ "auto-load-kata-rules": false, "kata-rules": "" }), true, true),
        (json!({ "kata-rules": "japanese" }), false, true),
        (json!({ "auto-load-kata-rules": true, "kata-rules": "japanese" }), true, true),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let mut wb = guide_with_java_ui(tmp.path(), ui.clone());
        let markers = wb.view(false).java_import.guide.unwrap();
        assert_eq!((markers.rules, markers.rules_configured), (badge, configured), "{ui}");
        let was_off = !wb.config().engine.auto_load_kata_rules;
        wb.save_startup_rules(None).unwrap();
        drop(wb);
        let mut wb = workbench(tmp.path(), Recorder::default());
        let markers = wb.view(false).java_import.guide.unwrap();
        assert!(markers.rules_configured, "{ui}");
        assert_eq!(markers.rules, was_off && badge, "{ui}");
    }
}

/// The guide's 规则 keeps imported startup rules from its language's choice only when the import
/// brought them: either key counts, whatever its value (off and empty included).
#[test]
fn the_view_says_whether_the_applied_import_brought_the_startup_rules() {
    let tmp = tempfile::tempdir().unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    for (n, ui, brought) in [
        (0, json!({ "play-sound": false }), false),
        (1, json!({ "play-sound": false, "auto-load-kata-rules": false, "kata-rules": "" }), true),
        (2, json!({ "auto-load-kata-rules": false }), true),
        (3, json!({ "kata-rules": "japanese" }), true),
        (4, json!({ "read-komi": false }), false),
    ] {
        let java = tmp.path().join(format!("java-{n}"));
        std::fs::create_dir_all(&java).unwrap();
        std::fs::write(java.join("config.txt"), json!({ "ui": ui }).to_string()).unwrap();
        let p = preview(&mut wb, &java);
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(wb.view(false).java_import.rules_imported, Some(brought), "{ui}");
    }
}

#[test]
fn proxy_settings_java_would_reject_are_reported_and_not_taken_over() {
    let tmp = tempfile::tempdir().unwrap();
    let product = tmp.path().join("product");
    for (ui, valid) in [
        // `NetworkProxy.manualSettings`: manual needs a host and a port 1–65535.
        (
            json!({ "network-proxy-mode": "manual", "network-proxy-host": " ", "network-proxy-port": 8080 }),
            false,
        ),
        (
            json!({ "network-proxy-mode": "manual", "network-proxy-host": "proxy", "network-proxy-port": 70000 }),
            false,
        ),
        (json!({ "network-proxy-mode": "socks" }), false),
        // A missing mode is `direct`; system mode ignores the address fields.
        (json!({ "network-proxy-host": "proxy" }), true),
        (
            json!({ "network-proxy-mode": "system", "network-proxy-port": "8080" }),
            true,
        ),
    ] {
        let java = tmp.path().join("java");
        std::fs::create_dir_all(&java).unwrap();
        std::fs::write(java.join("config.txt"), json!({ "ui": ui.clone() }).to_string()).unwrap();
        let mut wb = workbench(&product, Recorder::default());
        // A proxy chosen in this product, which a rejected import must leave as it is.
        let kept = lizzie_core::settings::NetworkSettings {
            proxy_mode: ProxyMode::Manual,
            proxy_host: "kept.example".into(),
            proxy_port: 3128,
        };
        wb.set_resource_proxy(kept.clone()).unwrap();
        let p = preview(&mut wb, &java);
        let expected = if valid {
            ImportStatus::Imported
        } else {
            ImportStatus::Incompatible
        };
        // Every proxy key of the Java file is reported, each under 网络代理.
        for key in ui.as_object().unwrap().keys() {
            let reported = item(&p.items, &format!("ui.{key}"));
            assert_eq!((reported.status, reported.target), (expected, Some(ImportTarget::NetworkProxy)), "{ui}: {key}");
        }
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        let network = saved_config(&product).network;
        if valid {
            let mode = if ui.get("network-proxy-mode").is_some() {
                ProxyMode::System
            } else {
                ProxyMode::Direct
            };
            assert_eq!(network.proxy_mode, mode, "{ui}");
        } else {
            assert_eq!(network, kept, "{ui}: rejected values leave the setting as it was");
        }
    }
}

#[test]
fn board_display_settings_are_read_like_java_including_older_keys() {
    let tmp = tempfile::tempdir().unwrap();
    let product = tmp.path().join("product");
    let defaults = DisplaySettings::default();
    for (ui, expect) in [
        // `allow-move-number` wins over the older pair (`Config.java:1601-1605`).
        (
            json!({ "show-move-number": true, "only-last-move-number": 5, "allow-move-number": 3 }),
            DisplaySettings { move_numbers: 3, ..defaults.clone() },
        ),
        // Without it: shown with a positive count is the last n, otherwise all; hidden is none.
        (
            json!({ "show-move-number": true, "only-last-move-number": 5 }),
            DisplaySettings { move_numbers: 5, ..defaults.clone() },
        ),
        (
            json!({ "show-move-number": true, "only-last-move-number": 0 }),
            DisplaySettings { move_numbers: -1, ..defaults.clone() },
        ),
        (
            json!({ "show-move-number": false, "only-last-move-number": 5 }),
            DisplaySettings { move_numbers: 0, ..defaults.clone() },
        ),
        // `MoveRankEvaluationMode.fromConfig`: a named mode, else the older two flags.
        (
            json!({ "move-rank-evaluation-mode": "combined", "use-score-loss-in-move-rank": false }),
            DisplaySettings { move_rank_mode: MoveRankMode::Combined, ..defaults.clone() },
        ),
        (
            json!({ "use-score-loss-in-move-rank": false }),
            DisplaySettings { move_rank_mode: MoveRankMode::Winrate, ..defaults.clone() },
        ),
        // 小棋盘: the heat map wins over stones only; after-calculation heat is the visits one.
        (
            json!({ "show-heat": true, "show-heat-aftercalc": true, "subboard-raw": true }),
            DisplaySettings { sub_board: SubBoardMode::Visits, ..defaults.clone() },
        ),
        (
            json!({ "show-heat": true }),
            DisplaySettings { sub_board: SubBoardMode::Policy, ..defaults.clone() },
        ),
        (
            json!({ "subboard-raw": true }),
            DisplaySettings { sub_board: SubBoardMode::Raw, ..defaults.clone() },
        ),
        // 纯网络形势: the painter Java's drawing would use when several flags are on.
        (
            json!({ "show-pure-estimate-by-size": true, "show-pure-estimate-big-below": true }),
            DisplaySettings { pure_estimate: EstimateStyle::BySize, ..defaults.clone() },
        ),
        (
            json!({
                "show-pure-estimate-big-below": false,
                "show-pure-estimate-normal": true,
                "show-pure-estimate-not-on-live": true,
            }),
            DisplaySettings { pure_estimate: EstimateStyle::TransparentNotOnLive, ..defaults.clone() },
        ),
        (
            json!({ "show-pure-estimate-big-below": false, "show-pure-estimate-small": true }),
            DisplaySettings { pure_estimate: EstimateStyle::Small, ..defaults.clone() },
        ),
        (
            json!({
                "show-coordinates": false,
                "move-rank-mark-last-move": 0,
                "txt-move-rank-mark-last-move": 4,
                "disable-move-rank-in-origin": true,
                "suggestion-info-winrate": 3,
                "suggestion-info-playouts": 1,
                "suggestion-info-scorelead": 2,
                "replay-branch-interval-seconds": 0.4,
                "min-playouts-for-next-move": 50,
            }),
            DisplaySettings {
                coordinates: false,
                move_rank: 0,
                move_rank_custom: 4,
                disable_move_rank_in_origin: true,
                suggestion_info_order: [3, 1, 2],
                replay_interval_seconds: 0.4,
                next_move_min_playouts: 50,
                ..defaults.clone()
            },
        ),
    ] {
        let java = tmp.path().join("java");
        std::fs::create_dir_all(&java).unwrap();
        std::fs::write(java.join("config.txt"), json!({ "ui": ui.clone() }).to_string()).unwrap();
        std::fs::remove_dir_all(&product).ok();
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        for key in ui.as_object().unwrap().keys() {
            assert_eq!(item(&p.items, &format!("ui.{key}")).status, ImportStatus::Imported, "{ui}");
        }
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(saved_config(&product).display, expect, "{ui}");
    }
}

#[test]
fn board_display_values_java_would_not_use_are_reported_and_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let product = tmp.path().join("product");
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let ui = json!({
        "move-rank-mark-last-move": -2,
        "txt-move-rank-mark-last-move": 0,
        "suggestion-info-winrate": 4,
        "show-coordinates": "maybe",
        "show-heat": "yes",
        "allow-move-number": "x",
        "show-pure-estimate-normal": "x",
    });
    std::fs::write(java.join("config.txt"), json!({ "ui": ui.clone() }).to_string()).unwrap();
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for key in ui.as_object().unwrap().keys() {
        assert_eq!(item(&p.items, &format!("ui.{key}")).status, ImportStatus::Incompatible, "{key}");
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(saved_config(&product).display, DisplaySettings::default());
}

#[test]
fn remaining_java_display_keys_import_individually_and_persist() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    for (i, (section, key, value, field, expected)) in [
        ("ui", "use-i-in-coords-name", json!(true), "coordinateStyle", json!("WithI")),
        ("ui", "use-fox-style-coords", json!(true), "coordinateStyle", json!("Fox")),
        ("ui", "use-num-coords-from-top", json!(true), "coordinateStyle", json!("NumbersFromTop")),
        ("ui", "use-num-coords-from-bottom", json!(true), "coordinateStyle", json!("NumbersFromBottom")),
        ("ui", "show-blue-ring", json!(false), "blueRing", json!(false)),
        ("ui", "suggestion-color-ratio", json!(3), "suggestionColorRatio", json!(3)),
        ("ui", "white-suggestion-order-white", json!(true), "whiteSuggestionOrderWhite", json!(true)),
        ("leelaz", "show-nosugg-circle", json!(true), "noSuggCircle", json!(true)),
        ("ui", "show-pv-visits", json!(true), "pvVisits", json!("Off")),
        ("ui", "show-pv-visits-last-move", json!(true), "pvVisits", json!("LastMove")),
        ("ui", "show-pv-visits-all-move", json!(true), "pvVisits", json!("AllMoves")),
        ("ui", "pv-visits-limit", json!(-7), "pvVisitsLimit", json!(-7)),
        ("ui", "remove-dead-in-variation", json!(false), "removeDeadInVariation", json!(false)),
        ("ui", "auto-replay-branch", json!(true), "autoReplayBranch", json!(true)),
        ("ui", "auto-replay-display-entire-variations-first", json!(true), "entireVariationFirst", json!(true)),
        ("ui", "display-entire-variations-first-seconds", json!(1.25), "entireVariationFirstSeconds", json!(1.25)),
        ("ui", "continue-with-best-move", json!(true), "continueWithBestMove", json!(true)),
        ("ui", "directly-with-best-move", json!(true), "directlyWithBestMove", json!(true)),
        ("ui", "min-playouts-for-next-move", json!(i32::MIN), "nextMoveMinPlayouts", json!(i32::MIN)),
        ("ui", "show-win-rate-line", json!(false), "winrateLine", json!(false)),
        ("ui", "show-score-lead-line", json!(false), "scoreLeadLine", json!(false)),
        ("ui", "show-winrate-graph-fill", json!(false), "winrateGraphFill", json!(false)),
        ("ui", "show-mouse-over-winrate-graph", json!(false), "mouseOverWinrateGraph", json!(false)),
        ("ui", "initial-max-score-lead", json!(30.5), "initialMaxScoreLead", json!(30.5)),
        ("ui", "use-moves-ownership", json!(false), "useMovesOwnership", json!(false)),
        ("ui", "shortcut-kata-estimate", json!(true), "kataEstimateShortcut", json!(true)),
        ("ui", "show-katago-estimate-big-below", json!(true), "kataEstimateStyle", json!("BigBelow")),
        ("ui", "use-territory-in-score", json!(true), "territoryScoring", json!(true)),
        ("ui", "match-ai-moves", json!(5), "matchAiMoves", json!(5)),
        ("ui", "match-ai-percents-playouts", json!(12.5), "matchAiPercentsPlayouts", json!(12.5)),
        ("ui", "show-suggestions-frame", json!(true), "suggestionsFrame", json!(true)),
        ("ui", "suggestions-always-ontop", json!(true), "suggestionsOnTop", json!(true)),
        ("ui", "show-bestmoves-list", json!(false), "bestMovesList", json!(false)),
        ("ui", "show-bestmoves-graph", json!(true), "bestMovesGraph", json!(true)),
        ("ui", "anaframe-show-next", json!(false), "frameShowNext", json!(false)),
        ("ui", "anaframe-use-mousemove", json!(true), "frameMouseMove", json!(true)),
    ].into_iter().enumerate() {
        std::fs::write(java.join("config.txt"), json!({section: {key: value}}).to_string()).unwrap();
        let product = tmp.path().join(format!("product-{i}"));
        let mut wb = workbench(&product, Recorder::default());
        let preview = preview(&mut wb, &java);
        assert_eq!(item(&preview.items, &format!("{section}.{key}")).status, ImportStatus::Imported);
        wb.apply_java_import(preview.id, &[], false, false, true, None).unwrap().unwrap();
        let actual = serde_json::to_value(&saved_config(&product).display).unwrap();
        assert_eq!(actual[field], expected, "{key}");
        assert_eq!(workbench(&product, Recorder::default()).config().display, saved_config(&product).display);
    }
}

#[test]
fn java_display_flag_precedence_follows_the_board_consumers() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    for (i, (ui, field, expected)) in [
        (json!({"use-num-coords-from-top": true, "use-num-coords-from-bottom": true, "use-fox-style-coords": true, "use-i-in-coords-name": true}), "coordinateStyle", "NumbersFromTop"),
        (json!({"use-num-coords-from-bottom": true, "use-fox-style-coords": true, "use-i-in-coords-name": true}), "coordinateStyle", "NumbersFromTop"),
        (json!({"use-num-coords-from-bottom": true, "use-i-in-coords-name": true}), "coordinateStyle", "NumbersFromBottom"),
        (json!({"use-fox-style-coords": true, "use-i-in-coords-name": true}), "coordinateStyle", "Fox"),
        (json!({"show-pv-visits": false, "show-pv-visits-last-move": true, "show-pv-visits-all-move": true}), "pvVisits", "AllMoves"),
        (json!({"show-pv-visits": false, "show-pv-visits-last-move": true}), "pvVisits", "LastMove"),
        (json!({"show-pv-visits": true, "show-pv-visits-last-move": false, "show-pv-visits-all-move": false}), "pvVisits", "Off"),
    ].into_iter().enumerate() {
        std::fs::write(java.join("config.txt"), json!({"ui": ui}).to_string()).unwrap();
        let product = tmp.path().join(format!("product-{i}"));
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        assert!(p.items.iter().all(|item| item.status == ImportStatus::Imported));
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(serde_json::to_value(wb.config().display.clone()).unwrap()[field], json!(expected));
    }
}

#[test]
fn java_estimate_and_blunder_bar_flags_follow_java_loading() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    for (i, (ui, field, expected)) in [
        // Kata形势 squares as `drawEstimate` chooses them; the normal flag is never consulted.
        (json!({"show-katago-estimate-small": true, "show-katago-estimate-by-size": true, "show-katago-estimate-big-below": true}), "kataEstimateStyle", json!("BySize")),
        (json!({"show-katago-estimate-small": true, "show-katago-estimate-big-below": true}), "kataEstimateStyle", json!("BigBelow")),
        (json!({"show-katago-estimate-small": true, "show-katago-estimate-not-on-live": true}), "kataEstimateStyle", json!("Small")),
        (json!({"show-katago-estimate-small": false, "show-katago-estimate-not-on-live": true}), "kataEstimateStyle", json!("TransparentNotOnLive")),
        (json!({"show-katago-estimate-small": false, "show-katago-estimate-normal": false}), "kataEstimateStyle", json!("Transparent")),
        // Java hides the blunder bar once for a profile not yet migrated.
        (json!({"show-blunder-bar": true}), "blunderBar", json!(false)),
        (json!({"show-blunder-bar": true, "migrated-hide-blunder-bar-default-v1": true}), "blunderBar", json!(true)),
        (json!({"show-katago-estimate": true, "show-katago-estimate-onmainboard": false, "show-katago-estimate-onsubbord": true}), "kataEstimate", json!({"shown": true, "onMain": false, "onSub": true})),
    ].into_iter().enumerate() {
        std::fs::write(java.join("config.txt"), json!({"ui": ui}).to_string()).unwrap();
        let product = tmp.path().join(format!("product-{i}"));
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        // Java's migration marker itself is its own bookkeeping, reported as such.
        assert!(p.items.iter().all(|item| item.status == ImportStatus::Imported
            || (item.key == "ui.migrated-hide-blunder-bar-default-v1" && item.reason == Some(ImportReason::JavaState))), "{ui}");
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(serde_json::to_value(wb.config().display.clone()).unwrap()[field], expected, "{ui}");
    }
}

#[test]
fn imported_kata_estimate_applies_to_the_running_session() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    for (shown, main, sub, hidden) in [(true, true, false, false), (true, false, false, true), (false, true, true, false)] {
        let ui = json!({"show-katago-estimate": shown, "show-katago-estimate-onmainboard": main, "show-katago-estimate-onsubbord": sub});
        std::fs::write(java.join("config.txt"), json!({ "ui": ui }).to_string()).unwrap();
        let p = preview(&mut wb, &java);
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        let v = wb.view(false).kata_estimate;
        assert_eq!((v.state.shown, v.state.on_main, v.state.on_sub, v.hidden), (shown, main, sub, hidden), "{ui}");
    }
}

#[test]
fn the_java_layout_modes_import_numbers_and_names_and_unknown_values_use_default() {
    // `Config.readExtraMode`: numbers or names; anything unknown is 默认模式, here the built-in 默认.
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    for (value, status, format) in [
        (json!(2), ImportStatus::Imported, Format::DoubleEngine),
        (json!(3), ImportStatus::Imported, Format::Thinking),
        (json!("0"), ImportStatus::Imported, Format::Default),
        (json!("Four_Sub"), ImportStatus::Imported, Format::FourSub),
        (json!("Double_Engine"), ImportStatus::Imported, Format::DoubleEngine),
        (json!(7), ImportStatus::Imported, Format::Min),
        (json!(8), ImportStatus::Imported, Format::FloatBoard),
        (json!("Thinking"), ImportStatus::Imported, Format::Thinking),
        (json!("Min"), ImportStatus::Imported, Format::Min),
        (json!("Float_Board"), ImportStatus::Imported, Format::FloatBoard),
        (json!(99), ImportStatus::Imported, Format::Default),
    ] {
        std::fs::write(
            java.join("config.txt"),
            json!({ "ui": { "extra-mode": value } }).to_string(),
        )
        .unwrap();
        let p = preview(&mut wb, &java);
        assert_eq!(item(&p.items, "ui.extra-mode").status, status, "{value}");
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(wb.view(false).settings.layouts.current, LayoutId::BuiltIn(format), "{value}");
        assert_eq!(saved_config(&product).layouts.current, LayoutId::BuiltIn(format), "{value}");
    }
}

/// 棋盘坐标 (Java `ui.coordinate-size`, `ui.coordinate-bold`, read by Theme.coordinateSize /
/// coordinateBold) and the names' win rates (`ui.show-name-winrates`, NameWinrates.SHOWN_KEY). A
/// size the theme page does not offer, or a value Java cannot read, is reported and leaves the
/// setting as it was.
#[test]
fn coordinate_labels_and_name_winrates_import_and_unusable_values_are_left_out() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let ui = json!({ "coordinate-size": 140, "coordinate-bold": true, "show-name-winrates": true });
    std::fs::write(java.join("config.txt"), json!({ "ui": ui }).to_string()).unwrap();
    let p = preview(&mut wb, &java);
    for (key, target) in [("ui.coordinate-size", ImportTarget::Appearance), ("ui.coordinate-bold", ImportTarget::Appearance), ("ui.show-name-winrates", ImportTarget::NamesOnBoard)] {
        let it = item(&p.items, key);
        assert_eq!((it.status, it.target), (ImportStatus::Imported, Some(target)), "{key}");
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let check = |theme: &ThemeSettings, display: &DisplaySettings, what: &str| {
        assert_eq!((theme.coordinate_size, theme.coordinate_bold, display.name_winrates), (140, true, true), "{what}");
    };
    let v = wb.view(false).settings;
    check(&v.theme, &v.display, "view");
    let saved = saved_config(&product);
    check(&saved.appearance_defaults, &saved.display, "saved");

    for (key, value) in [
        ("coordinate-size", json!(150)),
        ("coordinate-size", json!(300)),
        ("coordinate-size", json!("large")),
        ("coordinate-bold", json!("yes")),
        ("coordinate-bold", json!(1)),
        ("show-name-winrates", json!("on")),
    ] {
        std::fs::write(java.join("config.txt"), json!({ "ui": { key: value } }).to_string()).unwrap();
        let p = preview(&mut wb, &java);
        let it = item(&p.items, &format!("ui.{key}"));
        assert_eq!((it.status, it.reason), (ImportStatus::Incompatible, Some(ImportReason::InvalidValue)), "{key} {value}");
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        let v = wb.view(false).settings;
        check(&v.theme, &v.display, &format!("{key} {value}"));
    }
    // Java's optInt reads a size written as text.
    std::fs::write(java.join("config.txt"), json!({ "ui": { "coordinate-size": "200" } }).to_string()).unwrap();
    let p = preview(&mut wb, &java);
    assert_eq!(item(&p.items, "ui.coordinate-size").status, ImportStatus::Imported);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(wb.view(false).settings.theme.coordinate_size, 200);
}

/// 黑白胜率大字's three keys (`BigWinrateSettings`): the style's enum name, 窗口置顶 and the whole
/// window's bounds of at least 120 × 60. Anything else is reported as a value Java would not use
/// and leaves this product's setting as it was.
#[test]
fn big_winrate_style_on_top_and_bounds_import_and_unusable_values_are_left_out() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let ui = json!({ "big-winrate-style": "LED", "big-winrate-on-top": true, "big-winrate-bounds": [-40, 30, 600, 300] });
    std::fs::write(java.join("config.txt"), json!({ "ui": ui }).to_string()).unwrap();
    let p = preview(&mut wb, &java);
    for key in ["ui.big-winrate-style", "ui.big-winrate-on-top", "ui.big-winrate-bounds"] {
        let it = item(&p.items, key);
        assert_eq!((it.status, it.target), (ImportStatus::Imported, Some(ImportTarget::BigWinrate)), "{key}");
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let imported = BigWinrateSettings { style: BigWinrateStyle::Led, on_top: true, bounds: Some([-40, 30, 600, 300]), frame: None };
    assert_eq!(wb.view(false).settings.big_winrate, imported);
    assert_eq!(saved_config(&product).big_winrate, imported);

    for (key, value) in [
        ("big-winrate-style", json!("NEON")),
        ("big-winrate-style", json!("led")),
        ("big-winrate-style", json!(1)),
        ("big-winrate-on-top", json!("yes")),
        ("big-winrate-bounds", json!([0, 0, 119, 300])),
        ("big-winrate-bounds", json!([0, 0, 600, 59])),
        ("big-winrate-bounds", json!([0, 0, 600])),
        ("big-winrate-bounds", json!("0,0,600,300")),
    ] {
        std::fs::write(java.join("config.txt"), json!({ "ui": { key: value } }).to_string()).unwrap();
        let p = preview(&mut wb, &java);
        let it = item(&p.items, &format!("ui.{key}"));
        assert_eq!((it.status, it.reason), (ImportStatus::Incompatible, Some(ImportReason::InvalidValue)), "{key} {value}");
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(wb.view(false).settings.big_winrate, imported, "{key} {value}");
    }
}

/// 棋力评估's phase boundaries (`StrengthDialogHost.PHASE_BOUNDS_KEY`): two integers leaving the
/// opening and the middle game at least ten moves, with a move after the middle game. Anything
/// else, also the largest integers, is reported and leaves the boundaries as they were.
#[test]
fn strength_phase_bounds_import_and_unusable_values_are_left_out() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    assert_eq!(wb.config().strength.phase_bounds, [60, 150]);
    std::fs::write(java.join("config.txt"), json!({ "ui": { "strength-phase-bounds": [80, 180] } }).to_string()).unwrap();
    let p = preview(&mut wb, &java);
    let it = item(&p.items, "ui.strength-phase-bounds");
    assert_eq!((it.status, it.target), (ImportStatus::Imported, Some(ImportTarget::StrengthPhaseBounds)));
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(wb.config().strength.phase_bounds, [80, 180]);
    assert_eq!(saved_config(&product).strength.phase_bounds, [80, 180]);

    for value in [
        json!([3, 12]),
        json!([80, 85]),
        json!([60.5, 150]),
        json!(["60", 150]),
        json!([150, 60]),
        json!([60, 60]),
        json!([60]),
        json!("60,150"),
        json!([4294967290_u32, u32::MAX]),
        json!([u32::MAX, u32::MAX]),
        json!([60, u32::MAX]),
        json!([60, 1001]),
        json!([1000, 1010]),
    ] {
        std::fs::write(java.join("config.txt"), json!({ "ui": { "strength-phase-bounds": value } }).to_string()).unwrap();
        let p = preview(&mut wb, &java);
        let it = item(&p.items, "ui.strength-phase-bounds");
        assert_eq!((it.status, it.reason), (ImportStatus::Incompatible, Some(ImportReason::InvalidValue)), "{value}");
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(saved_config(&product).strength.phase_bounds, [80, 180], "{value}");
    }

    // Exactly ten moves of middle game are enough, and it can end as late as move 1000.
    for value in [[60, 70], [990, 1000]] {
        std::fs::write(java.join("config.txt"), json!({ "ui": { "strength-phase-bounds": value } }).to_string()).unwrap();
        let p = preview(&mut wb, &java);
        assert_eq!(item(&p.items, "ui.strength-phase-bounds").status, ImportStatus::Imported, "{value:?}");
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(saved_config(&product).strength.phase_bounds, value);
    }
}

#[test]
fn new_java_display_keys_report_invalid_values_without_changing_defaults() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let ui = json!({
        "use-i-in-coords-name": "invalid", "use-fox-style-coords": "invalid",
        "use-num-coords-from-top": "invalid", "use-num-coords-from-bottom": "invalid",
        "show-blue-ring": "invalid", "suggestion-color-ratio": 4,
        "white-suggestion-order-white": "invalid", "show-pv-visits": "invalid",
        "show-pv-visits-last-move": "invalid", "show-pv-visits-all-move": "invalid",
        "pv-visits-limit": 2147483648_i64, "remove-dead-in-variation": "invalid",
        "auto-replay-branch": "invalid", "auto-replay-display-entire-variations-first": "invalid",
        "display-entire-variations-first-seconds": "invalid",
        "continue-with-best-move": "invalid", "directly-with-best-move": "invalid",
        "min-playouts-for-next-move": -2147483649_i64,
    });
    std::fs::write(java.join("config.txt"), json!({"ui": ui.clone(), "leelaz": {"show-nosugg-circle": "invalid"}}).to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for key in ui.as_object().unwrap().keys() {
        assert_eq!(item(&p.items, &format!("ui.{key}")).status, ImportStatus::Incompatible, "{key}");
    }
    assert_eq!(item(&p.items, "leelaz.show-nosugg-circle").status, ImportStatus::Incompatible);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(saved_config(&product).display, DisplaySettings::default());
}

#[test]
fn autoplay_intervals_import_from_java_persist_toolbar_slots() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), "{}").unwrap();
    for (i, (main, sub, valid)) in [(2, 350, true), (-1, -1, true), (0, -3, false)].into_iter().enumerate() {
        let mut toolbar = vec![json!(-1); 51];
        toolbar[40] = json!(main);
        toolbar[41] = json!(sub);
        std::fs::write(java.join("persist"), json!({"ui-persist": {"toolbar-parameter": toolbar}}).to_string()).unwrap();
        let product = tmp.path().join(format!("product-{i}"));
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        for index in [40, 41] {
            assert_eq!(item(&p.items, &format!("persist:ui-persist.toolbar-parameter[{index}]")).status,
                if valid { ImportStatus::Imported } else { ImportStatus::Incompatible });
        }
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(wb.config().display.autoplay_main_seconds, if valid { f64::from(main) } else { -1.0 });
        assert_eq!(wb.config().display.autoplay_sub_millis, if valid { sub } else { -1 });
    }
}

#[test]
fn an_analysis_command_without_its_customized_flag_is_judged_like_older_java() {
    // `AnalysisEngineCommandHelper.isAnalysisCommandCustomized`: without the flag, a command
    // other than the default one counts as the user's.
    const DEFAULT: &str = "katago analysis -model model.bin.gz -config analysis.cfg -quit-without-waiting";
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let own = "katago analysis -model mine.bin.gz -config a.cfg";
    for (i, (command, flag, customized)) in [
        (own, None, true),
        (DEFAULT, None, false),
        (
            "  katago  analysis -model model.bin.gz -config analysis.cfg -quit-without-waiting ",
            None,
            false,
        ),
        (own, Some(false), false),
        (DEFAULT, Some(true), true),
    ]
    .into_iter()
    .enumerate()
    {
        let mut ui = json!({ "analysis-engine-command": command });
        if let Some(flag) = flag {
            ui["analysis-engine-command-customized"] = json!(flag);
        }
        std::fs::write(java.join("config.txt"), json!({ "ui": ui }).to_string()).unwrap();
        let product = tmp.path().join(format!("product-{i}"));
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(
            wb.config().analysis_engine.command_customized,
            customized,
            "{command:?} {flag:?}"
        );
    }
}

#[test]
fn a_relative_lightweight_model_path_is_found_in_the_java_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    let model = java.join("quick-analysis-models/b10c384h6nbttflrs.bin.gz");
    std::fs::create_dir_all(model.parent().unwrap()).unwrap();
    std::fs::write(&model, b"model").unwrap();
    std::fs::write(
        java.join("config.txt"),
        json!({ "ui": { "katago-quick-analysis-model-path": "quick-analysis-models/b10c384h6nbttflrs.bin.gz" } })
            .to_string(),
    )
    .unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(
        wb.config().quick_model.path.as_deref().map(Path::new),
        Some(model.as_path())
    );
    assert_eq!(
        saved_config(&product).quick_model.path,
        wb.config().quick_model.path,
        "kept after a restart"
    );
    assert_eq!(std::fs::read(&model).unwrap(), b"model", "the Java file is untouched");
}

#[test]
fn the_move_range_of_flash_analysis_imports_like_java_reads_it() {
    // `Config.java:1855-1856`: `optInt`, so a numeric string counts and a word is unusable.
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(
        java.join("config.txt"),
        json!({ "ui": { "analysis-start-move": "30", "analysis-end-move": "end" } }).to_string(),
    )
    .unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert_eq!(item(&p.items, "ui.analysis-start-move").status, ImportStatus::Imported);
    assert_eq!(item(&p.items, "ui.analysis-end-move").status, ImportStatus::Incompatible);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let range = wb.config().flash_range;
    assert_eq!((range.start_move, range.end_move), (30, -1));
    assert_eq!(saved_config(&product).flash_range, range, "kept after a restart");
}

#[test]
fn region_depths_and_tracking_import_with_the_older_tracking_key_and_their_own_avoid_key() {
    // `Config.java:1879-1882` (Java reads the avoid custom depth from the allow key; its own key
    // is imported here), `migrateTrackingAnalysisConfig` and `loadTrackingPointAppearanceConfig`.
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(
        java.join("config.txt"),
        json!({ "ui": {
            "select-allow-moves": 1, "select-avoid-moves": 7,
            "select-allow-custom-moves": 3, "select-avoid-custom-moves": 9,
            "tracking-engine-max-visits": 800,
            "show-tracking-point-outline": false, "tracking-point-outline-opacity": 150,
        }})
        .to_string(),
    )
    .unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert_eq!(item(&p.items, "ui.select-avoid-custom-moves").status, ImportStatus::Imported);
    assert_eq!(item(&p.items, "ui.tracking-engine-max-visits").status, ImportStatus::Imported);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let region = wb.config().region;
    assert_eq!(
        (region.allow_moves, region.avoid_moves, region.allow_custom_moves, region.avoid_custom_moves),
        (1, 7, 3, 9)
    );
    let tracking = wb.config().tracking;
    assert_eq!((tracking.max_visits, tracking.show_outline, tracking.outline_opacity), (800, false, 100));
    assert_eq!(saved_config(&product).tracking, tracking, "kept after a restart");

    // The current key wins over the older one; 0 is the default.
    std::fs::write(
        java.join("config.txt"),
        json!({ "ui": { "tracking-engine-max-visits": 800, "tracking-analysis-max-visits": 0 } }).to_string(),
    )
    .unwrap();
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(wb.config().tracking.max_visits, 500);
}

#[test]
fn automatic_analysis_imports_conditions_and_toolbar_parameters_transactionally() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), json!({ "ui": {
        "analyze-all-branch": true,
        "auto-ana-diff-enable": true, "auto-ana-diff-black": false,
        "auto-ana-diff-white": true, "auto-ana-diff-use-win": false,
        "auto-ana-diff-use-score": true, "auto-ana-diff-win-threshold": "12.5",
        "auto-ana-diff-score-threshold": 4.5, "auto-ana-diff-time": 20,
        "auto-ana-diff-playouts": 5000, "auto-ana-diff-first-playouts": 2000,
        "exit-auto-analyze-by-pause": false, "exit-auto-analyze-tip": false
    }}).to_string()).unwrap();
    let mut toolbar = vec![json!(-1); 51];
    for (index, value) in [(0, 15), (1, 80), (2, 1), (3, 4), (4, 1), (5, 1), (6, 300), (7, 1), (8, 200)] {
        toolbar[index] = json!(value);
    }
    toolbar[47] = json!(false); toolbar[48] = json!(true);
    std::fs::write(java.join("persist"), json!({"ui-persist": {"toolbar-parameter": toolbar}}).to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let before = wb.config().auto_analysis.clone();
    let p = preview(&mut wb, &java);
    assert_eq!(wb.config().auto_analysis, before, "preview writes nothing");
    for key in ["ui.analyze-all-branch", "ui.auto-ana-diff-time", "ui.auto-ana-diff-win-threshold", "ui.exit-auto-analyze-tip", "persist:ui-persist.toolbar-parameter[0]", "persist:ui-persist.toolbar-parameter[48]"] {
        let row = item(&p.items, key);
        assert_eq!(row.status, ImportStatus::Imported, "{key}");
        assert_eq!(row.target, Some(ImportTarget::AutoAnalysis));
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = &wb.config().auto_analysis;
    assert_eq!((s.start_move, s.end_move, s.time_seconds, s.visits, s.first_visits), (15, 80, 4, 300, 200));
    assert!(s.time_enabled && s.visits_enabled && s.first_visits_enabled && s.auto_save);
    assert!(!s.black && s.white && s.all_branches && s.diff_enable);
    assert!(!s.diff_black && s.diff_white && !s.diff_use_win && s.diff_use_score);
    assert_eq!((s.diff_win_threshold, s.diff_score_threshold, s.diff_time, s.diff_visits, s.diff_first_visits), (12.5, 4.5, 20, 5000, 2000));
    assert!(!s.exit_by_pause && !s.exit_tip);
    assert_eq!(&saved_config(&product).auto_analysis, s, "persisted on import");
}

#[test]
fn toolbar_sentinels_keep_javas_control_defaults() {
    // BottomToolbar.java:2385-2412: start replaces "1" only when >= 0; end, time and visits
    // replace their fields only when > 0; the condition boxes are only ever switched on.
    struct Case { slots: [i64; 9], start: i32, end: i32, time: (bool, i32), visits: (bool, i32), first: (bool, i32), save: bool }
    let cases = [
        Case { slots: [-1, -1, 1, -1, -1, -1, -1, -1, -1], start: 1, end: -1, time: (true, 2), visits: (false, -1), first: (false, -1), save: false },
        Case { slots: [0, 0, 0, 0, 0, 0, 0, 0, 0], start: 0, end: -1, time: (true, 2), visits: (false, -1), first: (false, -1), save: false },
        Case { slots: [7, 90, -1, 5, 1, 1, 400, -1, 50], start: 7, end: 90, time: (true, 5), visits: (true, 400), first: (false, 50), save: true },
    ];
    for (i, c) in cases.iter().enumerate() {
        let tmp = tempfile::tempdir().unwrap();
        let java = tmp.path().join("java");
        std::fs::create_dir_all(&java).unwrap();
        std::fs::write(java.join("config.txt"), json!({ "ui": {} }).to_string()).unwrap();
        let mut toolbar = vec![json!(-1); 51];
        for (index, value) in c.slots.iter().enumerate() { toolbar[index] = json!(value); }
        toolbar[47] = json!(true); toolbar[48] = json!(true);
        std::fs::write(java.join("persist"), json!({"ui-persist": {"toolbar-parameter": toolbar}}).to_string()).unwrap();
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        let s = wb.config().auto_analysis.clone();
        assert_eq!((s.start_move, s.end_move), (c.start, c.end), "case {i}");
        assert_eq!(((s.time_enabled, s.time_seconds), (s.visits_enabled, s.visits), (s.first_visits_enabled, s.first_visits)), (c.time, c.visits, c.first), "case {i}");
        assert_eq!(s.auto_save, c.save, "case {i}");
        // The restored conditions are enough to start; only the missing engine refuses it.
        assert_eq!(wb.start_auto_analysis(s).unwrap(), Err("AutoAnalyze.engineUnavailable"), "case {i}");
    }
}

#[test]
fn whole_game_visits_imports_with_java_from_stored_validation() {
    for (stored, expected) in [(3000, 3000), (499, 1000), (-1, 1000), (1_000_001, 1000)] {
        let tmp = tempfile::tempdir().unwrap();
        let java = tmp.path().join("java");
        std::fs::create_dir_all(&java).unwrap();
        std::fs::write(java.join("config.txt"), json!({"ui":{"whole-game-analysis-deep-visits":stored}}).to_string()).unwrap();
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        let row = item(&p.items, "ui.whole-game-analysis-deep-visits");
        assert_eq!(row.status, ImportStatus::Imported);
        assert_eq!(row.target, Some(lizzie_core::api::ImportTarget::WholeGameVisits));
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(wb.config().whole_game.deep_visits, expected);
        assert_eq!(saved_config(&product).whole_game.deep_visits, expected);
    }
}

#[test]
fn web_board_ports_and_viewer_limit_import_like_java_starts_with_them() {
    // WebBoardManager.start: top-level `web-board`, optInt with 9998 / 9999 / 20.
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let source = json!({"ui": {}, "web-board": {"http-port": "8080", "ws-port": 70000, "max-connections": 3}});
    std::fs::write(java.join("config.txt"), source.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for (key, status) in [
        ("web-board.http-port", ImportStatus::Imported),
        ("web-board.ws-port", ImportStatus::Incompatible),
        ("web-board.max-connections", ImportStatus::Imported),
    ] {
        let row = item(&p.items, key);
        assert_eq!((row.status, row.target), (status, Some(ImportTarget::WebBoard)), "{key}");
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let w = saved_config(&product).web_board;
    assert_eq!((w.http_port, w.ws_port, w.max_connections), (8080, 9999, 3));
}

#[test]
fn diagnostics_settings_import_by_value_and_unknown_names_are_invalid_alone() {
    // LoggingSettings.fromJson: top-level `logging`, wire names; fromWireName rejects others.
    use lizzie_core::diagnostics::{DiagnosticModule, TraceScope};
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let source = json!({"ui": {}, "logging": {
        "diagnostics-enabled": false,
        "diagnostic-modules": ["network-remote", "engine"],
        "preferred-full-trace-scopes": ["readboard-yike", "future-scope"],
    }});
    std::fs::write(java.join("config.txt"), source.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for (key, status) in [
        ("logging.diagnostics-enabled", ImportStatus::Imported),
        ("logging.diagnostic-modules", ImportStatus::Imported),
        ("logging.preferred-full-trace-scopes", ImportStatus::Incompatible),
    ] {
        let row = item(&p.items, key);
        assert_eq!((row.status, row.target), (status, Some(ImportTarget::Diagnostics)), "{key}");
    }
    assert_eq!(item(&p.items, "logging.preferred-full-trace-scopes").reason, Some(ImportReason::InvalidValue));
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let l = saved_config(&product).logging;
    assert!(!l.diagnostics_enabled);
    assert_eq!(l.diagnostic_modules, [DiagnosticModule::Engine, DiagnosticModule::NetworkRemote]);
    assert_eq!(l.preferred_full_trace_scopes, TraceScope::ALL);
    assert_eq!(wb.view(false).settings.logging, l);
}

#[test]
fn katago_parameter_keys_import_like_java_reads_them() {
    // Config.java:1999-2015: booleans by optBoolean, values as text (empty is no value).
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let source = json!({"ui": {
        "chk-kata-engine-wrn": true, "txt-kata-engine-wrn": "0.3",
        "autoload-kata-engine-pda": true, "auto-load-txt-kata-engine-pda": "-0.5",
        "autoload-kata-engine-wrn": false, "auto-load-txt-kata-engine-wrn": "",
        "show-pda-in-menu": false, "show-wrn-in-menu": "nope",
    }});
    std::fs::write(java.join("config.txt"), source.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for (key, status, target) in [
        ("ui.chk-kata-engine-wrn", ImportStatus::Imported, ImportTarget::KataWrn),
        ("ui.txt-kata-engine-wrn", ImportStatus::Imported, ImportTarget::KataWrn),
        ("ui.autoload-kata-engine-pda", ImportStatus::Imported, ImportTarget::KataParamAutoLoad),
        ("ui.auto-load-txt-kata-engine-pda", ImportStatus::Imported, ImportTarget::KataParamAutoLoad),
        ("ui.autoload-kata-engine-wrn", ImportStatus::Imported, ImportTarget::KataParamAutoLoad),
        ("ui.auto-load-txt-kata-engine-wrn", ImportStatus::Imported, ImportTarget::KataParamAutoLoad),
        ("ui.show-pda-in-menu", ImportStatus::Imported, ImportTarget::KataParamToolbar),
        ("ui.show-wrn-in-menu", ImportStatus::Incompatible, ImportTarget::KataParamToolbar),
    ] {
        let row = item(&p.items, key);
        assert_eq!((row.status, row.target), (status, Some(target)), "{key}");
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let k = saved_config(&product).engine.kata_params;
    assert_eq!((k.wrn_enabled, k.wrn), (true, Some(0.3)));
    assert_eq!((k.auto_load_pda, k.auto_load_pda_value), (true, Some(-0.5)));
    assert_eq!((k.auto_load_wrn, k.auto_load_wrn_value), (false, None));
    assert_eq!((k.show_pda, k.show_wrn), (false, true), "an unreadable flag keeps Java's default");
}

#[test]
fn leela_option_keys_import_like_java_reads_them() {
    // Config.java:881-895, 1983-1997: optBoolean flags (note `autoload-Lzsai-…`) and the values
    // as text, kept as they are.
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let source = json!({"ui": {
        "chk-lzsai-enginemem": true, "autoload-Lzsai-enginemem": true, "txt-lzsai-enginemem": "4096",
        "chk-lzsai-enginevisits": false, "autoload-Lzsai-enginevisits": true, "txt-lzsai-enginevisits": "800",
        "chk-lzsai-enginelagbuffer": true, "autoload-Lzsai-enginelagbuffer": false, "txt-lzsai-enginelagbuffer": "",
        "chk-lzsai-engineresign": "nope", "autoload-Lzsai-engineresign": true, "txt-lzsai-engineresign": "abc",
    }});
    std::fs::write(java.join("config.txt"), source.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for row in ["mem", "visits", "lagbuffer", "resign"] {
        for key in [format!("ui.chk-lzsai-engine{row}"), format!("ui.autoload-Lzsai-engine{row}"), format!("ui.txt-lzsai-engine{row}")] {
            let item = item(&p.items, &key);
            let status = if key == "ui.chk-lzsai-engineresign" { ImportStatus::Incompatible } else { ImportStatus::Imported };
            assert_eq!((item.status, item.target), (status, Some(ImportTarget::LeelaOptions)), "{key}");
        }
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let o = saved_config(&product).engine.leela_options;
    assert_eq!((o.memory.enabled, o.memory.auto_load, o.memory.value.as_str()), (true, true, "4096"));
    assert_eq!((o.visits.enabled, o.visits.auto_load, o.visits.value.as_str()), (false, true, "800"));
    assert_eq!((o.lagbuffer.enabled, o.lagbuffer.auto_load, o.lagbuffer.value.as_str()), (true, false, ""));
    assert_eq!((o.resign.enabled, o.resign.auto_load, o.resign.value.as_str()), (false, true, "abc"), "an unreadable flag keeps Java's default");
}

#[test]
fn custom_pda_import_restores_modes_and_reports_invalid_commands_without_storing_them() {
    use lizzie_core::engine::profile::CustomPdaMode;
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let source = json!({"ui": {
        "chk-dym-pda": true, "chk-static-pda": false, "chk-auto-pda": true,
        "dym-pda-cap": "0.75", "static-pda-cur": "-1.5", "auto-pda": "dympdacap 0.75"
    }});
    std::fs::write(java.join("config.txt"), source.to_string()).unwrap();
    let p = preview(&mut wb, &java);
    for key in ["chk-dym-pda", "chk-static-pda", "chk-auto-pda", "dym-pda-cap", "static-pda-cur", "auto-pda"] {
        let row = item(&p.items, &format!("ui.{key}"));
        assert_eq!((row.status, row.target), (ImportStatus::Imported, Some(ImportTarget::CustomPda)));
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    // The guide is finished: the imported settings are the user's own.
    wb.set_onboarding(Onboarding::Completed).unwrap();
    let saved = saved_config(&product).engine.custom_pda;
    assert_eq!(saved.mode, CustomPdaMode::Dynamic);
    assert_eq!((saved.dynamic_cap, saved.fixed_value, saved.auto_apply), (Some(0.75), Some(-1.5), true));
    let mut reopened = workbench(&product, Recorder::default());
    assert_eq!(reopened.config().engine.custom_pda, saved);

    // Invalid source values cannot destroy the already committed preference.
    std::fs::write(java.join("config.txt"), json!({"ui": {
        "dym-pda-cap": "NaN", "auto-pda": "pda 3\nquit"
    }}).to_string()).unwrap();
    let p = preview(&mut reopened, &java);
    for key in ["ui.dym-pda-cap", "ui.auto-pda"] {
        assert_eq!(item(&p.items, key).reason, Some(ImportReason::InvalidValue));
    }
    reopened.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(reopened.config().engine.custom_pda, saved);

    // A partial historical profile can recover the typed setting from its command.
    std::fs::write(java.join("config.txt"), json!({"ui": {"auto-pda": "pda -2"}}).to_string()).unwrap();
    let p = preview(&mut reopened, &java);
    assert!(p.replaces.contains(&ImportTarget::CustomPda));
    reopened.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(reopened.config().engine.custom_pda.mode, CustomPdaMode::Fixed);
    assert_eq!(reopened.config().engine.custom_pda.fixed_value, Some(-2.0));
    assert!(!serde_json::to_string(reopened.config()).unwrap().contains("pda -2"));
    // Disabled selection and a dormant zero coefficient are valid Java dialog state.
    std::fs::write(java.join("config.txt"), json!({"ui": {
        "chk-dym-pda": false, "chk-static-pda": false, "chk-auto-pda": false,
        "dym-pda-cap": "0", "static-pda-cur": "", "auto-pda": "pda 0"
    }}).to_string()).unwrap();
    let p = preview(&mut reopened, &java);
    assert_eq!(item(&p.items, "ui.dym-pda-cap").status, ImportStatus::Imported);
    reopened.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let saved = &reopened.config().engine.custom_pda;
    assert_eq!((saved.mode, saved.dynamic_cap, saved.fixed_value, saved.auto_apply),
        (CustomPdaMode::Disabled, Some(0.0), None, false));
}

#[test]
fn hawkeye_settings_import_like_java_reads_them() {
    // Config.java:1801-1827, 1891-1893, 1947-1956, 2021-2024; MoveListFrame.setFilterStatus.
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(
        java.join("config.txt"),
        json!({ "ui": {
            "show-badmoves-frame": true,
            "badmoves-always-ontop": true,
            "badmoves-always-on-top": false,
            "movelist-selected-indextop": 2,
            "movelist-selected-index": 7,
            "moveList-selected-branch": 1,
            "show-movelist-matchai": false,
            "show-winrate-matchai": true,
            "move-list-winrate-threshold": 5,
            "move-list-score-threshold": 2,
            "move-list-visits-threshold": 100,
            "movelist-top-curnode": true,
            "opening-end-move": 50,
            "middle-end-move": 150,
            "game-statistics-custom-start": 10,
            "game-statistics-custom-end": 200,
            "winrate-diff-range1": 4,
            "winrate-diff-range2": 12,
            "score-diff-range1": 3,
            "score-diff-range2": 6,
            "loss-panel-select-winrate": true,
            "move-list-filter-current": false,
            "match-ai-firstmove": 50,
            "match-ai-lastmove": 150
        } })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        java.join("persist"),
        json!({ "ui-persist": { "badmoves-list-position": [10, 20, 900, 600, 3, 40, 40, 40, 40, 40, 40, 40, 40, 40] } })
            .to_string(),
    )
    .unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for key in ["show-badmoves-frame", "badmoves-always-ontop", "moveList-selected-branch", "match-ai-firstmove"] {
        let it = item(&p.items, &format!("ui.{key}"));
        assert_eq!((it.status, it.target), (ImportStatus::Imported, Some(ImportTarget::Hawkeye)), "{key}");
    }
    // Java writes this key but never reads it.
    let unused = item(&p.items, "ui.badmoves-always-on-top");
    assert_eq!((unused.status, unused.reason), (ImportStatus::NotMigrated, Some(ImportReason::Obsolete)));
    let window = item(&p.items, "persist:ui-persist.badmoves-list-position");
    assert_eq!(
        (window.status, window.reason),
        (ImportStatus::Incompatible, Some(ImportReason::WindowCoordinates))
    );
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let h = wb.config().hawkeye.clone();
    assert!(h.show_frame && h.always_on_top && !h.show_list && h.show_graph && h.top_current_move && h.loss_winrate);
    assert_eq!((h.top_page, h.chart, h.branch), (2, 7, HawkeyeBranch::Current));
    assert_eq!((h.winrate_threshold, h.score_threshold, h.visits_threshold), (5, 2, 100));
    assert_eq!((h.opening_end_move, h.middle_end_move), (50, 150));
    assert_eq!((h.winrate_range1, h.winrate_range2, h.score_range1, h.score_range2), (4, 12, 3, 6));
    // 50..150 is the saved 中盘 range for these period ends.
    assert_eq!(h.period, HawkeyePeriod::Middle);
    assert_eq!(saved_config(&product).hawkeye, h, "kept after a restart");
}

#[test]
fn an_unmatched_hawkeye_range_selects_custom_with_javas_custom_moves() {
    // setFilterStatus picks 其他 for 29..90, then applies game-statistics-custom-start/end.
    for (custom, expected) in [(json!({}), (10, 200)), (json!({ "game-statistics-custom-start": 40, "game-statistics-custom-end": 120 }), (40, 120))] {
        let tmp = tempfile::tempdir().unwrap();
        let java = tmp.path().join("java");
        std::fs::create_dir_all(&java).unwrap();
        let mut ui = json!({ "match-ai-firstmove": 29, "match-ai-lastmove": 90, "movelist-selected-index": 9 });
        ui.as_object_mut().unwrap().extend(custom.as_object().unwrap().clone());
        std::fs::write(java.join("config.txt"), json!({ "ui": ui }).to_string()).unwrap();
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        assert_eq!(item(&p.items, "ui.movelist-selected-index").status, ImportStatus::Incompatible);
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        let h = &wb.config().hawkeye;
        assert_eq!((h.period, (h.custom_start, h.custom_end), h.chart), (HawkeyePeriod::Custom, expected, 0));
    }
}

/// Java's panel flags and shares go into the current layout (Java's 默认模式 here); the
/// window-wide flags stay window-wide.
#[test]
fn workbench_panels_and_persisted_shares_are_imported_and_consumed_after_restart() {
    use lizzie_core::settings::{BottomToolbar, PanelSizes};
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let source = json!({"ui": {
        "show-subboard": false, "show-winrate-graph": false, "large-winrate-graph": true,
        "show-comment": false, "show-variation-graph": false, "show-list-pane": false,
        "show-captured": false, "show-status": false, "large-subboard": true,
        "show-top-tool-bar": false, "show-double-menu": false, "mains-always-ontop": true,
        "show-title-wr": false, "hide-subboard-from-large-winrate": true
    }}).to_string();
    let persisted = json!({"ui-persist": {
        "leftover-left-share": 0.25, "board-postion-propotion": 2,
        "comment-height-share": 0.6, "variation-graph-share": 0.75,
        "main-window-other": [70, 1, 2, 3, 4]
    }}).to_string();
    std::fs::write(java.join("config.txt"), &source).unwrap();
    std::fs::write(java.join("persist"), &persisted).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    wb.set_bottom_toolbar(BottomToolbar::Hidden).unwrap();
    let p = preview(&mut wb, &java);
    for key in ["ui.show-subboard", "ui.show-title-wr", "ui.show-top-tool-bar",
        "persist:ui-persist.leftover-left-share", "persist:ui-persist.comment-height-share",
        "persist:ui-persist.variation-graph-share", "persist:ui-persist.board-postion-propotion",
        "persist:ui-persist.main-window-other[0]"] {
        assert_eq!(item(&p.items, key).status, ImportStatus::Imported, "{key}");
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    drop(wb);
    let s = workbench(&product, Recorder::default()).view(false).settings;
    assert_eq!(s.layouts.current, LayoutId::BuiltIn(Format::Default));
    let p = s.layouts.definition.panels;
    assert!(!p.sub_board && !p.winrate_graph && !p.comment);
    assert!(!p.variation_graph && !p.list && !p.captured);
    assert!(!p.status && !s.panels.show_top_toolbar && !s.panels.show_double_menu);
    assert!(p.large_winrate_graph && p.large_sub_board && s.panels.always_on_top);
    assert!(!s.panels.show_winrate_in_title && p.hide_sub_board_from_large_winrate);
    assert_eq!(s.layouts.definition.sizes, PanelSizes { leftover_left_share: Some(0.25), board_position_proportion: 2,
        comment_height_share: Some(0.6), variation_graph_share: Some(0.75) });
    // Java's 70 px 详细工具栏 arrives as the shown toolbar (LizzieFrame.java:974 does the same
    // outside the Chinese interface).
    assert_eq!(s.bottom_toolbar, BottomToolbar::Simple);
    assert_eq!(std::fs::read_to_string(java.join("config.txt")).unwrap(), source);
    assert_eq!(std::fs::read_to_string(java.join("persist")).unwrap(), persisted);
}

#[test]
fn imported_double_engine_comment_policy_and_invalid_layout_values_do_not_leak() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), json!({"ui": {
        "extra-mode": 2, "show-comment": true, "show-status": "not-a-bool"
    }}).to_string()).unwrap();
    std::fs::write(java.join("persist"), json!({"ui-persist": {
        "leftover-left-share": 1.5, "board-postion-propotion": -5,
        "comment-height-share": "invalid", "variation-graph-share": -0.2
    }}).to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert_eq!(item(&p.items, "ui.show-status").status, ImportStatus::Incompatible);
    assert_eq!(item(&p.items, "persist:ui-persist.comment-height-share").status, ImportStatus::Incompatible);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = wb.view(false).settings;
    let d = &s.layouts.definition;
    assert_eq!(d.format, Format::DoubleEngine);
    assert!(s.comment_panel_auto_hidden && !d.panels.comment && d.panels.status);
    assert_eq!(d.sizes.leftover_left_share, Some(1.0));
    assert_eq!(d.sizes.board_position_proportion, 0);
    assert_eq!(d.sizes.comment_height_share, None);
    assert_eq!(d.sizes.variation_graph_share, Some(0.0));
}

#[test]
fn appearance_import_applies_defaults_styles_fonts_and_owned_images() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(java.join("theme")).unwrap();
    std::fs::write(java.join("theme/selected.png"), include_bytes!("../../../ui/public/assets/board.png")).unwrap();
    let input = json!({"ui": {
        "theme":"default", "board-style":"chinese-classic", "is-apple-style":true,
        "use-morandi-colors":false, "custom-board-image":"selected.png",
        "custom-window-background-image":"missing.jpg", "font-name":"Board Font",
        "ui-font-name":"UI Font", "winrate-font-name":"Win Font", "frame-font-size":16,
        "glass-effect-level":0, "glass-blur-radius":-1, "liquid-blur-radius":8,
        "show-stone-highlight":false, "show-board-light-gradient":false, "show-hover-glow":false,
        "glass-corner-radius":1, "glass-panel-overlay-color":[1,2,3,100],
        "comment-font-size":21, "winrate-stroke-width":2.5, "use-pure-board":true,
        "pure-board-color":[100,110,120], "blunder-winrate-thresholds":[-10,100],
        "blunder-node-colors":[[100,0,0],[0,100,0]]
    }}).to_string();
    std::fs::write(java.join("config.txt"), &input).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert_eq!(item(&p.items,"ui.custom-board-image").status, ImportStatus::Imported);
    assert_eq!(item(&p.items,"ui.custom-window-background-image").status, ImportStatus::Incompatible);
    // 经典配色 keeps the default theme: Java uses it, this product leaves it out by decision.
    let morandi = item(&p.items,"ui.use-morandi-colors");
    assert_eq!((morandi.status, morandi.reason), (ImportStatus::NotMigrated, Some(ImportReason::NotCarriedOver)));
    assert!(!p.items.iter().any(|i| i.key.starts_with("file:theme")), "a theme/ folder without theme folders holds no theme");
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = wb.view(true).settings;
    assert_eq!(s.appearance.theme,"default");
    assert_eq!(s.appearance.board_style,lizzie_core::appearance::BoardStyle::ChineseClassic);
    // Apple style is 石墨, with the Morandi palette Java turns on beside it (莫兰迪).
    assert_eq!((s.appearance.mode, s.appearance.dark_interface, s.appearance.light_interface),
        (lizzie_core::appearance::AppearanceMode::Dark, lizzie_core::appearance::DarkInterface::Graphite, lizzie_core::appearance::LightInterface::Morandi));
    assert_eq!(s.appearance.frame_font_size,16); assert_eq!(s.active_frame_font_size,12);
    assert_eq!((&*s.theme.font_name,&*s.theme.ui_font_name,&*s.theme.winrate_font_name),("Board Font","UI Font","Win Font"));
    assert_eq!((s.theme.comment_font_size,s.theme.winrate_stroke_width),(21,2.5));
    assert_eq!(s.theme.blunder_winrate_thresholds,vec![-10.,100.]);
    assert!(s.theme.use_pure_board); assert_eq!(s.theme.pure_board_color,vec![100,110,120]);
    assert_eq!(s.appearance.glass_effect_level,0);
    assert_eq!((s.appearance.show_stone_highlight,s.appearance.show_board_light_gradient,s.appearance.show_hover_glow),(false,false,false));
    assert_eq!((s.theme.glass_blur_radius,s.theme.liquid_blur_radius,s.theme.glass_corner_radius),(0,8,4));
    assert_eq!(s.theme.glass_panel_overlay_color,vec![1,2,3,100]);
    assert_eq!(std::fs::read_to_string(java.join("config.txt")).unwrap(),input);
    std::fs::remove_file(java.join("theme/selected.png")).unwrap();
    let mut reopened = workbench(&product, Recorder::default());
    let v = reopened.view(true).settings;
    assert_eq!(v.active_frame_font_size,16);
    assert!(lizzie_core::appearance::images(reopened.storage(),&v.appearance,&v.theme).board.starts_with("data:image/png;"));
}

/// Java without Apple style shows its light interface: the import is 浅色, not 跟随系统, and leaves
/// the interface themes as they are.
#[test]
fn apple_style_off_imports_the_light_mode() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), json!({"ui": {"is-apple-style": false}}).to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let shown = wb.view(true).settings;
    let mut before = shown.appearance;
    before.mode = lizzie_core::appearance::AppearanceMode::Dark;
    wb.set_appearance_settings(before, shown.theme).unwrap();
    let p = preview(&mut wb, &java);
    assert_eq!(item(&p.items,"ui.is-apple-style").status, ImportStatus::Imported);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let a = wb.view(true).settings.appearance;
    assert_eq!((a.mode, a.light_interface, a.dark_interface),
        (lizzie_core::appearance::AppearanceMode::Light, lizzie_core::appearance::LightInterface::Modern, lizzie_core::appearance::DarkInterface::Wood));
}

/// A Java folder whose 默认 theme holds a font, a colour and a board picture of its own.
fn morandi_java(java: &Path, theme: Option<&str>, custom: bool) {
    std::fs::create_dir_all(java.join("theme")).unwrap();
    std::fs::write(java.join("theme/selected.png"), include_bytes!("../../../ui/public/assets/board.png")).unwrap();
    let mut ui = json!({"use-morandi-colors": true});
    if custom {
        ui["font-name"] = json!("Board Font"); ui["best-move-color"] = json!([1, 2, 3]); ui["board-image"] = json!("selected.png");
    }
    if let Some(theme) = theme { ui["theme"] = json!(theme); }
    std::fs::write(java.join("config.txt"), json!({"ui": ui}).to_string()).unwrap();
}

#[test]
fn morandi_colors_choose_java_soft_over_the_default_theme_and_keep_a_named_theme() {
    for (theme, chosen, custom) in [
        (Some("默认"), "java-soft", true), (Some("default"), "java-soft", true), (None, "java-soft", true),
        (Some("默认"), "java-soft", false), (Some("sabaki"), "sabaki", true),
    ] {
        let tmp = tempfile::tempdir().unwrap(); let java = tmp.path().join("java");
        morandi_java(&java, theme, custom);
        let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
        let p = preview(&mut wb, &java);
        let morandi = item(&p.items,"ui.use-morandi-colors");
        assert_eq!(morandi.target, Some(ImportTarget::Appearance), "{theme:?}");
        // The palette is 莫兰迪 over any theme.
        assert_eq!(morandi.status, ImportStatus::Imported, "{theme:?}");
        if theme.is_some() { assert_eq!(item(&p.items,"ui.theme").status, ImportStatus::Imported); }
        assert!(!p.replaces.contains(&ImportTarget::Themes) && p.replaced_themes.is_empty(), "{theme:?}");
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        let s = wb.view(true).settings;
        assert_eq!(s.appearance.theme, chosen, "{theme:?}");
        assert_eq!(s.appearance.light_interface, lizzie_core::appearance::LightInterface::Morandi, "{theme:?}");
        // The 默认 theme takes the values in every case.
        let default = wb.config().appearance_defaults.clone();
        if custom { assert_eq!((&*default.font_name, default.best_move_color.clone()), ("Board Font", vec![1, 2, 3])); }
        let soft_file = lizzie_core::appearance::themes_dir(wb.storage()).join("java-soft");
        if chosen == "java-soft" && custom {
            // java-soft holds them as saving it on the 主题外观 page writes them, picture included.
            let soft = lizzie_core::appearance::load_theme(wb.storage(), "java-soft", &Default::default());
            assert_eq!((&*soft.font_name, soft.best_move_color.clone()), ("Board Font", vec![1, 2, 3]), "{theme:?}");
            assert_eq!(soft.board_image, default.board_image);
            assert!(Path::new(&soft.board_image).is_file());
            assert_eq!((&*s.theme.font_name, s.theme.best_move_color.clone()), ("Board Font", vec![1, 2, 3]));
            assert!(lizzie_core::appearance::images(wb.storage(), &s.appearance, &s.theme).board.starts_with("data:image/png;"));
        } else {
            // Java's own values, or a named theme: java-soft keeps its bundled file.
            assert!(!soft_file.exists(), "{theme:?}");
        }
    }
}

#[test]
fn morandi_import_carries_the_default_themes_glass_values_into_java_soft() {
    // Only glass values differ from Java's defaults, then glass values with a font.
    for font in [None, Some("Board Font")] {
        let tmp = tempfile::tempdir().unwrap(); let java = tmp.path().join("java");
        std::fs::create_dir_all(&java).unwrap();
        let mut ui = json!({"use-morandi-colors": true, "glass-corner-radius": 20, "glass-blur-radius": 6});
        if let Some(font) = font { ui["font-name"] = json!(font); }
        std::fs::write(java.join("config.txt"), json!({"ui": ui}).to_string()).unwrap();
        let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
        let p = preview(&mut wb, &java);
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        let s = wb.view(true).settings;
        assert_eq!(s.appearance.theme, "java-soft", "{font:?}");
        assert_eq!((s.theme.glass_corner_radius, s.theme.glass_blur_radius), (20, 6), "{font:?}");
        let soft = lizzie_core::appearance::load_theme(wb.storage(), "java-soft", &Default::default());
        assert_eq!((soft.glass_corner_radius, soft.glass_blur_radius), (20, 6), "{font:?}");
        if let Some(font) = font { assert_eq!(soft.font_name, font); }
    }
}

#[test]
fn a_failed_morandi_import_leaves_no_java_soft_override() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    morandi_java(&java, Some("默认"), true);
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    wb.set_onboarding(Onboarding::Completed).unwrap();
    let config_dir = product.join("config");
    let before = snapshot(&config_dir);
    let p = preview(&mut wb, &java);
    // As a_failed_import_with_ui_pictures_leaves_no_new_theme_folders: saving the settings fails.
    std::fs::create_dir(config_dir.join("themes")).unwrap();
    let failed = without_settings_file(&product, || wb.apply_java_import(p.id, &[], false, false, true, None));
    assert!(failed.as_ref().is_err_and(|e| e.message.starts_with(&format!("{SETTINGS_SAVE_FAILED}\n"))), "{failed:?}");
    assert!(!config_dir.join("themes/java-soft").exists());
    std::fs::remove_dir(config_dir.join("themes")).unwrap();
    assert_eq!(snapshot(&config_dir), before);
}

#[test]
fn morandi_import_with_java_s_own_values_replaces_the_user_s_java_soft_values() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    morandi_java(&java, Some("默认"), false);
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let dir = lizzie_core::appearance::themes_dir(wb.storage()).join("java-soft");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("theme.txt"), json!({"font-name": "Mine"}).to_string()).unwrap();
    let p = preview(&mut wb, &java);
    assert_eq!(p.replaced_themes, vec!["java-soft".to_string()]);
    assert_eq!(wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(), Err(IMPORT_NEEDS_REPLACE));
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(wb.view(true).settings.appearance.theme, "java-soft");
    let fresh = workbench(&tmp.path().join("fresh"), Recorder::default());
    assert_eq!(
        lizzie_core::appearance::load_theme(wb.storage(), "java-soft", &Default::default()),
        lizzie_core::appearance::load_theme(fresh.storage(), "java-soft", &Default::default()),
    );
}

#[test]
fn morandi_import_with_java_s_own_values_shows_java_s_default_and_renames_a_java_folder_of_that_name() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    morandi_java(&java, Some("默认"), false);
    // A Java theme of this name, not the one Java showed.
    std::fs::create_dir_all(java.join("theme/java-soft")).unwrap();
    std::fs::write(java.join("theme/java-soft/theme.txt"), json!({"font-name": "Folder Font"}).to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    let it = item(&p.items, "file:theme/java-soft");
    assert_eq!((it.status, it.value.as_deref()), (ImportStatus::Imported, Some("java-soft (LizzieYzy Next (Java))")));
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(wb.view(true).settings.appearance.theme, "java-soft");
    let fresh = workbench(&tmp.path().join("fresh"), Recorder::default());
    assert_eq!(
        lizzie_core::appearance::load_theme(wb.storage(), "java-soft", &Default::default()),
        lizzie_core::appearance::load_theme(fresh.storage(), "java-soft", &Default::default()),
    );
    // The Java theme came over under the name the report gives.
    let renamed = lizzie_core::appearance::load_theme(wb.storage(), "java-soft (LizzieYzy Next (Java))", &Default::default());
    assert_eq!(renamed.font_name, "Folder Font");
}

#[test]
fn importing_a_deleted_bundled_theme_shows_it_again_unless_the_import_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), json!({"ui": {"theme": "sabaki"}}).to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    wb.delete_theme("sabaki").unwrap();
    let listed = |wb: &Workbench| lizzie_core::appearance::catalog(wb.storage(), &Default::default()).iter().any(|t| t.name == "sabaki");
    assert!(!listed(&wb));
    let hidden = storage(&product).config_file.with_file_name("hidden-themes.json");
    // As the user may have written it.
    std::fs::write(&hidden, "[\"sabaki\"]\n").unwrap();
    let before = std::fs::read(&hidden).unwrap();
    let p = preview(&mut wb, &java);
    let failed = without_settings_file(&product, || wb.apply_java_import(p.id, &[], false, false, true, None));
    assert!(failed.as_ref().is_err_and(|e| e.message.starts_with(&format!("{SETTINGS_SAVE_FAILED}\n"))), "{failed:?}");
    assert_eq!(std::fs::read(&hidden).unwrap(), before);
    assert!(!listed(&wb));
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert!(listed(&wb));
    // An unrelated save and a restart keep it listed and selected.
    wb.set_frame_font_size(16).unwrap();
    let mut reopened = workbench(&product, Recorder::default());
    assert!(listed(&reopened));
    assert_eq!(reopened.view(true).settings.appearance.theme, "sabaki");
}

#[test]
fn importing_a_bundled_theme_selects_it_and_skips_folders_without_theme_txt() {
    let tmp=tempfile::tempdir().unwrap(); let java=tmp.path().join("java");
    std::fs::create_dir_all(java.join("theme/Personal")).unwrap();
    std::fs::write(java.join("config.txt"),json!({"ui":{"theme":"sabaki"}}).to_string()).unwrap();
    let mut wb=workbench(&tmp.path().join("product"),Recorder::default());
    let p=preview(&mut wb,&java);
    assert!(!p.items.iter().any(|i| i.key.starts_with("file:theme")));
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let v=wb.view(true).settings;
    assert_eq!(v.appearance.theme,"sabaki"); assert_eq!(v.theme.shadow_size,100);
    assert_eq!(v.theme.stone_indicator_type,0);
    assert!(!lizzie_core::appearance::themes_dir(wb.storage()).join("Personal").exists());
}

#[test]
fn appearance_import_requires_replacement_and_keeps_failed_image_out_of_configuration() {
    let tmp=tempfile::tempdir().unwrap(); let java=tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"),json!({"ui":{
        "font-name":"Imported Font", "custom-board-image":"missing.png", "theme":"UnknownPersonalTheme"
    }}).to_string()).unwrap();
    let mut wb=workbench(&tmp.path().join("product"),Recorder::default());
    wb.set_onboarding(Onboarding::Completed).unwrap();
    wb.set_frame_font_size(16).unwrap();
    let p=preview(&mut wb,&java);
    assert!(p.replaces.contains(&ImportTarget::Appearance));
    let theme=item(&p.items,"ui.theme");
    assert_eq!((theme.status,theme.reason),(ImportStatus::Incompatible,Some(ImportReason::Unreadable)));
    assert_eq!(item(&p.items,"ui.custom-board-image").reason,Some(ImportReason::Unreadable));
    assert_eq!(wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(),Err(IMPORT_NEEDS_REPLACE));
    assert_eq!(wb.view(false).settings.theme.font_name,"Lizzie Default");
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s=wb.view(false).settings;
    assert_eq!(s.theme.font_name,"Imported Font"); assert!(s.appearance.custom_board_image.is_empty());
    assert_eq!(s.appearance.theme,"default");
}

const PLAIN_BOARD: &[u8] = include_bytes!("../../../ui/public/assets/board.png");
const SABAKI_BOARD: &[u8] = include_bytes!("../../../ui/public/themes/sabaki/board.png");

/// A Java theme folder as Java's 新建主题 writes it, with `board.png` given and `extra` values.
fn java_theme(java: &Path, name: &str, board: &[u8], extra: serde_json::Value) {
    let dir = java.join("theme").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let mut raw: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(include_bytes!("../../../ui/public/assets/newtheme/theme.txt")).unwrap();
    raw.extend(extra.as_object().unwrap().clone());
    std::fs::write(dir.join("theme.txt"), serde_json::to_vec(&raw).unwrap()).unwrap();
    std::fs::write(dir.join("board.png"), board).unwrap();
    std::fs::write(dir.join("black.png"), include_bytes!("../../../ui/public/assets/newtheme/black.png")).unwrap();
    std::fs::write(dir.join("white.png"), include_bytes!("../../../ui/public/assets/newtheme/white.png")).unwrap();
}

/// The data URL of the PNG `bytes`, encoded here rather than by the product's image encoder.
fn data_url(bytes: &[u8]) -> String {
    use base64::Engine;
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "a PNG");
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// The board image this product shows with theme `name` selected.
fn shown_board(wb: &Workbench, name: &str) -> String {
    let appearance = lizzie_core::appearance::AppearanceSettings { theme: name.into(), ..Default::default() };
    let theme = lizzie_core::appearance::load_theme(wb.storage(), name, &lizzie_core::appearance::ThemeSettings::default());
    lizzie_core::appearance::images(wb.storage(), &appearance, &theme).board
}

fn themes_snapshot(wb: &Workbench) -> Vec<(PathBuf, Vec<u8>)> {
    let dir = lizzie_core::appearance::themes_dir(wb.storage());
    if dir.exists() { snapshot(&dir) } else { Vec::new() }
}

/// Runs `f` while a folder stands where the settings file is, so saving the settings fails on
/// every platform whatever the user's privileges; the file is put back afterwards.
fn without_settings_file<T>(product: &Path, f: impl FnOnce() -> T) -> T {
    let file = storage(product).config_file;
    let aside = product.join("settings-file-aside");
    let existed = file.exists();
    if existed { std::fs::rename(&file, &aside).unwrap(); }
    std::fs::create_dir(&file).unwrap();
    let out = f();
    std::fs::remove_dir(&file).unwrap();
    if existed { std::fs::rename(&aside, &file).unwrap(); }
    out
}

#[test]
fn java_theme_folders_become_themes_with_their_own_images_and_stay_selected() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    java_theme(&java, "我的主题", PLAIN_BOARD, json!({"shadow-size": 42, "winrate-line-color": [1, 2, 3]}));
    java_theme(&java, "Night", SABAKI_BOARD, json!({"background-image": "/no/such/file.png"}));
    std::fs::write(java.join("config.txt"), json!({"ui": {"theme": "我的主题"}}).to_string()).unwrap();
    let java_before = snapshot(&java);
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for key in ["file:theme/我的主题", "file:theme/Night"] {
        let it = item(&p.items, key);
        assert_eq!((it.status, it.target), (ImportStatus::Imported, Some(ImportTarget::Themes)), "{key}");
    }
    assert_eq!(item(&p.items, "ui.theme").status, ImportStatus::Imported);
    assert!(!p.replaces.contains(&ImportTarget::Themes) && p.replaced_themes.is_empty());
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = wb.view(true).settings;
    assert_eq!(s.appearance.theme, "我的主题");
    assert_eq!((s.theme.shadow_size, s.theme.winrate_line_color.clone()), (42, vec![1, 2, 3]));
    let names: Vec<String> = lizzie_core::appearance::catalog(wb.storage(), &Default::default()).into_iter().map(|e| e.name).collect();
    assert!(names.contains(&"我的主题".to_string()) && names.contains(&"Night".to_string()), "{names:?}");
    // Same file name, different pictures: each theme shows its own.
    assert_eq!(shown_board(&wb, "我的主题"), data_url(PLAIN_BOARD));
    assert_eq!(shown_board(&wb, "Night"), data_url(SABAKI_BOARD));
    // Java takes an unreadable theme image from the ui settings; so does the imported theme.
    let night = lizzie_core::appearance::load_theme(wb.storage(), "Night", &Default::default());
    assert!(night.background_image.is_empty());
    assert_eq!(snapshot(&java), java_before, "the Java folder is only read");
    // Importing the same folders again replaces nothing.
    let again = preview(&mut wb, &java);
    assert!(!again.replaces.contains(&ImportTarget::Themes));
    drop(wb);
    let mut reopened = workbench(&product, Recorder::default());
    assert_eq!(reopened.view(false).settings.appearance.theme, "我的主题");
    assert_eq!(shown_board(&reopened, "我的主题"), data_url(PLAIN_BOARD));
}

#[test]
fn java_bundled_theme_copy_is_skipped_and_a_changed_one_overrides_the_bundle() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/public/themes");
    for name in ["sabaki", "Fast", "Megapack"] {
        std::fs::create_dir_all(java.join("theme").join(name)).unwrap();
        for e in std::fs::read_dir(bundled.join(name)).unwrap() {
            let p = e.unwrap().path();
            std::fs::copy(&p, java.join("theme").join(name).join(p.file_name().unwrap())).unwrap();
        }
    }
    let fast = java.join("theme/Fast/theme.txt");
    let mut raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&fast).unwrap()).unwrap();
    raw["shadow-size"] = json!(37);
    std::fs::write(&fast, raw.to_string()).unwrap();
    std::fs::write(java.join("theme/Fast/board.jpg"), PLAIN_BOARD).unwrap();
    // Only a picture changed: still the user's own copy.
    std::fs::write(java.join("theme/Megapack/board.png"), SABAKI_BOARD).unwrap();
    std::fs::write(java.join("config.txt"), json!({"ui": {"theme": "Fast"}}).to_string()).unwrap();
    let bundled_before = snapshot(&bundled);
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    assert!(!p.items.iter().any(|i| i.key == "file:theme/sabaki"), "an untouched bundled copy needs no folder");
    assert_eq!(item(&p.items, "file:theme/Fast").status, ImportStatus::Imported);
    assert_eq!(item(&p.items, "file:theme/Megapack").status, ImportStatus::Imported);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let dir = lizzie_core::appearance::themes_dir(wb.storage());
    assert!(!dir.join("sabaki").exists() && dir.join("Fast/theme.txt").is_file());
    let s = wb.view(false).settings;
    assert_eq!((s.appearance.theme.as_str(), s.theme.shadow_size), ("Fast", 37));
    assert_eq!(shown_board(&wb, "Fast"), data_url(PLAIN_BOARD));
    assert_eq!(shown_board(&wb, "Megapack"), data_url(SABAKI_BOARD));
    assert_eq!(snapshot(&bundled), bundled_before, "the bundled files are not changed");
}

/// The board this product shows with its committed appearance.
fn committed_board(wb: &mut Workbench) -> String {
    let s = wb.view(false).settings;
    lizzie_core::appearance::images(wb.storage(), &s.appearance, &s.theme).board
}

#[test]
fn bundled_theme_missing_its_picture_shows_the_ui_picture_as_java_does() {
    // Theme.getImageByKey: the theme's board.png is unreadable, so Java reads ui `board-image`.
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/public/themes/sabaki");
    for changed in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let java = tmp.path().join("java");
        let dir = java.join("theme/sabaki");
        std::fs::create_dir_all(&dir).unwrap();
        for e in std::fs::read_dir(&bundled).unwrap() {
            let p = e.unwrap().path();
            if p.file_name().unwrap() != "board.png" { std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap(); }
        }
        if changed {
            let mut raw: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("theme.txt")).unwrap()).unwrap();
            raw["shadow-size"] = json!(44);
            std::fs::write(dir.join("theme.txt"), raw.to_string()).unwrap();
        }
        std::fs::write(java.join("theme/ui-board.png"), PLAIN_BOARD).unwrap();
        std::fs::write(java.join("config.txt"), json!({"ui": {"theme": "sabaki", "board-image": "ui-board.png"}}).to_string()).unwrap();
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(committed_board(&mut wb), data_url(PLAIN_BOARD), "theme.txt changed: {changed}");
        drop(wb);
        let mut reopened = workbench(&product, Recorder::default());
        assert_eq!(committed_board(&mut reopened), data_url(PLAIN_BOARD), "after restart, changed: {changed}");
    }
}

#[test]
fn java_themes_come_from_the_work_or_program_folder_only() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), json!({"ui": {}}).to_string()).unwrap();
    let program = tmp.path().join("install/app");
    std::fs::create_dir_all(&program).unwrap();
    java_theme(&tmp.path().join("install"), "Elsewhere", PLAIN_BOARD, json!({}));
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let read = |wb: &mut Workbench| wb.preview_java_import(java_import::read(&JavaSource::new(&java, Some(&program))).unwrap());
    let p = read(&mut wb);
    assert!(!p.items.iter().any(|i| i.key.starts_with("file:theme")), "a parent of the program folder is not Java's theme folder");
    java_theme(&program, "Installed", PLAIN_BOARD, json!({}));
    let p = read(&mut wb);
    assert_eq!(item(&p.items, "file:theme/Installed").status, ImportStatus::Imported);
}

#[test]
fn user_theme_without_its_picture_shows_java_s_shared_theme_folder_picture() {
    // No board.png in the theme and no ui `board-image`: Java reads theme/board.png.
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    java_theme(&java, "Mine", PLAIN_BOARD, json!({}));
    std::fs::remove_file(java.join("theme/Mine/board.png")).unwrap();
    std::fs::write(java.join("theme/board.png"), SABAKI_BOARD).unwrap();
    std::fs::write(java.join("config.txt"), json!({"ui": {"theme": "Mine"}}).to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    std::fs::remove_dir_all(&java).unwrap();
    assert_eq!(committed_board(&mut wb), data_url(SABAKI_BOARD));
}

#[test]
fn unusable_theme_folders_are_reported_and_leave_the_others_and_existing_themes() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    java_theme(&java, "Good", PLAIN_BOARD, json!({}));
    java_theme(&java, "BadColour", SABAKI_BOARD, json!({"pure-board-color": [999, 0, 0], "shadow-size": 0}));
    java_theme(&java, "Locked", SABAKI_BOARD, json!({}));
    std::fs::write(java.join("config.txt"), json!({"ui": {"read-komi": false}}).to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    wb.add_theme("BadColour").unwrap();
    let before = snapshot(&lizzie_core::appearance::themes_dir(wb.storage()).join("BadColour"));
    // A theme.txt that cannot be read as text, on every platform and for every user.
    std::fs::write(java.join("theme/Locked/theme.txt"), b"{\"shadow-size\": \xff\xfe}").unwrap();
    let candidate = java_import::read(&JavaSource::new(&java, None));
    let p = wb.preview_java_import(candidate.unwrap());
    let bad = item(&p.items, "file:theme/BadColour");
    assert_eq!((bad.status, bad.reason), (ImportStatus::Incompatible, Some(ImportReason::InvalidValue)));
    assert_eq!(bad.detail.as_deref(), Some("pure-board-color, shadow-size"));
    let locked_item = item(&p.items, "file:theme/Locked");
    assert_eq!((locked_item.status, locked_item.reason), (ImportStatus::Incompatible, Some(ImportReason::Unreadable)));
    assert!(!p.replaces.contains(&ImportTarget::Themes), "an unusable folder replaces nothing");
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert!(lizzie_core::appearance::themes_dir(wb.storage()).join("Good/theme.txt").is_file());
    assert_eq!(snapshot(&lizzie_core::appearance::themes_dir(wb.storage()).join("BadColour")), before);
    assert!(!wb.config().record.read_komi, "the other settings still come over");
}

/// An uncompressed 8×8 TIFF of one colour (Java's `ImageIO` reads TIFF).
fn tiff(rgb: [u8; 3]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(8, 8, image::Rgb(rgb)).write_to(&mut out, image::ImageFormat::Tiff).unwrap();
    out.into_inner()
}

#[test]
fn a_java_theme_tiff_picture_comes_over_as_png() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    // 棋盘图片 chosen with 所有文件: board.tif; the background is a different board.png.
    java_theme(&java, "TiffTheme", PLAIN_BOARD, json!({"board-image": "board.tif", "background-image": "board.png"}));
    std::fs::write(java.join("theme/TiffTheme/board.tif"), tiff([200, 30, 30])).unwrap();
    std::fs::write(java.join("config.txt"), json!({"ui": {"theme": "TiffTheme"}}).to_string()).unwrap();
    let java_before = snapshot(&java);
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let default_board = shown_board(&wb, "default");
    let p = preview(&mut wb, &java);
    assert_eq!(item(&p.items, "file:theme/TiffTheme").status, ImportStatus::Imported);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(wb.view(true).settings.appearance.theme, "TiffTheme");
    let dir = lizzie_core::appearance::themes_dir(wb.storage()).join("TiffTheme");
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("theme.txt")).unwrap()).unwrap();
    // board.tif becomes board.png; the theme's own board.png keeps its picture under the next free name.
    assert_eq!((&raw["board-image"], &raw["background-image"]), (&json!("board.png"), &json!("board-2.png")));
    assert_eq!(std::fs::read(dir.join("board-2.png")).unwrap(), PLAIN_BOARD);
    let png = std::fs::read(dir.join("board.png")).unwrap();
    let picture = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap().to_rgb8();
    assert_eq!((picture.dimensions(), picture.get_pixel(3, 3).0), ((8, 8), [200, 30, 30]));
    let board = shown_board(&wb, "TiffTheme");
    assert_eq!(board, data_url(&png));
    assert_ne!(board, default_board);
    assert_eq!(snapshot(&java), java_before, "the Java folder is only read");
}

#[test]
fn a_java_theme_whose_tiff_picture_does_not_decode_is_reported_not_imported() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    java_theme(&java, "Good", PLAIN_BOARD, json!({}));
    java_theme(&java, "BrokenTiff", PLAIN_BOARD, json!({"board-image": "board.tif"}));
    // A TIFF header whose first directory has no entries.
    std::fs::write(java.join("theme/BrokenTiff/board.tif"), b"II*\0\x08\0\0\0\0\0\0\0\0\0").unwrap();
    std::fs::write(java.join("config.txt"), json!({"ui": {"theme": "BrokenTiff", "read-komi": false}}).to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    let broken = item(&p.items, "file:theme/BrokenTiff");
    assert_eq!((broken.status, broken.reason), (ImportStatus::Incompatible, Some(ImportReason::Unreadable)));
    assert_eq!(broken.detail.as_deref(), Some("board-image: board.tif"));
    assert_eq!(item(&p.items, "ui.theme").status, ImportStatus::Incompatible);
    assert_eq!(item(&p.items, "file:theme/Good").status, ImportStatus::Imported);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let themes = lizzie_core::appearance::themes_dir(wb.storage());
    assert!(!themes.join("BrokenTiff").exists());
    assert!(themes.join("Good/theme.txt").is_file());
    assert_eq!(wb.view(false).settings.appearance.theme, "default");
    assert!(!wb.config().record.read_komi, "the other settings still come over");
}

#[test]
fn a_failed_import_with_ui_pictures_leaves_no_new_theme_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    java_theme(&java, "Mine", PLAIN_BOARD, json!({}));
    std::fs::write(java.join("theme/ui.png"), SABAKI_BOARD).unwrap();
    std::fs::write(java.join("config.txt"), json!({"ui": {"theme": "Mine", "custom-board-image": "ui.png"}}).to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    wb.set_onboarding(Onboarding::Completed).unwrap();
    let config_dir = product.join("config");
    let before = snapshot(&config_dir);
    let p = preview(&mut wb, &java);
    // A folder stands where the settings file goes: saving them fails on every platform and
    // for every user. The themes folder is created first so the import can write into it.
    std::fs::create_dir(config_dir.join("themes")).unwrap();
    let failed = without_settings_file(&product, || wb.apply_java_import(p.id, &[], false, false, true, None));
    assert!(failed.as_ref().is_err_and(|e| e.message.starts_with(&format!("{SETTINGS_SAVE_FAILED}\n"))), "{failed:?}");
    std::fs::remove_dir(config_dir.join("themes")).unwrap();
    assert_eq!(snapshot(&config_dir), before);
}

#[test]
fn java_theme_replacing_a_user_theme_needs_confirmation_and_failures_leave_themes_as_they_were() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    java_theme(&java, "Mine", SABAKI_BOARD, json!({"shadow-size": 50}));
    std::fs::create_dir_all(java.join("theme/Broken")).unwrap();
    std::fs::write(java.join("theme/Broken/theme.txt"), "{\"shadow-size\": ").unwrap();
    std::fs::write(java.join("config.txt"), json!({"ui": {"theme": "Mine"}}).to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    wb.add_theme("Mine").unwrap();
    let before = themes_snapshot(&wb);
    let p = preview(&mut wb, &java);
    assert!(p.replaces.contains(&ImportTarget::Themes));
    assert_eq!(p.replaced_themes, vec!["Mine".to_string()]);
    let broken = item(&p.items, "file:theme/Broken");
    assert_eq!((broken.status, broken.reason), (ImportStatus::Incompatible, Some(ImportReason::Unreadable)));
    assert_eq!(wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(), Err(IMPORT_NEEDS_REPLACE));
    assert_eq!(themes_snapshot(&wb), before, "not confirmed: the theme is unchanged");
    // The settings file cannot be written: the theme folders are put back as they were.
    let failed = without_settings_file(&product, || wb.apply_java_import(p.id, &[], false, false, true, None));
    assert!(failed.as_ref().is_err_and(|e| e.message.starts_with(&format!("{SETTINGS_SAVE_FAILED}\n"))), "{failed:?}");
    assert_eq!(themes_snapshot(&wb), before, "a failed import leaves no half-written theme");
    let revision = wb.view(false).settings.theme_files_revision;
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = wb.view(false).settings;
    assert_eq!((s.appearance.theme.as_str(), s.theme.shadow_size), ("Mine", 50));
    // The window reloads the images of a theme rewritten in place under the same values.
    assert_ne!(s.theme_files_revision, revision);
    assert_eq!(shown_board(&wb, "Mine"), data_url(SABAKI_BOARD));
    let names: Vec<String> = lizzie_core::appearance::catalog(wb.storage(), &Default::default()).into_iter().map(|e| e.name).collect();
    assert!(!names.contains(&"Broken".to_string()));
}

/// Java folders `Mine` and `mine` (a file system that tells them apart) are two user themes, as
/// Java lists them: both come over and stay, and a later import of one replaces only that one.
#[test]
fn java_user_themes_differing_only_in_case_both_come_over() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("Case")).unwrap();
    if tmp.path().join("case").exists() { return; } // one folder for both names
    let java = tmp.path().join("java");
    java_theme(&java, "Mine", SABAKI_BOARD, json!({"shadow-size": 50}));
    java_theme(&java, "mine", PLAIN_BOARD, json!({"shadow-size": 12}));
    std::fs::write(java.join("config.txt"), json!({"ui": {"theme": "Mine"}}).to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert!(p.replaced_themes.is_empty(), "{:?}", p.replaced_themes);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = wb.view(true).settings;
    assert_eq!((s.appearance.theme.as_str(), s.theme.shadow_size), ("Mine", 50));
    assert_eq!(shown_board(&wb, "Mine"), data_url(SABAKI_BOARD));
    assert_eq!(shown_board(&wb, "mine"), data_url(PLAIN_BOARD));
    // A later import of Mine alone replaces Mine and leaves mine as it is.
    let themes = lizzie_core::appearance::themes_dir(wb.storage());
    let mine_before = snapshot(&themes.join("mine"));
    let again = tmp.path().join("again");
    java_theme(&again, "Mine", PLAIN_BOARD, json!({"shadow-size": 51}));
    std::fs::write(again.join("config.txt"), json!({"ui": {"theme": "Mine"}}).to_string()).unwrap();
    let p = preview(&mut wb, &again);
    assert_eq!(p.replaced_themes, vec!["Mine".to_string()]);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(snapshot(&themes.join("mine")), mine_before);
    assert_eq!(lizzie_core::appearance::load_theme(wb.storage(), "Mine", &Default::default()).shadow_size, 51);
}

#[test]
fn java_theme_named_default_comes_over_renamed_and_stays_selected() {
    // Java's ui.theme "default" reads theme/default/ when that folder exists (Theme.java:63-68).
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    java_theme(&java, "default", PLAIN_BOARD, json!({"shadow-size": 33}));
    std::fs::write(java.join("config.txt"), json!({"ui": {"theme": "default"}}).to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let it = item(&p.items, "file:theme/default");
    assert_eq!((it.status, it.value.as_deref()), (ImportStatus::Imported, Some("default (LizzieYzy Next (Java))")));
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = wb.view(false).settings;
    assert_eq!((s.appearance.theme.as_str(), s.theme.shadow_size), ("default (LizzieYzy Next (Java))", 33));
    assert_eq!(committed_board(&mut wb), data_url(PLAIN_BOARD));
    let names = theme_names(&wb);
    assert!(names.contains(&"default".to_string()) && names.contains(&"default (LizzieYzy Next (Java))".to_string()), "{names:?}");
    drop(wb);
    let mut reopened = workbench(&product, Recorder::default());
    assert_eq!(reopened.view(false).settings.appearance.theme, "default (LizzieYzy Next (Java))");
    assert_eq!(committed_board(&mut reopened), data_url(PLAIN_BOARD));
}

fn theme_names(wb: &Workbench) -> Vec<String> {
    lizzie_core::appearance::catalog(wb.storage(), &Default::default()).into_iter().map(|e| e.name).collect()
}

/// What an earlier version left after importing the Java themes `default` and `java-soft`: their
/// folders under "<name> (LizzieYzy Next)", `default`'s chosen. Returns the Java and product folders.
fn earlier_java_themes(root: &Path) -> (PathBuf, PathBuf) {
    let java = root.join("java");
    java_theme(&java, "default", PLAIN_BOARD, json!({"shadow-size": 33}));
    java_theme(&java, "java-soft", PLAIN_BOARD, json!({"font-name": "Folder Font"}));
    std::fs::write(java.join("config.txt"), json!({"ui": {"theme": "default"}}).to_string()).unwrap();
    let product = root.join("product");
    let mut wb = workbench(&product, Recorder::default());
    wb.set_onboarding(Onboarding::Completed).unwrap();
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    drop(wb);
    let themes = product.join("config/themes");
    for name in ["default", "java-soft"] {
        std::fs::rename(themes.join(format!("{name} (LizzieYzy Next (Java))")), themes.join(format!("{name} (LizzieYzy Next)"))).unwrap();
    }
    let mut config = saved_config(&product);
    config.appearance.theme = "default (LizzieYzy Next)".into();
    std::fs::write(storage(&product).config_file, serde_json::to_vec(&config).unwrap()).unwrap();
    (java, product)
}

#[test]
fn java_themes_an_earlier_version_imported_are_named_for_the_java_edition_and_the_choice_follows() {
    let tmp = tempfile::tempdir().unwrap();
    let (java, product) = earlier_java_themes(tmp.path());
    let mut wb = workbench(&product, Recorder::default());
    let s = wb.view(false).settings;
    assert_eq!((s.appearance.theme.as_str(), s.theme.shadow_size), ("default (LizzieYzy Next (Java))", 33));
    let names = theme_names(&wb);
    for name in ["default (LizzieYzy Next (Java))", "java-soft (LizzieYzy Next (Java))"] {
        assert!(names.contains(&name.to_string()), "{names:?}");
    }
    assert!(!names.iter().any(|n| n.ends_with("(LizzieYzy Next)")), "{names:?}");
    // Importing the same Java themes again finds them under their names: nothing to replace and
    // no second theme.
    let p = preview(&mut wb, &java);
    assert!(p.replaced_themes.is_empty(), "{:?}", p.replaced_themes);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(theme_names(&wb), names);
    drop(wb);
    assert_eq!(saved_config(&product).appearance.theme, "default (LizzieYzy Next (Java))");
    let mut reopened = workbench(&product, Recorder::default());
    assert_eq!(reopened.view(false).settings.appearance.theme, "default (LizzieYzy Next (Java))");
    assert_eq!(committed_board(&mut reopened), data_url(PLAIN_BOARD));
}

#[test]
fn an_earlier_java_theme_whose_new_name_is_taken_keeps_its_name_until_an_import_replaces_that_theme() {
    let tmp = tempfile::tempdir().unwrap();
    let (java, product) = earlier_java_themes(tmp.path());
    // The user's own theme of the name the Java theme now has.
    assert!(lizzie_core::appearance::add_theme(&storage(&product), "default (LizzieYzy Next (Java))").unwrap());
    let mut wb = workbench(&product, Recorder::default());
    let s = wb.view(false).settings;
    assert_eq!((s.appearance.theme.as_str(), s.theme.shadow_size), ("default (LizzieYzy Next)", 33));
    let names = theme_names(&wb);
    for name in ["default (LizzieYzy Next)", "default (LizzieYzy Next (Java))", "java-soft (LizzieYzy Next (Java))"] {
        assert!(names.contains(&name.to_string()), "{names:?}");
    }
    // As for any theme of the same name, the import asks before replacing the user's theme.
    let p = preview(&mut wb, &java);
    assert_eq!(p.replaced_themes, ["default (LizzieYzy Next (Java))"]);
    assert!(p.replaces.contains(&ImportTarget::Themes));
}

#[test]
fn java_default_theme_label_selects_the_default_theme() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), json!({"ui": {"theme": "默认"}}).to_string()).unwrap();
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    wb.add_theme("Other").unwrap();
    let mut a = wb.view(false).settings.appearance;
    a.theme = "Other".into();
    let theme = wb.view(false).settings.theme;
    wb.set_appearance_settings(a, theme).unwrap();
    let p = preview(&mut wb, &java);
    assert_eq!(item(&p.items, "ui.theme").status, ImportStatus::Imported);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(wb.view(false).settings.appearance.theme, "default");
}

#[test]
fn imported_custom_layouts_restore_java_snapshot_fields_and_independent_bounds() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let snapshot = json!({
        "show-subboard": false, "show-winrate-graph": true, "show-comment": true,
        "show-status": false, "show-variation-graph": true, "show-captured": false,
        "show-list-pane": true, "large-subboard": false, "large-winrate-graph": false,
        "board-position-proportion": 6, "main-frame-maxsize": false,
        "main-frame-position": [10, 20, 600, 800], "independent-main-board": true,
        "independent-sub-board": true, "independent-main-board-position": [30, 40, 700, 700],
        "independent-sub-board-position": [50, 60, 400, 400]
    });
    std::fs::write(java.join("config.txt"), json!({"ui": {
        "is-classic-mode": true, "extra-mode": 1, "show-comment": true,
        "custom-layout-1": snapshot, "custom-layout-2": {"show-subboard": true,
            "main-frame-maxsize": true}
    }}).to_string()).unwrap();
    std::fs::write(java.join("persist"), json!({"ui-persist": {
        "independent-main-board": [1, 2, 500, 500], "independent-sub-board": [3, 4, 300, 300]
    }}).to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for name in ["ui.custom-layout-1", "ui.custom-layout-2", "ui.is-classic-mode",
        "persist:ui-persist.independent-main-board", "persist:ui-persist.independent-sub-board"] {
        assert_eq!(item(&p.items, name).status, ImportStatus::Imported, "{name}");
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = wb.view(false).settings;
    // Java's 四方图 (its classic flag applies to 默认模式 only) hid the comment.
    assert_eq!(s.layouts.current, LayoutId::BuiltIn(Format::FourSub));
    assert!(!s.layouts.definition.panels.comment);
    assert_eq!(s.independent_main_board.unwrap().x, 1);
    // The slots are the first two custom layouts, named as Java's menu, restoring their windows.
    let custom = &s.layouts.custom;
    assert_eq!(custom.iter().map(|c| (c.name.as_str(), c.restore_window)).collect::<Vec<_>>(), [("自定义布局 1", true), ("自定义布局 2", true)]);
    let (first, second) = (custom[0].id, custom[1].id);
    wb.apply_layout(LayoutId::Custom(first)).unwrap();
    let s = wb.view(false).settings;
    let d = &s.layouts.definition;
    assert_eq!(d.format, Format::FloatBoard);
    assert!(d.panels.comment && s.panels.showing_independent_main && d.panels.float_sub_board);
    assert!(!d.panels.sub_board && !d.panels.status && !d.panels.captured);
    assert_eq!(d.sizes.board_position_proportion, 6);
    assert_eq!(s.independent_main_board.unwrap().x, 30);
    assert_eq!(s.independent_sub_board.unwrap().height, 400);
    drop(wb);
    let mut wb = workbench(&product, Recorder::default());
    assert_eq!(wb.view(false).settings.layouts.current, LayoutId::Custom(first));
    wb.apply_layout(LayoutId::Custom(second)).unwrap();
    let s = wb.view(false).settings;
    assert_eq!(s.layouts.definition.format, Format::Default);
    assert!(s.layouts.custom[1].window.unwrap().maximized);
    assert!(s.layouts.definition.panels.sub_board && !s.layouts.definition.panels.comment);

    // Importing again overwrites the two layouts in place, keeping their ids and order.
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = wb.view(false).settings.layouts;
    assert_eq!(s.custom.iter().map(|c| c.id).collect::<Vec<_>>(), [first, second]);
}

#[test]
fn human_engine_game_imports_java_dialog_values_and_reports_each_key() {
    use lizzie_core::settings::{AiTimeMode, KataTimeType};
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    // Config.java:1668-2143,3554-3563; NewGameDialog.java:213-245,305-307.
    // Handicap is saved as a combo index, whereas the Rust setting is a stone count.
    let source = json!({"ui": {
        "check-play-black": false, "check-continue-play": true,
        "new-game-handicap": 8, "use-free-handicap": true, "new-game-komi": "0.5",
        "limit-my-time": true, "my-save-time": 7, "my-byoyomo-seconds": 6, "my-byoyomo-times": 5,
        "advance-time-settings": false, "advance-time-txt": "time_settings 30 5 1",
        "kata-time-settings": true, "kata-time-type": 1, "kata-time-main-time-mins": 25,
        "kata-time-byoyomi-secs": 30, "kata-time-byoyomi-times": 5,
        "kata-time-fisher-increment-secs": 8, "genmove-game-notime": false,
        "kata-visits-playouts-settings": true, "kata-visits-txt": 3000, "kata-playouts-txt": -2,
        "use-play-mode": false, "new-game-show-black": true, "new-game-show-white": true,
        "auto-save-played-game": false, "use-pure-net-in-game": true,
        "anagame-resign-start-move": 120, "anagame-resign-move": 4, "anagame-resign-percent": 2.5,
        "disable-wrn-in-game": false, "enable-anagame-randomstart": true,
        "anagame-random-move": 15, "anagame-random-winratediff": 1.25, "anagame-random-playoutdiff": 12.5,
        "new-engine-game-komi": 6.5, "pk-advance-time-settings": true
    }, "leelaz": {"play-ponder": false, "max-game-thinking-time-seconds": 9}});
    std::fs::write(java.join("config.txt"), source.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let before = wb.config().game.clone();
    let p = preview(&mut wb, &java);
    assert_eq!(wb.config().game, before, "preview writes nothing");
    for section in ["ui", "leelaz"] {
        for key in source[section].as_object().unwrap().keys() {
            let row = item(&p.items, &format!("{section}.{key}"));
            if key == "new-game-komi" {
                // The 新对局 dialogs start from the chosen engine's 新局贴目 (ADR 0005).
                assert_eq!((row.status, row.reason), (ImportStatus::NotMigrated, Some(ImportReason::NotCarriedOver)));
                continue;
            }
            assert_eq!(row.status, ImportStatus::Imported, "{section}.{key}");
            if key.starts_with("new-engine-game-") || key.starts_with("pk-") {
                assert_eq!(row.target, Some(ImportTarget::EngineMatch));
            }
        }
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let g = &wb.config().game;
    assert!(!g.play_black && g.continue_play && g.free_handicap && g.limit_my_time);
    assert_eq!((g.handicap, g.komi), (9, before.komi));
    assert_eq!((g.my_save_time, g.my_byoyomi_seconds, g.my_byoyomi_times), (7, 6, 5));
    assert_eq!((g.save_minutes(), g.byoyomi_seconds(), g.byoyomi_times()), (180, 60, 20));
    assert_eq!(g.ai_time.mode, AiTimeMode::KataGo);
    assert_eq!(g.ai_time.kata_type, KataTimeType::Fischer);
    assert_eq!(g.ai_time.advanced, "time_settings 30 5 1");
    assert_eq!((g.ai_time.fixed_seconds, g.ai_time.kata_main_minutes, g.ai_time.kata_byoyomi_seconds,
        g.ai_time.kata_byoyomi_times, g.ai_time.kata_fischer_increment), (9, 25, 30, 5, 8));
    assert!(g.kata_limits && g.show_black && g.show_white && g.pure_net);
    assert!(!g.play_ponder && !g.use_play_mode && !g.auto_save && !g.disable_wrn);
    assert_eq!((g.kata_visits, g.kata_playouts), (3000, -2));
    assert_eq!((g.resign_start_move, g.resign_move, g.resign_percent), (120, 4, 2.5));
    assert!(g.random_start.enabled);
    assert_eq!((g.random_start.moves, g.random_start.winrate_diff, g.random_start.playouts_diff), (15, 1.25, 12.5));
    assert_eq!(&saved_config(&product).game, g);
}

/// Java's 规则 menu writes the rule set it chose with its komi for new games and engine games and
/// the startup rules (`RulesQuickSwitch.rememberForNewGames`): the rule set, the engine-game komi
/// and the startup rules come over, and the rule set is the chosen one (`RulePreset.chosen`), which
/// engines that follow the rules start new games with. Java's 平局时白方胜 comes over as 中国规则
/// 2002, which scores the same; a name Java does not know is not taken over.
#[test]
fn the_chosen_rule_set_and_its_komi_come_over() {
    use lizzie_core::engine::rules::RuleSet;
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let source = json!({"ui": {
        "rule-preset": "CHINESE_2027", "new-game-komi": 7.0, "new-engine-game-komi": 7.0,
        "auto-load-kata-rules": true,
        "kata-rules": r#"{"ko":"SIMPLE","scoring":"AREA","tax":"NONE","suicide":false,"hasButton":false,"whiteHandicapBonus":"N","friendlyPassOk":true}"#,
    }});
    std::fs::write(java.join("config.txt"), source.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let row = item(&p.items, "ui.rule-preset");
    assert_eq!((row.status, row.target), (ImportStatus::Imported, Some(ImportTarget::KataRules)));
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let c = saved_config(&product);
    assert_eq!(c.engine.rule_set.as_deref(), Some("CHINESE_2027"));
    assert_eq!(c.matches.komi, 7.0);
    assert_eq!(RuleSet::chosen(&c.engine).map(|s| s.id), Some("CHINESE_2027"));

    let white = tmp.path().join("white");
    std::fs::create_dir_all(&white).unwrap();
    let source = json!({"ui": {
        "rule-preset": "CHINESE_2027_DRAW_TO_WHITE", "new-game-komi": 7.5, "new-engine-game-komi": 7.5,
        "auto-load-kata-rules": true, "kata-rules": "chinese",
    }});
    std::fs::write(white.join("config.txt"), source.to_string()).unwrap();
    let white_product = tmp.path().join("white-product");
    let mut wb = workbench(&white_product, Recorder::default());
    let p = preview(&mut wb, &white);
    assert_eq!(item(&p.items, "ui.rule-preset").status, ImportStatus::Imported);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let c = saved_config(&white_product);
    assert_eq!(c.engine.rule_set.as_deref(), Some("CHINESE"));
    assert_eq!(c.matches.komi, 7.5);
    assert_eq!(RuleSet::chosen(&c.engine).map(|s| s.id), Some("CHINESE"));

    let other = tmp.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("config.txt"), json!({"ui": {"rule-preset": "CHINESE_2030"}}).to_string()).unwrap();
    let other_product = tmp.path().join("other-product");
    let mut wb = workbench(&other_product, Recorder::default());
    let p = preview(&mut wb, &other);
    assert_eq!(item(&p.items, "ui.rule-preset").status, ImportStatus::Incompatible);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(saved_config(&other_product).engine.rule_set, None);
}

#[test]
fn game_time_mode_uses_java_precedence_and_missing_keys_preserve_settings() {
    use lizzie_core::settings::AiTimeMode;
    // DesktopTimeControl.java:28-32: engineOwned > rawAdvanced > kataGoAdvanced > Fixed.
    for bits in 0..8 {
        let tmp = tempfile::tempdir().unwrap();
        let java = tmp.path().join("java");
        std::fs::create_dir_all(&java).unwrap();
        let owned = bits & 1 != 0;
        let advanced = bits & 2 != 0;
        let kata = bits & 4 != 0;
        std::fs::write(java.join("config.txt"), json!({"ui": {
            "genmove-game-notime": owned, "advance-time-settings": advanced, "kata-time-settings": kata
        }}).to_string()).unwrap();
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(wb.config().game.ai_time.mode, if owned { AiTimeMode::EngineOwned }
            else if advanced { AiTimeMode::Advanced } else if kata { AiTimeMode::KataGo }
            else { AiTimeMode::Fixed }, "flags {bits}");
        let before = wb.config().game.clone();
        let autoplay = wb.persisted().autoplay;
        std::fs::write(java.join("config.txt"), json!({"ui": {}}).to_string()).unwrap();
        let p = preview(&mut wb, &java);
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(wb.config().game, before);
        assert_eq!(wb.persisted().autoplay, autoplay);
    }
}

#[test]
fn game_combo_indices_are_translated_or_left_unmapped_when_java_would_fail() {
    for index in 0..=9 {
        let tmp = tempfile::tempdir().unwrap();
        let java = tmp.path().join("java");
        std::fs::create_dir_all(&java).unwrap();
        std::fs::write(java.join("config.txt"), json!({"ui": {
            "new-game-handicap": index, "my-save-time": 8, "my-byoyomo-seconds": -2,
            "my-byoyomo-times": 6, "kata-time-type": 3
        }}).to_string()).unwrap();
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        let before = wb.config().game.clone();
        let p = preview(&mut wb, &java);
        for key in ["my-save-time", "my-byoyomo-seconds", "my-byoyomo-times", "kata-time-type"] {
            let row = item(&p.items, &format!("ui.{key}"));
            assert_eq!(row.status, ImportStatus::NotMigrated);
            assert_eq!(row.reason, Some(ImportReason::InvalidValue));
        }
        assert_eq!(item(&p.items, "ui.new-game-handicap").status,
            if index == 9 { ImportStatus::NotMigrated } else { ImportStatus::Imported });
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        let g = &wb.config().game;
        assert_eq!(g.handicap, if index == 0 || index == 9 { 0 } else { index + 1 });
        assert_eq!((g.my_save_time, g.my_byoyomi_seconds, g.my_byoyomi_times, g.ai_time.kata_type),
            (before.my_save_time, before.my_byoyomi_seconds, before.my_byoyomi_times, before.ai_time.kata_type));
    }
}

#[test]
fn autoplay_imports_toolbar_slots_with_java_empty_and_checkbox_restore_semantics() {
    // Config.java:3307-3331 / BottomToolbar.java:2378-2379,2412-2434. Black, white and
    // time start checked and loading only sets them true, even for saved -1 / zero.
    for slots in [[1, 1, 1, 6, 1, 300, 1, 100], [-1; 8], [0; 8]] {
        let tmp = tempfile::tempdir().unwrap();
        let java = tmp.path().join("java");
        std::fs::create_dir_all(&java).unwrap();
        std::fs::write(java.join("config.txt"), json!({"ui": {}}).to_string()).unwrap();
        let mut toolbar = vec![json!(-1); 51];
        for (offset, value) in slots.into_iter().enumerate() { toolbar[9 + offset] = json!(value); }
        toolbar[40] = json!(3); toolbar[41] = json!(250);
        toolbar[47] = json!(true); toolbar[48] = json!(true);
        std::fs::write(java.join("persist"), json!({"ui-persist": {"toolbar-parameter": toolbar}}).to_string()).unwrap();
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        for index in 9..=16 {
            let row = item(&p.items, &format!("persist:ui-persist.toolbar-parameter[{index}]"));
            assert_eq!(row.status, ImportStatus::Imported);
            assert_eq!(row.target, Some(ImportTarget::AutoPlay));
        }
        // The 详细工具栏 panel places are left out by decision; the hidden 左移/右移 flag is no
        // longer used.
        assert!(p.items.iter().all(|i| i.key != "persist:ui-persist.toolbar-parameter"));
        for (index, reason) in [(32, ImportReason::NotCarriedOver), (33, ImportReason::NotCarriedOver), (34, ImportReason::NotCarriedOver), (50, ImportReason::Obsolete)] {
            let row = item(&p.items, &format!("persist:ui-persist.toolbar-parameter[{index}]"));
            assert_eq!((row.status, row.reason), (ImportStatus::NotMigrated, Some(reason)), "{index}");
        }
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        let a = wb.persisted().autoplay;
        assert!(a.black && a.white && a.time_enabled);
        let field = |n| if n > 0 { n } else { -1 };
        assert_eq!((a.time_seconds, a.playouts, a.first_playouts), (field(slots[3]), field(slots[5]), field(slots[7])));
        assert_eq!((a.playouts_enabled, a.first_playouts_enabled), (slots[4] > 0, slots[6] > 0));
        assert_eq!((wb.config().display.autoplay_main_seconds, wb.config().display.autoplay_sub_millis), (3.0, 250));
        drop(wb);
        assert_eq!(workbench(&product, Recorder::default()).persisted().autoplay, a, "persisted on import");
    }
}

#[test]
fn engine_match_imports_dialog_and_toolbar_values_with_one_shared_wrn_owner() {
    // Config.java:1718–1723,1747–1748,1793–1795,1874–1877,1957–1958,1980,2070;
    // DesktopTimeControl.java:102–123; BottomToolbar.java:2437–2520.
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let values = json!({"ui": {
        "engine-pk-black-commands": "first gtp", "engine-pk-black-name": "First",
        "engine-pk-white-commands": "second gtp", "engine-pk-white-name": "Second",
        "new-engine-game-komi": 6.5, "new-engine-game-handicap": 4,
        "engine-game-match-rules": "japanese", "engine-pk-ponder": true,
        "engine-sgf-start": true, "engine-sgf-random": false, "disable-wrn-in-game": false,
        "pk-black-time-mode": "ENGINE_OWNED", "pk-white-time-mode": "RAW_ADVANCED",
        "pk-advance-time-settings": false, "advance-black-time-txt": "time_settings 10 5 1",
        "advance-white-time-txt": "time_settings 20 10 1", "first-engine-min-move": 30,
        "second-engine-min-move": 40, "first-engine-resign-move-counts": 3,
        "second-engine-resign-move-counts": 4, "first-engine-resign-winrate": 2.5,
        "second-engine-resign-winrate": 3.5, "check-random-visits": true,
        "percents-random-visits": 25.0, "show-previous-bestmoves-in-enginegame": true,
        "show-previous-bestmoves-only-first-move": false,
        // Java EngineGameOpeningParameters.persist.
        "engine-game-first-wrn": 0.5, "engine-game-second-wrn": 2.0,
        "engine-game-first-pda": -3.0, "engine-game-second-pda": 1.25
    }});
    std::fs::write(java.join("config.txt"), values.to_string()).unwrap();
    let mut toolbar = vec![json!(-1); 51];
    for (index, value) in [
        (17, 50),
        (18, 60),
        (19, 3),
        (20, 500),
        (21, 600),
        (22, 7),
        (23, 1),
        (24, 1),
        (25, 1),
        (26, 1),
        (27, -1),
        (36, 300),
        (38, 4),
        (45, 12),
    ] {
        toolbar[index] = json!(value);
    }
    for (index, value) in [(30, false), (31, true), (35, false), (37, true), (44, true), (49, true)] {
        toolbar[index] = json!(value);
    }
    toolbar[46] = json!(0.75);
    std::fs::write(
        java.join("persist"),
        json!({"ui-persist":{"toolbar-parameter":toolbar}}).to_string(),
    )
    .unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let preview = preview(&mut wb, &java);
    for key in values["ui"].as_object().unwrap().keys() {
        let row = item(&preview.items, &format!("ui.{key}"));
        assert_eq!(row.status, ImportStatus::Imported, "{key}");
        assert_eq!(
            row.target,
            Some(if key == "disable-wrn-in-game" {
                ImportTarget::HumanEngineGame
            } else {
                ImportTarget::EngineMatch
            })
        );
    }
    wb.apply_java_import(preview.id, &[], false, false, true, None)
        .unwrap()
        .unwrap();
    let s = &wb.config().matches;
    assert_eq!(
        (&*s.first.commands, &*s.first.name, &*s.second.commands, &*s.second.name),
        ("first gtp", "First", "second gtp", "Second")
    );
    assert_eq!((s.komi, s.handicap, s.rules.as_str()), (6.5, 4, "japanese"));
    assert!(s.ponder && s.sgf_start && !s.sgf_random && !s.advanced_time);
    assert_eq!(
        (s.first_time_mode, s.second_time_mode),
        (
            lizzie_core::settings::MatchTimeMode::EngineOwned,
            lizzie_core::settings::MatchTimeMode::RawAdvanced
        )
    );
    assert_eq!(
        (s.first_time_command.as_str(), s.second_time_command.as_str()),
        ("time_settings 10 5 1", "time_settings 20 10 1")
    );
    assert_eq!(
        (
            s.first_resign.min_move,
            s.first_resign.consecutive_moves,
            s.first_resign.winrate
        ),
        (30, 3, 2.5)
    );
    assert_eq!(
        (
            s.second_resign.min_move,
            s.second_resign.consecutive_moves,
            s.second_resign.winrate
        ),
        (40, 4, 3.5)
    );
    assert!(s.check_random_visits && s.show_previous_bestmoves && !s.previous_bestmove_only);
    assert_eq!(s.random_visits_percent, 25.0);
    let o = s.opening;
    assert_eq!(
        (o.first_wrn, o.second_wrn, o.first_pda, o.second_pda),
        (0.5, 2.0, -3.0, 1.25)
    );
    assert!(!wb.config().game.disable_wrn);
    let v = wb.persisted().matches.clone();
    assert_eq!(
        (
            v.first_move_visits,
            v.second_move_visits,
            v.first_visits,
            v.second_visits
        ),
        (50, 60, 500, 600)
    );
    assert_eq!((v.first_seconds, v.second_seconds, v.batch_limit), (3.0, 4.0, 7));
    assert!(
        v.batch_enabled && v.continue_position && v.first_move_visits_enabled && v.visits_enabled && v.time_enabled
    );
    assert_eq!(v.kind, lizzie_core::api::GameKind::Genmove);
    assert!(!v.auto_save && !v.exchange_colors && v.max_moves_enabled && v.random_moves_enabled && v.save_winrate);
    assert_eq!((v.max_moves, v.random_moves, v.random_winrate_diff), (300, 12, 0.75));
    drop(wb);
    assert_eq!(workbench(&product, Recorder::default()).persisted().matches, v);
}

#[test]
fn humansl_training_and_model_import_preserve_java_files_and_migrate_live_correction() {
    use lizzie_core::humansl::{CoachLevel, Pace};
    use lizzie_core::settings::{PlayerColor, TrainingMode};
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    let model = java.join("human-sl-models/custom.bin.gz");
    std::fs::create_dir_all(model.parent().unwrap()).unwrap();
    std::fs::File::create(&model).unwrap().set_len(1024 * 1024 + 1).unwrap();
    let source = json!({"ui": {
        "katago-human-sl-model-path": "human-sl-models/custom.bin.gz",
        "human-sl-training-last-settings": {
            "mode": "LIVE_CORRECTION", "opponent-preset": "ONLINE_9D", "dan-rank": false,
            "rank": 18, "player-color": "WHITE", "move-time-seconds": 86400,
            "handicap": 2, "komi": 0.5, "advanced-visible": true
        }
    }}).to_string();
    std::fs::write(java.join("config.txt"), &source).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for target in [ImportTarget::HumanSlTraining, ImportTarget::HumanSlModel] {
        assert!(p.items.iter().any(|row| row.target == Some(target) && row.status == ImportStatus::Imported));
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let h = &wb.config().human_sl;
    assert_eq!(h.model_path.as_deref().map(Path::new), Some(model.as_path()));
    let s = &h.training;
    // 网络 9 段 is retired: the opponent becomes 9 段; 用时 无限制 becomes 慢. With a handicap the
    // player takes Black (`resolveHumanIsBlack`); the komi is no setting any more.
    assert_eq!(
        (s.mode, s.level, s.player_color),
        (TrainingMode::LiveAnalysis, CoachLevel::Dan9, PlayerColor::Black)
    );
    assert_eq!((s.pace, s.handicap), (Pace::Slow, 2));
    assert!(h.advanced_visible);
    assert_eq!(wb.view(false).settings.human_sl.model.status, lizzie_core::api::HumanSlModelStatus::Installed);
    assert_eq!(saved_config(&product).human_sl, wb.config().human_sl);
    assert_eq!(std::fs::read_to_string(java.join("config.txt")).unwrap(), source);
    assert_eq!(std::fs::metadata(&model).unwrap().len(), 1024 * 1024 + 1);
}

#[test]
fn humansl_java_corrupt_or_future_fields_fall_back_independently() {
    use lizzie_core::humansl::{CoachLevel, Pace};
    use lizzie_core::settings::{PlayerColor, TrainingMode};
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), json!({"ui": {
        "human-sl-training-last-settings": {
            "mode": "FUTURE_MODE", "opponent-preset": "UNKNOWN_STYLE", "dan-rank": true,
            "rank": 99, "player-color": "PURPLE", "move-time-seconds": 17,
            "handicap": 99, "komi": "not-a-number", "advanced-visible": true
        }
    }}).to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = &wb.config().human_sl.training;
    // An unreadable mode is Java's default, 边下边提醒 (`TrainingMode.CHOICES`' first).
    assert_eq!(
        (s.mode, s.level, s.player_color),
        (TrainingMode::LiveFeedback, CoachLevel::Dan11, PlayerColor::Black)
    );
    assert_eq!((s.pace, s.handicap), (Pace::Natural, 9));
    assert!(wb.config().human_sl.advanced_visible);
}

/// Each training mode Java saves imports as itself (Java's 边下边提醒 is `LIVE_FEEDBACK`): a choice
/// saved in Java is kept over the default.
#[test]
fn humansl_java_training_modes_import_as_saved() {
    use lizzie_core::settings::TrainingMode;
    for (java, mode) in [
        ("LIVE_FEEDBACK", TrainingMode::LiveFeedback),
        ("POST_GAME_REVIEW", TrainingMode::PostGameReview),
        ("LIVE_ANALYSIS", TrainingMode::LiveAnalysis),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let java_dir = tmp.path().join("java");
        std::fs::create_dir_all(&java_dir).unwrap();
        std::fs::write(
            java_dir.join("config.txt"),
            json!({"ui": {"human-sl-training-last-settings": {"mode": java, "level": "DAN_3", "pace": "NATURAL"}}}).to_string(),
        )
        .unwrap();
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java_dir);
        assert!(p.items.iter().any(|row| row.target == Some(ImportTarget::HumanSlTraining) && row.status == ImportStatus::Imported));
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(wb.config().human_sl.training.mode, mode, "{java}");
        assert_eq!(saved_config(&product).human_sl.training.mode, mode, "{java}");
    }
}

/// The newer Java saves the level and AI 思考时间 by name; older ones the preset, the numbered rank
/// and 用时. Each reads as the fixed Java reads it (`HumanSlTrainingPreferences.load`, run on these
/// files in `fixtures/coach/java-coach.json`).
#[test]
fn humansl_java_levels_and_paces_import_as_java_reads_them() {
    use lizzie_core::humansl::{CoachLevel, Pace};
    let table: serde_json::Value = serde_json::from_str(include_str!("fixtures/coach/java-coach.json")).unwrap();
    for row in table["saved"].as_array().unwrap() {
        let saved = &row["saved"];
        let tmp = tempfile::tempdir().unwrap();
        let java = tmp.path().join("java");
        std::fs::create_dir_all(&java).unwrap();
        std::fs::write(
            java.join("config.txt"),
            json!({"ui": {"human-sl-training-last-settings": saved}}).to_string(),
        )
        .unwrap();
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        wb.apply_java_import(p.id, &[], false, false, true, None)
            .unwrap()
            .unwrap();
        let s = &wb.config().human_sl.training;
        // An unreadable number gives the default 3 段 (Java keeps its fallback's number and reads
        // 3 级 when 级 is chosen).
        let level = if saved["rank"] == "x" {
            CoachLevel::Dan3
        } else {
            serde_json::from_value(row["level"].clone()).unwrap()
        };
        let pace: Pace = serde_json::from_value(row["pace"].clone()).unwrap();
        assert_eq!((s.level, s.pace), (level, pace), "{saved}");
        assert_eq!(saved_config(&product).human_sl.training, *s);
    }
}

#[test]
fn tsumego_choices_capture_thresholds_and_button_import_like_java_reads_them() {
    use lizzie_core::settings::{CaptureSettings, TsumegoFrameSettings};
    use lizzie_core::tsumego::{TsumegoAttacker, TsumegoKoThreat};
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    // An attacker outside the dialog's choices selects no radio button and builds like 自动检测;
    // the gray offset lives under `capture-gray-percent`.
    let source = json!({"ui": {
        "tsume-go-to-play": 3, "tsume-go-attaker": 7, "tsume-go-ko-threat": 4, "tsume-go-wall-distance": 5,
        "show-tsume-go-menu": false,
        "capture-black-offset": 100, "capture-black-percent": 30, "capture-white-offset": 90,
        "capture-white-percent": 12, "capture-gray-percent": 33
    }}).to_string();
    std::fs::write(java.join("config.txt"), &source).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for target in [ImportTarget::Tsumego, ImportTarget::CaptureTsumego] {
        assert!(p.items.iter().any(|row| row.target == Some(target) && row.status == ImportStatus::Imported));
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let t = &wb.config().tsumego;
    assert_eq!(
        t.frame,
        TsumegoFrameSettings {
            attacker: TsumegoAttacker::Auto,
            ko_threat: TsumegoKoThreat::None,
            wall_distance: 5,
            allow_box_only: false,
        }
    );
    assert!(!t.show_button);
    assert_eq!(
        t.capture,
        CaptureSettings { black_offset: 100, black_percent: 30, white_offset: 90, white_percent: 12, gray_offset: 33, sensitivity: 50 }
    );
    assert_eq!(saved_config(&product).tsumego, *t);
    assert_eq!(std::fs::read_to_string(java.join("config.txt")).unwrap(), source);
}

#[test]
fn top_toolbar_groups_import_by_value() {
    use lizzie_core::settings::TopToolbarSettings;
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    // Every value but show-playout-control-in-menu differs from its default.
    let source = json!({"ui": {
        "show-double-menu-btn": true, "show-basic-btn": false, "show-edit-bar": false,
        "show-force-menu": false, "show-double-menu-game-control": false,
        "show-time-control-in-menu": true, "show-playout-control-in-menu": false,
        "show-suggestion-limit-in-menu": true,
        "show-analyze-controller": true, "show-double-menu-var": false, "show-double-menu-moveinfo": true,
        "show-rule-menu": false, "show-param-menu": false, "show-goban-menu": false,
        "show-saveload-menu": false, "auto-wrap-tool-bar": false
    }})
    .to_string();
    std::fs::write(java.join("config.txt"), &source).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for key in [
        "ui.show-double-menu-btn", "ui.show-basic-btn", "ui.show-edit-bar", "ui.show-force-menu",
        "ui.show-double-menu-game-control", "ui.show-time-control-in-menu", "ui.show-playout-control-in-menu",
        "ui.show-suggestion-limit-in-menu",
        "ui.show-analyze-controller", "ui.show-double-menu-var", "ui.show-double-menu-moveinfo", "ui.show-rule-menu",
        "ui.show-param-menu", "ui.show-goban-menu", "ui.show-saveload-menu", "ui.auto-wrap-tool-bar",
    ] {
        let row = p.items.iter().find(|row| row.key == key).unwrap();
        assert_eq!((row.status, row.target), (ImportStatus::Imported, Some(ImportTarget::TopToolbar)), "{key}");
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let expected = TopToolbarSettings {
        show_double_menu_button: true,
        show_basic_buttons: false,
        show_edit_bar: false,
        show_force: false,
        show_game_controls: false,
        show_time_limit: true,
        show_visit_limit: false,
        show_suggestion_limit: true,
        show_analyze_sides: true,
        show_candidate_sides: false,
        show_candidate_info: true,
        show_rules: false,
        show_parameters: false,
        show_board_size: false,
        show_save_load: false,
        auto_wrap: false,
        // This product's own choices, with no Java key, keep their defaults.
        ..TopToolbarSettings::default()
    };
    assert_eq!(wb.config().top_toolbar, expected);
    assert_eq!(saved_config(&product).top_toolbar, expected);
}

/// The newer Java toolbar's three choices: the 候选点 field (`SuggestionLimitField.SHOWN_KEY`, off by
/// default) and the 激进度 / 广度 groups (`ToolbarParameterToggles`, shown by default), each read by
/// `optBoolean`, with the limit the field edits.
#[test]
fn toolbar_candidate_limit_and_parameter_choices_import() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let source = json!({
        "ui": {"show-suggestion-limit-in-menu": true, "show-pda-in-menu": false, "show-wrn-in-menu": false},
        "leelaz": {"limit-max-suggestion": 3},
    });
    std::fs::write(java.join("config.txt"), source.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for (key, target) in [
        ("ui.show-suggestion-limit-in-menu", ImportTarget::TopToolbar),
        ("ui.show-pda-in-menu", ImportTarget::KataParamToolbar),
        ("ui.show-wrn-in-menu", ImportTarget::KataParamToolbar),
        ("leelaz.limit-max-suggestion", ImportTarget::LimitMaxSuggestion),
    ] {
        let row = item(&p.items, key);
        assert_eq!((row.status, row.target), (ImportStatus::Imported, Some(target)), "{key}");
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let saved = saved_config(&product);
    assert!(saved.top_toolbar.show_suggestion_limit);
    assert_eq!((saved.engine.kata_params.show_pda, saved.engine.kata_params.show_wrn), (false, false));
    assert_eq!(saved.engine.analysis.limit_max_suggestion, 3);

    // An unreadable choice is incompatible and keeps the product's (Java's) default.
    let java = tmp.path().join("java2");
    std::fs::create_dir_all(&java).unwrap();
    let source = json!({"ui": {"show-suggestion-limit-in-menu": "nope", "show-pda-in-menu": false}});
    std::fs::write(java.join("config.txt"), source.to_string()).unwrap();
    let product = tmp.path().join("product2");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert_eq!(item(&p.items, "ui.show-suggestion-limit-in-menu").status, ImportStatus::Incompatible);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert!(!saved_config(&product).top_toolbar.show_suggestion_limit);
}

#[test]
fn bottom_toolbar_buttons_import_by_value() {
    use lizzie_core::settings::BottomButtonSettings;
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    // Config.java:1909-1936: every value differs from its default (badMoves has none of its own).
    let source = json!({"ui": {
        "liveButton": false, "kataEstimate": false, "batchOpen": false, "openfile": true,
        "savefile": true, "finalScore": true, "heatMap": false, "badMoves": true,
        "analyze-list": true, "refresh": true, "analyse": false, "tryPlay": true, "setMain": false,
        "backMain": true, "clearButton": false, "deleteMove": false, "move-rank": true, "move": false,
        "coords": false, "autoPlay": false, "show-detailed-toolbar-menu": true
    }})
    .to_string();
    std::fs::write(java.join("config.txt"), &source).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for key in [
        "ui.liveButton", "ui.kataEstimate", "ui.batchOpen", "ui.openfile", "ui.savefile", "ui.finalScore",
        "ui.heatMap", "ui.badMoves", "ui.analyze-list", "ui.refresh", "ui.analyse", "ui.tryPlay", "ui.setMain",
        "ui.backMain", "ui.clearButton", "ui.deleteMove", "ui.move-rank", "ui.move", "ui.coords", "ui.autoPlay",
    ] {
        let row = p.items.iter().find(|row| row.key == key).unwrap();
        assert_eq!((row.status, row.target), (ImportStatus::Imported, Some(ImportTarget::BottomButtons)), "{key}");
    }
    let row = item(&p.items, "ui.show-detailed-toolbar-menu");
    assert_eq!((row.status, row.reason), (ImportStatus::NotMigrated, Some(ImportReason::NotCarriedOver)));
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let expected = BottomButtonSettings {
        live: false, kata_estimate: false, batch_open: false, open_file: true, save_file: true,
        final_score: true, heat_map: false, bad_moves: Some(true), analyze_list: true, refresh: true,
        analyse: false, try_play: true, set_main: false, back_main: true, clear_board: false,
        delete_move: false, move_rank: true, move_numbers: false, coords: false, auto_play: false,
        // This product's own 远程算力 / 更新官方权重, with no Java key, keep their defaults.
        ..BottomButtonSettings::default()
    };
    assert_eq!(wb.config().bottom_buttons, expected);
    assert_eq!(saved_config(&product).bottom_buttons, expected);
}

#[test]
fn move_rect_and_click_review_import_by_value() {
    use lizzie_core::settings::MoveRect;
    // Config.showrect: 0 始终, 1 仅对局时, any other number 否 (ConfigDialog2.java:1215-1221).
    for (rect, expected) in [(0, MoveRect::Always), (2, MoveRect::Never), (7, MoveRect::Never)] {
        let tmp = tempfile::tempdir().unwrap();
        let java = tmp.path().join("java");
        std::fs::create_dir_all(&java).unwrap();
        let source = json!({"ui": {"show-move-rect": rect, "enable-click-review": true}}).to_string();
        std::fs::write(java.join("config.txt"), source).unwrap();
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        for (key, target) in [("ui.show-move-rect", ImportTarget::MoveRect), ("ui.enable-click-review", ImportTarget::ClickReview)] {
            let row = item(&p.items, key);
            assert_eq!((row.status, row.target), (ImportStatus::Imported, Some(target)), "{key}");
        }
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        let edit = &saved_config(&product).edit;
        assert_eq!((edit.move_rect, edit.click_review), (expected, true), "show-move-rect {rect}");
    }
}

#[test]
fn painting_color_imports_by_value() {
    use lizzie_core::settings::PaintingColor;
    // DrawPainting opens with 1 green, 2 red, anything else blue (DrawPainting.java:75-85).
    for (value, expected) in [(1, PaintingColor::Green), (2, PaintingColor::Red), (5, PaintingColor::Blue)] {
        let tmp = tempfile::tempdir().unwrap();
        let java = tmp.path().join("java");
        std::fs::create_dir_all(&java).unwrap();
        std::fs::write(java.join("config.txt"), json!({"ui": {"last-painting-color": value}}).to_string()).unwrap();
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        let row = item(&p.items, "ui.last-painting-color");
        assert_eq!((row.status, row.target), (ImportStatus::Imported, Some(ImportTarget::PaintingColor)), "{value}");
        wb.apply_java_import(p.id, &[], false, false, true, None)
            .unwrap()
            .unwrap();
        assert_eq!(saved_config(&product).edit.painting_color, expected, "last-painting-color {value}");
    }
}

#[test]
fn variation_tree_width_settings_import_by_value() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let source = json!({"ui": {"show-scroll-variation": false, "max-tree-width": 600, "ignore-out-of-width": true}});
    std::fs::write(java.join("config.txt"), source.to_string()).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    for key in ["ui.show-scroll-variation", "ui.max-tree-width", "ui.ignore-out-of-width"] {
        let row = item(&p.items, key);
        assert_eq!((row.status, row.target), (ImportStatus::Imported, Some(ImportTarget::VariationTree)), "{key}");
    }
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let d = &saved_config(&product).display;
    assert_eq!((d.scroll_variation, d.max_tree_width, d.ignore_out_of_width), (false, 600, true));
}

#[test]
fn teacher_settings_preserve_legacy_defaults_and_java_clamping() {
    use lizzie_core::api::CommentaryProvider;
    let temp = tempfile::tempdir().unwrap();
    let java = temp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), "{}").unwrap();
    let teacher = "# Java pre-provider settings\r\nbaseUrl=   \r\nmodel=example\\u002dmodel\r\nteacher.rankMode=d\r\nteacher.rankNum=99\r\nteacher.styleIndex=-8\r\nteacher.densityIndex=9\r\nteacher.paceIndex=invalid\r\nteacher.variationIndex=-1\r\n";
    std::fs::write(java.join("teacher.properties"), teacher).unwrap();
    let mut wb = workbench(&temp.path().join("product"), Recorder::default());
    let preview = preview(&mut wb, &java);
    let item = preview.items.iter().find(|item| item.key == "file:teacher.properties").unwrap();
    assert_eq!((item.status, item.target, item.credential), (ImportStatus::Imported, Some(ImportTarget::Commentary), false));
    assert!(preview.commentary_credential.is_none());
    wb.apply_java_import(preview.id, &[], false, false, false, None).unwrap().unwrap();
    let settings = &wb.config().commentary;
    assert_eq!(settings.provider, CommentaryProvider::ApiKey);
    assert_eq!(settings.base_url, "https://api.openai.com/v1");
    assert_eq!(settings.model, "example-model");
    assert_eq!((settings.preferences.rank_mode.as_str(), settings.preferences.rank_num), ("d", 9));
    assert_eq!((settings.preferences.style_index, settings.preferences.density_index, settings.preferences.pace_index, settings.preferences.variation_index), (0, 2, 1, 0));
    assert_eq!(std::fs::read_to_string(java.join("teacher.properties")).unwrap(), teacher);
}

#[test]
fn explicit_provider_does_not_inherit_the_legacy_openai_address() {
    use lizzie_core::api::CommentaryProvider;
    let temp = tempfile::tempdir().unwrap();
    let java = temp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), "{}").unwrap();
    std::fs::write(java.join("teacher.properties"), "provider=CHATGPT\nbaseUrl=\nmodel=\nteacher.rankMode=invalid\nteacher.rankNum=not-an-int\n").unwrap();
    let candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
    let settings = candidate.mapped.commentary.as_ref().unwrap();
    assert_eq!(settings.provider, CommentaryProvider::ChatGpt);
    assert!(settings.base_url.is_empty() && settings.model.is_empty());
    assert_eq!((settings.preferences.rank_mode.as_str(), settings.preferences.rank_num), ("k", 5));
    let session = candidate.items.iter().find(|item| item.key == "credential:chatgpt-session").unwrap();
    assert_eq!((session.status, session.reason), (ImportStatus::NotMigrated, Some(ImportReason::Credential)));
}

#[test]
fn legacy_commentary_key_is_a_separate_unconfirmed_choice_and_never_enters_core_state() {
    const KEY: &str = "private-legacy-commentary-key";
    let temp = tempfile::tempdir().unwrap();
    let java = temp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), "{}").unwrap();
    let teacher = format!("model=example\nrememberApiKey=true\napiKey={KEY}\n");
    std::fs::write(java.join("teacher.properties"), &teacher).unwrap();
    let mut wb = workbench(&temp.path().join("product"), Recorder::default());
    let preview = preview(&mut wb, &java);
    let choice = preview.commentary_credential.as_ref().unwrap();
    assert_eq!(choice.source, "teacher.properties");
    assert_eq!(choice.base_url, "https://api.openai.com/v1");
    assert!(wb.java_commentary_import(preview.id + 1).is_none());
    assert!(!serde_json::to_string(&preview).unwrap().contains(KEY));
    let report = wb.apply_java_import(preview.id, &[], false, false, false, None).unwrap().unwrap();
    let item = report.items.iter().find(|item| item.key == "credential:commentary-api-key").unwrap();
    assert_eq!((item.status, item.reason), (ImportStatus::NotMigrated, Some(ImportReason::CredentialNotConfirmed)));
    assert!(!wb.config().commentary.remember_api_key);
    assert!(wb.java_commentary_import(preview.id).is_none());
    for text in [serde_json::to_string(&report).unwrap(), serde_json::to_string(wb.config()).unwrap(), serde_json::to_string(&wb.inspect()).unwrap()] {
        assert!(!text.contains(KEY));
    }
    assert_eq!(std::fs::read_to_string(java.join("teacher.properties")).unwrap(), teacher);
    let command: lizzie_core::api::Command = serde_json::from_value(json!({"type":"ApplyJavaImport", "preview":1, "copy_credentials":[], "replace":false, "recovery":null})).unwrap();
    assert!(matches!(command, lizzie_core::api::Command::ApplyJavaImport { copy_commentary_key: false, .. }));
}

#[test]
fn remembered_commentary_key_selection_does_not_share_engine_credential_consent() {
    let temp = tempfile::tempdir().unwrap();
    let java = temp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), "{}").unwrap();
    std::fs::write(java.join("teacher.properties"), "baseUrl=https://provider.example/v1\nmodel=example\nrememberApiKey=true\n").unwrap();
    let mut candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
    assert!(candidate.commentary_credential.is_none());
    // The platform adapter supplies only the fact that a readable secure-store key exists.
    candidate.set_commentary_credential("secure-store");
    let items = candidate.items_after(&candidate.credential_engines(), true, true);
    let credential = items.iter().find(|item| item.key == "credential:commentary-api-key").unwrap();
    assert_eq!(credential.reason, Some(ImportReason::CredentialNotConfirmed));
    assert_eq!(candidate.commentary_credential.unwrap().source, "secure-store");
}

#[test]
fn java_remembering_its_key_in_the_credential_store_is_told_to_the_adapter() {
    let temp = tempfile::tempdir().unwrap();
    let java = temp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), "{}").unwrap();
    // TeacherSettings.load: Boolean.parseBoolean, and a legacy plain-text key turns remembering off.
    for (teacher, remembered) in [
        ("baseUrl=https://provider.example/v1\nrememberApiKey=TRUE\n", true),
        ("baseUrl=https://provider.example/v1\nrememberApiKey=false\n", false),
        ("baseUrl=https://provider.example/v1\n", false),
        ("baseUrl=https://provider.example/v1\nrememberApiKey=true\napiKey=legacy\n", false),
    ] {
        std::fs::write(java.join("teacher.properties"), teacher).unwrap();
        let candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
        assert_eq!(candidate.commentary_key_remembered, remembered, "{teacher:?}");
        // Remembering here still waits for the confirmed copy.
        assert!(!candidate.mapped.commentary.as_ref().unwrap().remember_api_key);
    }
}

#[test]
fn imported_commentary_settings_remember_nothing_until_a_key_is_copied() {
    let temp = tempfile::tempdir().unwrap();
    let java = temp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), "{}").unwrap();
    std::fs::write(java.join("teacher.properties"), "provider=API_KEY\nbaseUrl=https://provider.example/v1\nmodel=example\nrememberApiKey=true\n").unwrap();
    let mut wb = workbench(&temp.path().join("product"), Recorder::default());
    let preview = preview(&mut wb, &java);
    wb.apply_java_import(preview.id, &[], false, false, false, None).unwrap().unwrap();
    let settings = &wb.config().commentary;
    assert_eq!((settings.base_url.as_str(), settings.model.as_str()), ("https://provider.example/v1", "example"));
    // Only a confirmed, successful copy into this client's credential store turns remembering on.
    assert!(!settings.remember_api_key);
}

fn cloud_java(root: &Path, remote: serde_json::Value) -> PathBuf {
    let java = root.join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("local-engine"), "fixture").unwrap();
    std::fs::write(java.join("config.txt"), json!({
        "ui": { "autoload-empty": true, "last-engine": 2, "default-engine": 2 },
        "leelaz": {
            "remote-compute": remote,
            "engine-settings-list": [
                { "id": "local", "name": "Local", "command": "./local-engine gtp" },
                { "id": "zhizi", "name": "Cloud", "command": "remote-compute://zhizi", "useJavaSSH": true },
                { "id": "custom", "name": "Custom", "command": "remote-compute://custom-websocket", "isDefault": true },
            ],
        },
    }).to_string()).unwrap();
    java
}

#[test]
fn cloud_markers_map_before_local_or_ssh_launch_and_keep_engine_selection() {
    use lizzie_core::cloud::{DiscoverySource, Provider};
    use lizzie_core::engine::cloud::CloudProvider;
    let temp = tempfile::tempdir().unwrap();
    let java = cloud_java(temp.path(), json!({
        "provider": "custom", "zhizi-identifier": "account@example.invalid",
        "zhizi-args": "--gpu-type 3x --kata-weight 10b512t",
        "custom-remote-code": "复制 ＷＳＳ：／／example.invalid／analysis 更多文字",
        "zhizi-catalog-updated-at": 1234,
        "zhizi-engine-catalog": {
            "serverVersion": "java-cache", "defaultKataWeight": "10b512t",
            "supportKataWeights": [{ "name": "test-weight", "description": "saved weight", "source": "CACHED_LEGACY" }],
        },
    }));
    let before = snapshot(&java);
    let mut wb = workbench(&temp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    assert!(p.engines.iter().all(|engine| engine.problems.is_empty()));
    assert!(p.engines.iter().all(|engine| !engine.credential));
    wb.apply_java_import(p.id, &[], false, false, false, None).unwrap().unwrap();
    let config = wb.config();
    assert_eq!(config.cloud.provider, Provider::Custom);
    assert_eq!(config.cloud.custom_url, "WSS://example.invalid/analysis");
    assert_eq!(config.cloud.catalog_updated_at, 1234);
    assert!(config.cloud.catalog.weights.iter().any(|weight| weight.name == "test-weight" && weight.source == DiscoverySource::CachedLegacy));
    assert_eq!(config.engine.last_engine.as_deref(), Some("custom"));
    assert!(config.engine.engines[2].is_default);
    assert!(config.engine.engines[0].cloud.is_none());
    let cloud = &config.engine.engines[1];
    assert!(cloud.ssh.is_none());
    assert_eq!(cloud.command, "remote-compute://zhizi");
    assert_eq!(cloud.cloud.as_ref().unwrap().provider, CloudProvider::Zhizi);
    assert_eq!(cloud.cloud.as_ref().unwrap().args, config.cloud.args);
    assert_eq!(config.engine.engines[2].cloud.as_ref().unwrap().url, config.cloud.custom_url);
    assert_eq!(snapshot(&java), before);
}

#[test]
fn cloud_secrets_have_independent_availability_and_never_enter_preview_or_core_state() {
    const TOKEN: &str = "CLOUD-TOKEN-SECRET";
    const PASSWORD: &str = "päss";
    const ENCODED: &str = "cMOkc3M=";
    let temp = tempfile::tempdir().unwrap();
    let java = cloud_java(temp.path(), json!({
        "provider": "zhizi", "zhizi-identifier": "user@example.invalid",
        "zhizi-account-token": TOKEN, "zhizi-password-v1": ENCODED,
        "remember-zhizi-token": true, "remember-zhizi-password": true,
    }));
    let before = snapshot(&java);
    let candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
    let debug = format!("{candidate:?}");
    let choices = candidate.cloud_credentials.as_ref().unwrap();
    assert!(choices.token && choices.password);
    let mut wb = workbench(&temp.path().join("product"), Recorder::default());
    let p = wb.preview_java_import(candidate);
    assert!(wb.java_cloud_import(p.id + 1).is_none());
    let (_, settings, availability) = wb.java_cloud_import(p.id).unwrap();
    assert_eq!(availability.identifier, settings.identifier);
    // These source reads correspond to independent shell checkboxes, not per-engine consent.
    assert_eq!(java_import::read_java_cloud_secret(&java, false).as_deref(), Some(TOKEN));
    assert_eq!(java_import::read_java_cloud_secret(&java, true).as_deref(), Some(PASSWORD));
    let report = wb.apply_java_import(p.id, &[0, 1, 2], false, false, false, None).unwrap().unwrap();
    assert!(!wb.config().cloud.remember_token && !wb.config().cloud.remember_password);
    for key in ["credential:cloud-token", "credential:cloud-password"] {
        assert_eq!(item(&report.items, key).reason, Some(ImportReason::CredentialNotConfirmed));
    }
    for text in [debug, serde_json::to_string(&p).unwrap(), serde_json::to_string(&report).unwrap(), serde_json::to_string(wb.config()).unwrap()] {
        for secret in [TOKEN, PASSWORD, ENCODED] { assert!(!text.contains(secret)); }
    }
    assert!(wb.java_cloud_import(p.id).is_none());
    assert_eq!(snapshot(&java), before);
}

#[test]
fn custom_cloud_url_requires_engine_consent_including_top_level_settings() {
    let temp = tempfile::tempdir().unwrap();
    let url = "wss://example.invalid/analysis?accessCode=CUSTOM-URL-SECRET";
    let java = cloud_java(temp.path(), json!({ "provider": "custom", "custom-remote-code": url }));
    let candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
    assert!(!format!("{candidate:?}").contains("CUSTOM-URL-SECRET"));
    assert_eq!(candidate.credential_engines(), vec![2]);
    let mut wb = workbench(&temp.path().join("product"), Recorder::default());
    let p = wb.preview_java_import(candidate);
    assert!(!serde_json::to_string(&p).unwrap().contains("CUSTOM-URL-SECRET"));
    let report = wb.apply_java_import(p.id, &[1], false, false, false, None).unwrap().unwrap();
    assert_eq!(wb.config().engine.engines.len(), 2);
    assert!(wb.config().cloud.custom_url.is_empty());
    assert!(wb.config().engine.last_engine.is_none());
    assert_eq!(item(&report.items, "leelaz.remote-compute.custom-remote-code").reason, Some(ImportReason::CredentialNotConfirmed));
    assert!(!serde_json::to_string(&report).unwrap().contains("CUSTOM-URL-SECRET"));
    let p = preview(&mut wb, &java);
    let report = wb.apply_java_import(p.id, &[2], false, false, true, None).unwrap().unwrap();
    assert_eq!(wb.config().cloud.custom_url, url);
    assert_eq!(wb.config().engine.engines[2].cloud.as_ref().unwrap().url, url);
    assert_eq!(wb.config().engine.last_engine.as_deref(), Some("custom"));
    assert!(!serde_json::to_string(&report).unwrap().contains("CUSTOM-URL-SECRET"));
}

#[test]
fn native_cloud_availability_does_not_select_the_other_secret_and_defaults_are_java_defaults() {
    let temp = tempfile::tempdir().unwrap();
    let java = cloud_java(temp.path(), json!({ "zhizi-identifier": "user@example.invalid", "zhizi-catalog-updated-at": -9 }));
    let mut candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
    candidate.set_cloud_credential_available(true);
    candidate.set_cloud_credential_available(true);
    assert_eq!(candidate.items.iter().filter(|item| item.key == "credential:cloud-password").count(), 1);
    assert!(!candidate.cloud_credentials.as_ref().unwrap().token);
    assert!(candidate.cloud_credentials.as_ref().unwrap().password);
    let (config, _) = candidate.mapped.apply(&Config::default(), &Persisted::default(), &[], false, false, Language::ZhCn);
    assert_eq!(config.cloud.provider, lizzie_core::cloud::Provider::Local);
    assert_eq!(config.cloud.args, lizzie_core::cloud::VIP_ARGS);
    assert_eq!(config.cloud.catalog_updated_at, 0);
    assert_eq!(config.cloud.catalog, lizzie_core::cloud::Catalog::default());
    std::fs::write(java.join("config.txt"), json!({"leelaz":{"remote-compute":{"zhizi-password-v1":"%%%invalid"}}}).to_string()).unwrap();
    assert!(java_import::read_java_cloud_secret(&java, true).is_none());
}

#[test]
fn rejected_cloud_replacement_and_failed_transaction_leave_java_and_current_state_unchanged() {
    let temp = tempfile::tempdir().unwrap();
    let java = cloud_java(temp.path(), json!({ "provider": "zhizi", "zhizi-identifier": "new-account" }));
    std::fs::write(java.join("persist"), json!({"filesystem":{"last-folder":"/imported-games"}}).to_string()).unwrap();
    let before_java = snapshot(&java);
    let product = temp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    // The guide is finished: the settings are the user's own.
    wb.set_onboarding(Onboarding::Completed).unwrap();
    wb.set_play_sound(false).unwrap();
    let before = wb.config().clone();
    let before_disk = std::fs::read(storage(&product).config_file).unwrap();
    let p = preview(&mut wb, &java);
    assert!(p.replaces.contains(&ImportTarget::Cloud));
    assert_eq!(wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(), Err(IMPORT_NEEDS_REPLACE));
    assert_eq!(wb.config(), &before);
    std::fs::create_dir_all(storage(&product).persist_file.join("blocker")).unwrap();
    assert!(wb.apply_java_import(p.id, &[], false, false, true, None).is_err());
    assert_eq!(wb.config(), &before);
    assert_eq!(std::fs::read(storage(&product).config_file).unwrap(), before_disk);
    assert!(wb.java_cloud_import(p.id).is_some());
    assert_eq!(snapshot(&java), before_java);
}

#[test]
fn remembered_cloud_choices_are_metadata_only_and_shell_staging_is_preview_scoped() {
    let temp = tempfile::tempdir().unwrap();
    let java = cloud_java(temp.path(), json!({
        "zhizi-identifier": "native-account", "remember-zhizi-token": true, "remember-zhizi-password": false,
    }));
    let candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
    let availability = candidate.cloud_credentials.as_ref().unwrap();
    assert!(availability.token && !availability.password);
    assert!(java_import::read_java_cloud_secret(&java, false).is_none());
    let mut wb = workbench(&temp.path().join("product"), Recorder::default());
    let p = wb.preview_java_import(candidate);
    assert!(!wb.stage_java_cloud_preferences(p.id + 1, true, true));
    assert!(!wb.config().cloud.remember_token);
    assert!(wb.stage_java_cloud_preferences(p.id, true, false));
    assert!(!wb.config().cloud.remember_token, "staging never changes live settings");
    wb.apply_java_import(p.id, &[], false, false, false, None).unwrap().unwrap();
    assert!(wb.config().cloud.remember_token && !wb.config().cloud.remember_password);
    assert!(!wb.stage_java_cloud_preferences(p.id, false, false));
}

#[test]
fn cloud_marker_without_remote_settings_uses_fixed_java_defaults() {
    let temp = tempfile::tempdir().unwrap();
    let java = temp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), json!({
        "ui": { "autoload-last": true, "last-engine": 0 },
        "leelaz": { "engine-settings-list": [{"id":"cloud-only","command":"remote-compute://zhizi","isDefault":true}] },
    }).to_string()).unwrap();
    let candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
    assert!(candidate.engines[0].problems.is_empty());
    assert!(!candidate.cloud_credentials.as_ref().unwrap().token);
    let (config, _) = candidate.mapped.apply(&Config::default(), &Persisted::default(), &[], false, false, Language::ZhCn);
    assert_eq!(config.cloud, lizzie_core::cloud::CloudSettings::default());
    assert_eq!(config.engine.startup, EngineStartup::Last);
    assert_eq!(config.engine.last_engine.as_deref(), Some("cloud-only"));
    assert!(config.engine.engines[0].is_default);
    assert_eq!(config.engine.engines[0].cloud.as_ref().unwrap().args, lizzie_core::cloud::VIP_ARGS);
}

// ---------------------------------------------------------------- layouts brought over

/// A Java folder holding only `config.txt`'s `ui` values `ui` (and `persist`'s `ui-persist`
/// values `persist`, when given).
fn layout_java(root: &Path, ui: serde_json::Value, persist: Option<serde_json::Value>) -> PathBuf {
    let java = root.join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), json!({ "ui": ui }).to_string()).unwrap();
    match persist {
        Some(p) => std::fs::write(java.join("persist"), json!({ "ui-persist": p }).to_string()).unwrap(),
        None => {
            let _ = std::fs::remove_file(java.join("persist"));
        }
    }
    java
}

/// A workbench whose settings are the user's own (the first-use guide finished).
fn settled(product: &Path) -> Workbench {
    let mut wb = workbench(product, Recorder::default());
    wb.set_onboarding(Onboarding::Completed).unwrap();
    wb
}

/// The settings and window state files, to show a refusal leaves them as they were.
fn product_files(product: &Path) -> (Vec<u8>, Option<Vec<u8>>) {
    let s = storage(product);
    (std::fs::read(&s.config_file).unwrap(), std::fs::read(&s.persist_file).ok())
}

/// 胜率 on top of the left column with 选点列表 beside it: an 排列 默认 can use.
fn arrangement() -> lizzie_core::settings::PanelArrangement {
    use lizzie_core::settings::{ArrangeablePanel as P, ArrangedPanel, PanelArrangement};
    let column = |panels: &[(P, f64)]| panels.iter().map(|&(panel, weight)| ArrangedPanel { panel, weight }).collect();
    PanelArrangement {
        left: column(&[(P::Winrate, 2.0), (P::Captured, 1.0), (P::CandidateList, 1.5), (P::SubBoard, 3.0)]),
        right: column(&[(P::VariationGraph, 1.0), (P::Comment, 0.75)]),
    }
}

/// Java's 自定义布局 1 written over a custom layout the user renamed: the preview offers the
/// replacement (the import writes Java's name), a refusal keeps the name, the files and the
/// current layout; a confirmed import writes what the preview said, keeping the layout's id.
#[test]
fn a_renamed_custom_layout_the_import_would_rename_needs_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let slot = json!({ "show-subboard": true, "show-comment": true, "board-position-proportion": 5 });
    let java = layout_java(tmp.path(), json!({ "custom-layout-1": slot }), None);
    let product = tmp.path().join("product");
    let mut wb = settled(&product);
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = wb.view(false).settings.layouts;
    let id = s.custom[0].id;
    let mut draft = lizzie_core::layout::LayoutsDraft {
        built_in: s.built_in.into_iter().map(|b| b.definition).collect(),
        custom: s.custom,
        selected: s.current,
        close_float_main: false,
    };
    draft.custom[0].name = "我的布局".into();
    wb.save_layouts(draft).unwrap();
    let files = product_files(&product);
    let before = wb.view(false).settings.layouts;

    let p = preview(&mut wb, &java);
    assert_eq!(p.replaces, [ImportTarget::WorkbenchPanels]);
    assert_eq!(wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(), Err(IMPORT_NEEDS_REPLACE));
    assert_eq!(product_files(&product), files);
    assert_eq!(wb.view(false).settings.layouts, before);

    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = wb.view(false).settings.layouts;
    assert_eq!((s.custom.len(), s.custom[0].id, s.custom[0].name.as_str()), (1, id, "自定义布局 1"));
    assert_eq!(s.current, before.current);
}

/// Java panel flags alone make Java's 默认模式 the current layout: the preview offers that switch
/// (ExtraMode) as it does for a Java mode; a refusal keeps the current layout and the files.
#[test]
fn an_import_switching_the_current_layout_without_a_mode_needs_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let java = layout_java(tmp.path(), json!({ "show-comment": true }), None);
    let product = tmp.path().join("product");
    let mut wb = settled(&product);
    wb.apply_layout(LayoutId::BuiltIn(Format::Thinking)).unwrap();
    let files = product_files(&product);
    let before = wb.view(false).settings.layouts;

    let p = preview(&mut wb, &java);
    assert!(p.replaces.contains(&ImportTarget::ExtraMode), "{:?}", p.replaces);
    assert_eq!(wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(), Err(IMPORT_NEEDS_REPLACE));
    assert_eq!(product_files(&product), files);
    assert_eq!(wb.view(false).settings.layouts, before);

    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(wb.view(false).settings.layouts.current, LayoutId::BuiltIn(Format::Default));
    assert_eq!(saved_config(&product).layouts.current, LayoutId::BuiltIn(Format::Default));
}

/// Java's 浮动棋盘 made current by the import shows its board as applying 浮动棋盘 does: the
/// floating main board opens even though Java's file does not say it was showing.
#[test]
fn an_imported_float_board_mode_opens_the_floating_main_board() {
    for mode in [json!(8), json!("Float_Board")] {
        let tmp = tempfile::tempdir().unwrap();
        let java = layout_java(tmp.path(), json!({ "extra-mode": mode }), None);
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        assert!(!wb.view(false).settings.panels.showing_independent_main);
        let p = preview(&mut wb, &java);
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
        let s = wb.view(false).settings;
        assert_eq!(s.layouts.current, LayoutId::BuiltIn(Format::FloatBoard), "{mode}");
        assert!(s.panels.showing_independent_main, "{mode}");
        drop(wb);
        let s = workbench(&product, Recorder::default()).view(false).settings;
        assert!(s.panels.showing_independent_main, "{mode}");
    }
}

/// 浮动棋盘 already current with its floating main board closed: importing Java's 浮动棋盘 mode
/// alone opens that board, so the preview offers it (ExtraMode); a refusal keeps the board closed
/// and the files, a confirmation opens it, and a restart shows the same.
#[test]
fn an_imported_float_board_mode_over_a_closed_float_board_needs_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let product = tmp.path().join("product");
    let mut wb = settled(&product);
    wb.apply_layout(LayoutId::BuiltIn(Format::FloatBoard)).unwrap();
    drop(wb);
    let mut config = saved_config(&product);
    config.panels.showing_independent_main = false;
    lizzie_core::settings::save_json(&storage(&product).config_file, &config).unwrap();
    let mut wb = workbench(&product, Recorder::default());
    let s = wb.view(false).settings;
    assert!(s.layouts.current == LayoutId::BuiltIn(Format::FloatBoard) && !s.panels.showing_independent_main);
    let files = product_files(&product);

    let java = layout_java(tmp.path(), json!({ "extra-mode": 8 }), None);
    let p = preview(&mut wb, &java);
    assert!(p.replaces.contains(&ImportTarget::ExtraMode), "{:?}", p.replaces);
    assert_eq!(wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(), Err(IMPORT_NEEDS_REPLACE));
    assert_eq!(product_files(&product), files);
    assert!(!wb.view(false).settings.panels.showing_independent_main);

    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = wb.view(false).settings;
    assert!(s.layouts.current == LayoutId::BuiltIn(Format::FloatBoard) && s.panels.showing_independent_main);
    drop(wb);
    assert!(workbench(&product, Recorder::default()).view(false).settings.panels.showing_independent_main);
}

/// An import bringing only Java's mode keeps the panels the user gave that built-in layout; panel
/// flags Java does bring map as Java showed them (四方图 hides the comment, the classic flag the
/// status lines in any mode).
#[test]
fn an_imported_mode_keeps_the_panels_java_did_not_bring() {
    use lizzie_core::settings::WorkbenchPanel;
    let tmp = tempfile::tempdir().unwrap();
    let product = tmp.path().join("product");
    let mut wb = settled(&product);
    wb.apply_layout(LayoutId::BuiltIn(Format::FourSub)).unwrap();
    wb.toggle_panel(WorkbenchPanel::Comment).unwrap();
    wb.toggle_panel(WorkbenchPanel::Status).unwrap();
    let mine = wb.view(false).settings.layouts.definition.panels;
    assert!(mine.comment && !mine.status);
    wb.apply_layout(LayoutId::BuiltIn(Format::Default)).unwrap();

    let java = layout_java(tmp.path(), json!({ "extra-mode": "Four_Sub" }), None);
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let s = wb.view(false).settings.layouts;
    assert_eq!((s.current, s.definition.panels), (LayoutId::BuiltIn(Format::FourSub), mine));

    let java = layout_java(tmp.path(), json!({ "extra-mode": "Four_Sub", "show-comment": true, "show-status": true }), None);
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let d = wb.view(false).settings.layouts.definition;
    assert!(!d.panels.comment && d.panels.status);

    let java = layout_java(tmp.path(), json!({ "extra-mode": 8, "is-classic-mode": true, "show-status": true }), None);
    let p = preview(&mut wb, &java);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let d = wb.view(false).settings.layouts.definition;
    assert_eq!(d.format, Format::FloatBoard);
    assert!(!d.panels.status);
}

/// Java's panel sizes take the place of the target layout's 排列 (Java has none): with an 排列
/// that is a replacement to confirm even when the sizes are equal; a refusal keeps the 排列; a
/// confirmed import clears it, also after a restart.
#[test]
fn imported_sizes_clear_an_arrangement_only_after_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let product = tmp.path().join("product");
    let mut wb = settled(&product);
    wb.set_panel_arrangement(Some(arrangement())).unwrap();
    let sizes = wb.view(false).settings.layouts.definition.sizes;
    let java = layout_java(tmp.path(), json!({}), Some(json!({ "board-postion-propotion": sizes.board_position_proportion })));
    let files = product_files(&product);

    let p = preview(&mut wb, &java);
    assert_eq!(p.replaces, [ImportTarget::PanelSizes]);
    assert_eq!(wb.apply_java_import(p.id, &[], false, false, false, None).unwrap(), Err(IMPORT_NEEDS_REPLACE));
    assert_eq!(product_files(&product), files);
    assert_eq!(wb.view(false).settings.layouts.definition.arrangement, Some(arrangement()));

    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let d = wb.view(false).settings.layouts.definition;
    assert_eq!((d.arrangement, d.sizes), (None, sizes));
    drop(wb);
    let s = workbench(&product, Recorder::default()).view(false).settings.layouts;
    assert_eq!((s.current, s.definition.arrangement, s.definition.sizes), (LayoutId::BuiltIn(Format::Default), None, sizes));
}

/// Without Java panel sizes the target layout's 排列 stays, also after a restart.
#[test]
fn an_import_without_sizes_keeps_the_arrangement() {
    let tmp = tempfile::tempdir().unwrap();
    let product = tmp.path().join("product");
    let mut wb = settled(&product);
    wb.set_panel_arrangement(Some(arrangement())).unwrap();
    let java = layout_java(tmp.path(), json!({ "extra-mode": 0, "show-status": false }), None);
    let p = preview(&mut wb, &java);
    assert!(!p.replaces.contains(&ImportTarget::PanelSizes), "{:?}", p.replaces);
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let d = wb.view(false).settings.layouts.definition;
    assert_eq!((d.arrangement.clone(), d.panels.status), (Some(arrangement()), false));
    drop(wb);
    let d = workbench(&product, Recorder::default()).view(false).settings.layouts.definition;
    assert_eq!((d.arrangement, d.panels.status), (Some(arrangement()), false));
}

/// 精析设置's command is tied to the engine entry 选择引擎 made it from only while that entry makes
/// it: an import that brings the entry back unchanged keeps the tie, one that brings another
/// engine under the same id ends it, as saving the entry as another engine does.
#[test]
fn an_engine_imported_again_as_another_engine_is_no_longer_the_analysis_commands_entry() {
    use lizzie_core::settings::AnalysisEngineSettings;
    let tmp = tempfile::tempdir().unwrap();
    let java = java_dir(tmp.path());
    std::fs::write(java.join("engines/other-engine"), "x").unwrap();
    let write = |program: &str| {
        let config = json!({ "leelaz": { "engine-settings-list": [{
            "id": "java-1",
            "name": "Engine",
            "command": format!("engines/{program} gtp -config cfg/gtp.cfg -model weights/model.bin.gz"),
        }] } });
        std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    };
    let import = |wb: &mut Workbench| {
        let p = preview(wb, &java);
        wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    };
    let source = |wb: &Workbench| wb.config().analysis_engine.command_source.clone();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    write("fake-katago");
    import(&mut wb);
    let id = wb.config().engine.engines[0].id.clone();
    let made = wb.generate_analysis_command(Some(&id)).unwrap().command;
    let chosen = AnalysisEngineSettings {
        command: made.clone(),
        command_source: Some(id.clone()),
        ..wb.config().analysis_engine.clone()
    };
    wb.save_analysis_engine_settings(chosen, "", true).unwrap().unwrap();
    assert_eq!(source(&wb), Some(id.clone()));

    // The same engine again: still the command's entry.
    import(&mut wb);
    assert_eq!(source(&wb), Some(id.clone()));

    // Another engine under the same id: the command stays, and is of no entry from then on.
    write("other-engine");
    import(&mut wb);
    assert_eq!(wb.config().engine.engines[0].id, id);
    assert_eq!(wb.config().analysis_engine.command, made);
    assert_eq!(source(&wb), None);
    assert_eq!(saved_config(&product).analysis_engine.command_source, None);
}
