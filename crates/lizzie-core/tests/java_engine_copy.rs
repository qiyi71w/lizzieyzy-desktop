//! Copying the LizzieYzy Next (Java) engine files during a settings import, through the public
//! import operations: the preview offers the copy with its size, the copy runs off the workbench
//! with progress and a stop, and applying puts the files in place with the settings, the engine
//! commands naming the copies in the settings file's relative form. Java's files are only read.

#[path = "support/folder_tasks.rs"]
mod folder_tasks;
#[path = "support/journal.rs"]
mod journal;
#[path = "support/move_files.rs"]
mod move_files;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use lizzie_core::api::{ConfigChange, EngineProblem, ImportReportView, JavaEngineFiles};
use lizzie_core::engine::gtp::{split_command, LaunchSpec};
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::java_import::{self, engine_files, JavaSource};
use lizzie_core::resources::{Catalog, ResourceStore};
use lizzie_core::settings::{self, Onboarding, Storage};
use lizzie_core::workbench::{Workbench, SETTINGS_SAVE_FAILED};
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
    let mut wb = Workbench::new(storage(dir), Some("en-US"), Box::new(launcher), Vec::new());
    wb.set_onboarding(Onboarding::Completed).unwrap();
    // The log's thread has made the data folder: no snapshot meets it halfway.
    assert!(wb.diagnostics().flush());
    wb
}

/// KataGo's GTP config as LizzieYzy Next (Java) ships it (`engines/katago/configs/gtp.cfg` of the
/// release `next-2026-10-01.1`).
const JAVA_GTP: &[u8] = include_bytes!("fixtures/java_katago/gtp.cfg");
/// The analysis config template of Java B2 (`src/main/resources/katago/analysis_example.cfg`),
/// also this program's own template.
const JAVA_ANALYSIS: &[u8] = include_bytes!("../src/resources/analysis_example.cfg");

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn s(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A Java work directory whose engines use its bundled KataGo layout, with files outside it too:
/// 0 `Kata GTP` (relative paths, the shipped gtp.cfg), 1 `Kata analysis` (absolute paths, the
/// shipped analysis config written with CRLF), 2 `Kata mine` (a changed config), 3 `Outside`
/// (program and weight outside the Java folders, the changed config inside), 4 `Elsewhere`
/// (nothing in the Java folders).
fn java_fixture(root: &Path) -> PathBuf {
    let java = root.join("Lizzie Next");
    let program = java.join("engines/katago/linux-x64/katago");
    write(&program, b"#!/bin/sh\necho katago\n");
    write(&java.join("engines/katago/linux-x64/libz.so.1"), b"library");
    write(&java.join("engines/katago/linux-x64/docs/readme.txt"), b"readme");
    write(&java.join("engines/katago/configs/gtp.cfg"), JAVA_GTP);
    let crlf = String::from_utf8(JAVA_ANALYSIS.to_vec()).unwrap().replace('\n', "\r\n");
    write(&java.join("engines/katago/configs/analysis.cfg"), crlf.as_bytes());
    write(&java.join("configs/mine.cfg"), b"numSearchThreads = 3\n");
    write(&java.join("weights/net.bin.gz"), b"a weight of my own");
    let outside = root.join("outside");
    write(&outside.join("katago-other"), b"other");
    write(&outside.join("far.bin.gz"), b"far weight");
    let config = json!({ "ui": { "autoload-default": true }, "leelaz": { "engine-settings-list": [
        { "name": "Kata GTP", "isDefault": true, "command": "engines/katago/linux-x64/katago gtp -model weights/net.bin.gz -config engines/katago/configs/gtp.cfg" },
        { "name": "Kata analysis", "command": format!("\"{}\" analysis -model \"{}\" -config \"{}\"",
            s(&program), s(&java.join("weights/net.bin.gz")), s(&java.join("engines/katago/configs/analysis.cfg"))) },
        { "name": "Kata mine", "command": "engines/katago/linux-x64/katago gtp -model weights/net.bin.gz -config configs/mine.cfg" },
        { "name": "Outside", "command": format!("\"{}\" gtp -model \"{}\" -config \"{}\"",
            s(&outside.join("katago-other")), s(&outside.join("far.bin.gz")), s(&java.join("configs/mine.cfg"))) },
        { "name": "Elsewhere", "command": format!("\"{}\" gtp -model \"{}\"", s(&outside.join("katago-other")), s(&outside.join("far.bin.gz"))) },
    ] } });
    write(&java.join("config.txt"), config.to_string().as_bytes());
    java
}

/// Every file below `dir` with its bytes (nothing when it does not exist). A held `.lock`, which
/// Windows does not let anyone read, counts as empty. The daily log is left out: its own thread
/// writes it at any time.
fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for e in entries {
            let p = e.unwrap().path();
            if p.ends_with("data/logs") { continue; }
            if p.is_dir() {
                out.push((p.clone(), Vec::new()));
                stack.push(p);
            } else {
                let bytes = std::fs::read(&p).unwrap_or_else(|e| {
                    assert!(p.ends_with(".lock"), "{}: {e}", p.display());
                    Vec::new()
                });
                out.push((p, bytes));
            }
        }
    }
    out.sort();
    out
}

fn size_of(paths: &[PathBuf]) -> u64 {
    paths.iter().map(|p| std::fs::metadata(p).unwrap().len()).sum()
}

fn preview(wb: &mut Workbench, java: &Path) -> lizzie_core::api::ImportPreviewView {
    wb.preview_java_import(java_import::read(&JavaSource::new(java, None)).unwrap())
}

/// Copies the engine files of preview `id` and applies it; the progress reported along the way.
fn import_with_copy(wb: &mut Workbench, id: u64) -> (ImportReportView, Vec<(u64, u64)>) {
    let job = wb.java_engine_copy(id, &[]).unwrap().expect("engines to copy");
    assert_eq!(folder_tasks::in_the_way(wb), [lizzie_core::api::FolderTask::Import]);
    let mut progress = Vec::new();
    let staged = job.run(|done, total| progress.push((done, total)));
    assert!(wb.finish_java_engine_copy(id, staged).unwrap());
    let report = wb.apply_java_import(id, &[], false, false, true, None).unwrap().unwrap();
    (report, progress)
}

fn saved_commands(product: &Path) -> Vec<String> {
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(storage(product).config_file).unwrap()).unwrap();
    raw["engine"]["engines"].as_array().unwrap().iter().map(|e| e["command"].as_str().unwrap().to_string()).collect()
}

fn read_back_commands(product: &Path) -> Vec<String> {
    let st = storage(product);
    settings::load_config(&st.config_file, &st.resources_dir).config.engine.engines.into_iter().map(|e| e.command).collect()
}

/// `command` with `/` for every `\`: the settings file keeps `{resources}` followed by the
/// system's separator (`{resources}\…` on Windows).
fn slashed(command: &str) -> String {
    command.replace('\\', "/")
}

/// The settings and the resources folder, to compare before and after: the paths, then the bytes.
fn product_files(product: &Path) -> (Vec<PathBuf>, Vec<(PathBuf, Vec<u8>)>) {
    let files: Vec<_> = snapshot(&product.join("config")).into_iter().chain(snapshot(&storage(product).resources_dir)).collect();
    (files.iter().map(|(p, _)| p.clone()).collect(), files)
}

#[test]
fn selected_copy_binds_the_exact_selection_and_reports_only_its_resources() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let source = JavaSource::new(&java, None);
    let read = || java_import::read_engines(&source).unwrap();
    let product = tmp.path().join("product");
    let launcher = Recorder::default();
    let mut wb = workbench(&product, launcher.clone());
    let before = product_files(&product);
    let id = wb.preview_java_engines(read()).id;
    let (plan, rows, bytes) = selected_plan(&mut wb, id, &[2, 3]);
    assert_eq!(rows[2].files[2].users, [3]);
    assert_eq!(rows[3].files[0].destination, None);
    assert_eq!(bytes, Some(b"#!/bin/sh\necho katago\nlibraryreadmea weight of my ownnumSearchThreads = 3\n".len() as u64));
    assert!(wb.selected_engine_copy(id, plan, &[0, 2, 3]).is_none());
    assert_eq!(before, product_files(&product));
    let job = wb.selected_engine_copy(id, plan, &[2, 3]).unwrap();
    assert!(wb.selected_engine_copy(id, plan, &[2, 3]).is_none());
    let mut progress = vec![];
    let staged = job.run_named(|name, done, total| progress.push((name.to_owned(), done, total)));
    assert!(progress.iter().any(|(name, _, _)| name == "net.bin.gz"));
    assert_eq!(progress.last().unwrap().1, bytes.unwrap());
    assert!(wb.finish_selected_engine_copy(plan, staged).unwrap());
    let report = wb.apply_java_engines(id, &additions(&[2, 3]), false, Some(plan), read()).unwrap().unwrap();
    assert!(report[0].files.is_empty() && report[1].files.is_empty());
    assert_eq!(report[2].files, rows[2].files);
    assert_eq!(report.iter().map(|r| r.copied_bytes).sum::<u64>(), bytes.unwrap());
    assert!(!report[2].depends_on_java && !report[3].depends_on_java);
    let root = storage(&product).resources_dir;
    assert!(holding(&root, JAVA_GTP).is_empty());
    let history = std::fs::read_dir(root.join("java-import/history")).unwrap().next().unwrap().unwrap();
    let receipt: serde_json::Value = serde_json::from_slice(&std::fs::read(history.path()).unwrap()).unwrap();
    assert_eq!(receipt["entries"].as_array().unwrap().iter().map(|e| e["index"].as_u64().unwrap()).collect::<Vec<_>>(), [2, 3]);
    assert!(saved_commands(&product).iter().all(|c| c.contains("{resources}")));
    std::fs::rename(java, tmp.path().join("away")).unwrap();
    let commands = read_back_commands(&product);
    assert_eq!(commands, [report[2].command.clone(), report[3].command.clone()]);
    assert!(commands.iter().all(|c| missing_files(c).is_empty()));
    assert!(launcher.0.lock().unwrap().is_empty());
}

fn additions(indices: &[u32]) -> Vec<lizzie_core::api::JavaEngineChoice> {
    indices.iter().map(|&index| lizzie_core::api::JavaEngineChoice { index, replace_id: None }).collect()
}

fn selected_plan(wb: &mut Workbench, id: u64, selected: &[u32]) -> (u64, Vec<lizzie_core::api::JavaEngineRow>, Option<u64>) {
    let prepare = wb.java_engine_selection(id, selected, vec![]).unwrap();
    match wb.finish_java_engine_selection(prepare()) {
        lizzie_core::api::CommandResult::JavaEnginesPlan { plan, rows, bytes, error: None } => (plan, rows, bytes),
        other => panic!("unexpected plan: {other:?}"),
    }
}

#[test]
fn replacing_a_weight_preserves_the_original_root_and_only_rewrites_file_arguments() {
    use lizzie_core::api::{CommandResult, JavaEngineRepair::{File, Root}};
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("Java settings");
    let app = tmp.path().join("Java app");
    for (dir, bytes) in [(&java, "wrong"), (&app, "app")] {
        write(&dir.join("bin/tool"), bytes.as_bytes());
        write(&dir.join("cfg/main.cfg"), bytes.as_bytes());
    }
    let config = app.join("cfg/main.cfg");
    let alias = app.join("cfg/also.cfg");
    std::fs::hard_link(&config, &alias).unwrap();
    write(&app.join("models/net.bin.gz"), b"original");
    let chosen = java.join("new models/net.bin.gz");
    write(&chosen, b"replacement");
    let note = format!("-note '{}' --tag=\"{}\"", s(&config), s(&alias));
    let command = format!(r#"bin/tool  gtp --weights="models/net.bin.gz" -config 'cfg/main.cfg' --config="{}" {note}"#, s(&alias));
    write(&java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[{"name":"A","command":command}]}}).to_string().as_bytes());
    let source = JavaSource::new(&java, Some(&app));
    for (mode, edit) in [
        ("single", Some(File { index: 0, reference: 1, path: s(&chosen), only: true })),
        ("tree", Some(Root { old: s(&app.join("models")), new: s(&java.join("new models")) })),
        ("full", None),
    ] {
        let product = tmp.path().join(mode);
        let mut wb = workbench(&product, Recorder::default());
        if let Some(edit) = edit {
            let p = wb.preview_java_engines(java_import::read_engines(&source).unwrap());
            let prepared = wb.java_engine_repair(p.id, edit, vec![]).unwrap()().unwrap();
            let CommandResult::JavaEnginesPreview { preview } = wb.finish_java_engine_repair(prepared) else { panic!() };
            let refs = &preview.rows[0].references;
            assert_eq!(Path::new(&refs[0].path), app.join("bin/tool"));
            assert_eq!(Path::new(&refs[1].path), chosen);
            assert_eq!(Path::new(&refs[2].path), config);
            let plan = selected_plan(&mut wb, preview.id, &[0]).0;
            let job = wb.selected_engine_copy(preview.id, plan, &[0]).unwrap();
            assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
            let current = java_import::read_engines(wb.java_engine_source(preview.id).unwrap()).unwrap();
            wb.apply_java_engines(preview.id, &additions(&[0]), false, Some(plan), current).unwrap().unwrap();
        } else {
            let p = wb.preview_java_import(java_import::read(&source).unwrap());
            import_with_copy(&mut wb, p.id);
        }
        let saved = &read_back_commands(&product)[0];
        let parts = split_command(saved);
        let model = parts[2].strip_prefix("--weights=").unwrap();
        assert!(saved.ends_with(&note) && saved.contains("  gtp --weights=\"") && saved.contains(" -config '"), "{saved}");
        assert_eq!(parts[5], format!("--config={}", parts[4]));
        for value in [&parts[0], &parts[4]] {
            assert!(Path::new(value).starts_with(storage(&product).resources_dir));
            assert_eq!(std::fs::read(value).unwrap(), b"app");
        }
        assert_eq!(std::fs::read_to_string(model).unwrap(), if mode == "full" { "original" } else { "replacement" });
    }
}

#[test]
fn copied_replacement_recognizes_only_the_original_source_and_saved_command() {
    use lizzie_core::api::{JavaEngineChoice, JavaEngineDifference};
    use lizzie_core::engine::profile::EngineStartup;
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
    let mut wb = workbench(&product, Recorder::default());
    let first = wb.preview_java_engines(read());
    let initial = wb.apply_java_engines(first.id, &additions(&[2]), false, None, read()).unwrap().unwrap();
    let target = initial[2].added_id.clone().unwrap();
    let id = wb.preview_java_engines(read()).id;
    let choices = [JavaEngineChoice { index: 2, replace_id: Some(target.clone()) },
        JavaEngineChoice { index: 3, replace_id: None }];
    let (plan, _, _) = selected_plan(&mut wb, id, &[2, 3]);
    let job = wb.selected_engine_copy(id, plan, &[2, 3]).unwrap();
    assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
    let report = wb.apply_java_engines(id, &choices, true, Some(plan), read()).unwrap().unwrap();
    assert_eq!(report[2].replaced_id.as_ref(), Some(&target));
    assert_ne!(report[2].command, initial[2].command);
    assert_eq!(read_back_commands(&product), [report[2].command.clone(), report[3].command.clone()]);
    let mut wb = workbench(&product, Recorder::default());
    let conflicts = |wb: &mut Workbench| {
        let preview = wb.preview_java_engines(read());
        let prior = preview.rows[2].conflicts.iter().find(|c| c.target_id.as_ref() == Some(&target)).unwrap();
        prior.differences.contains(&JavaEngineDifference::Command)
    };
    assert!(!conflicts(&mut wb));
    let path = java.join("config.txt");
    let original = std::fs::read_to_string(&path).unwrap();
    write(&path, original.replace("configs/mine.cfg", "configs/mine.cfg -new").as_bytes());
    assert!(conflicts(&mut wb));
    write(&path, original.as_bytes());
    let mut profiles = wb.config().engine.engines.clone();
    profiles[0].command.push_str(" -edited");
    wb.save_engine_settings(profiles, EngineStartup::Default).unwrap();
    assert!(conflicts(&mut wb));
}

#[test]
fn selecting_one_engine_never_plans_an_unselected_program_or_custom_analysis() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([
        {"name":"A", "id":"../outside", "command":KATA_MINE},
        {"name":"B", "command":"other/katago gtp -model other/model.bin.gz"},
        {"name":"Auth", "command":"other/katago --token PRIVATE"}
    ]), json!({"analysis-engine-command-customized":true, "analysis-engine-command":"analysis/tool gtp"}));
    for (file, bytes) in [("other/model.bin.gz", "a weight of my own"), ("other/katago", "other"),
                          ("other/unique", "declined"), ("analysis/tool", "analysis")] { write(&java.join(file), bytes.as_bytes()); }
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
    let id = wb.preview_java_engines(read()).id;
    for invalid in [&[0, 2][..], &[0, 0], &[0, u32::MAX]] { assert!(wb.java_engine_selection(id, invalid, vec![]).is_none()); }
    let late = wb.java_engine_selection(id, &[0, 1], vec![]).unwrap();
    let (plan, _, _) = selected_plan(&mut wb, id, &[0]);
    assert!(matches!(wb.finish_java_engine_selection(late()), lizzie_core::api::CommandResult::Refused { .. }));
    let before = product_files(&product);
    let job = wb.selected_engine_copy(id, plan, &[0]).unwrap();
    let staged = job.run_named(|name, _, _| assert!(!["model.bin.gz", "unique", "tool"].contains(&name)));
    assert!(wb.finish_selected_engine_copy(plan, staged).unwrap());
    assert!(wb.apply_java_engines(id, &additions(&[0, 1]), false, Some(plan), read()).unwrap().is_err());
    assert_eq!(before, product_files(&product));
    let new = selected_plan(&mut wb, id, &[0]).0;
    assert!(wb.selected_engine_copy(id, plan, &[0]).is_none());
    let job = wb.selected_engine_copy(id, new, &[0]).unwrap();
    assert!(wb.finish_selected_engine_copy(new, job.run(|_, _| {})).unwrap());
    wb.apply_java_engines(id, &additions(&[0]), false, Some(new), read()).unwrap().unwrap();
    let resources = storage(&product).resources_dir;
    assert!(holding(&resources, b"declined").is_empty() && holding(&resources, b"analysis").is_empty());
    assert!(resources.join("weights/net.bin.gz").is_file());
    assert_eq!(read_back_commands(&product).len(), 1);
    assert!(!snapshot(&product).iter().any(|(_, b)| String::from_utf8_lossy(b).contains("PRIVATE")));
}

#[test]
fn a_late_copy_or_stop_cannot_update_the_next_preview_or_retry() {
    use lizzie_core::workbench::IMPORT_COPY_STOPPED;
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
    let before = product_files(&product);
    let old = wb.preview_java_engines(read());
    let a = selected_plan(&mut wb, old.id, &[0]).0;
    let late = wb.selected_engine_copy(old.id, a, &[0]).unwrap().run(|_, _| {});
    let old_request = wb.begin_java_preview();
    let new_request = wb.begin_java_preview();
    assert!(!wb.java_preview_current(old_request) && wb.java_preview_current(new_request));
    let id = wb.preview_java_engines(read()).id;
    let b = selected_plan(&mut wb, id, &[2]).0;
    let job = wb.selected_engine_copy(id, b, &[2]).unwrap();
    assert!(!wb.finish_selected_engine_copy(a, late).unwrap());
    assert!(!wb.java_engine_copy_progress(old.id, Some(a), "old", 999));
    assert!(!wb.cancel_selected_engine_copy(a) && !wb.cancel_java_engine_copy());
    let staged = job.run_named(|object, done, _| {
        assert!(wb.java_engine_copy_progress(id, Some(b), object, done));
        let state = wb.view(false).java_import.copy.unwrap();
        assert_eq!((state.plan, state.bytes, state.object.as_str()), (Some(b), done, object));
        assert!(!state.cancelling);
        assert!(wb.cancel_selected_engine_copy(b));
    });
    assert!(!wb.finish_selected_engine_copy(b, staged).unwrap());
    assert_eq!(before, product_files(&product));
    let c = selected_plan(&mut wb, id, &[2]).0;
    let job = wb.selected_engine_copy(id, c, &[2]).unwrap();
    assert!(!wb.cancel_selected_engine_copy(b));
    assert!(!wb.java_engine_copy_progress(id, Some(b), "old", 999));
    assert!(wb.finish_selected_engine_copy(c, job.run(|_, _| {})).unwrap());
    assert!(wb.cancel_selected_engine_copy(c));
    assert_eq!(wb.apply_java_engines(id, &additions(&[2]), false, Some(c), read()).unwrap(), Err(IMPORT_COPY_STOPPED));
    assert_eq!(before, product_files(&product));
    let d = selected_plan(&mut wb, id, &[2]).0;
    let job = wb.selected_engine_copy(id, d, &[2]).unwrap();
    assert!(wb.finish_selected_engine_copy(d, job.run(|_, _| {})).unwrap());
    wb.apply_java_engines(id, &additions(&[2]), false, Some(d), read()).unwrap().unwrap();
    assert!(wb.apply_java_engines(id, &additions(&[2]), false, Some(d), read()).unwrap().is_err());
    assert_eq!(read_back_commands(&product).len(), 1);
}

#[test]
fn selected_copy_failures_restore_settings_files_and_history_and_retry_once() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
    let root = storage(&product).resources_dir;
    let id = wb.preview_java_engines(read()).id;
    let plan = selected_plan(&mut wb, id, &[0]).0;
    let job = wb.selected_engine_copy(id, plan, &[0]).unwrap();
    assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
    wb.apply_java_engines(id, &additions(&[0]), false, Some(plan), read()).unwrap().unwrap();
    let before = product_files(&product);
    let session = wb.config().clone();
    let model = java.join("weights/net.bin.gz");
    write(&model, b"another model");
    for fault in ["missing", "target", "stale", "save", "retry"] {
        // A folder at config.json makes saving impossible on all platforms.
        let config = storage(&product).config_file;
        let aside = product.join("config-aside");
        if fault == "save" {
            std::fs::rename(&config, &aside).unwrap();
            std::fs::create_dir(&config).unwrap();
        }
        let id = wb.preview_java_engines(read()).id;
        let (plan, rows, _) = selected_plan(&mut wb, id, &[2, 3]);
        let job = wb.selected_engine_copy(id, plan, &[2, 3]).unwrap();
        if fault == "missing" { std::fs::remove_file(&model).unwrap(); }
        let result = wb.finish_selected_engine_copy(plan, job.run(|_, _| {}));
        if fault == "missing" {
            assert!(result.is_err());
            write(&model, b"another model");
        } else {
            assert!(result.unwrap());
            let target = PathBuf::from(rows[2].files[1].destination.as_ref().unwrap());
            if fault == "target" { write(&target, b"occupied"); }
            if fault == "stale" { write(&model, b"changed model"); }
            let outcome = wb.apply_java_engines(id, &additions(&[2, 3]), false, Some(plan), read());
            match fault {
                "retry" => {
                    let report = outcome.unwrap().unwrap();
                    assert_eq!(report[2].reused_files, 3);
                    assert_eq!(report[2].copied_bytes, b"another modelnumSearchThreads = 3\n".len() as u64);
                    break;
                }
                "target" => {
                    assert!(outcome.is_err());
                    assert_eq!(std::fs::read(&target).unwrap(), b"occupied");
                    std::fs::remove_file(&target).unwrap();
                }
                "stale" => { assert!(outcome.unwrap().is_err()); write(&model, b"another model"); }
                "save" => {
                    assert!(outcome.unwrap_err().message.starts_with(SETTINGS_SAVE_FAILED));
                    std::fs::remove_dir(&config).unwrap();
                    std::fs::rename(&aside, config).unwrap();
                }
                _ => unreachable!(),
            }
        }
        assert_eq!(*wb.config(), session, "session after {fault}");
        assert_eq!(product_files(&product), before, "disk after {fault}");
        let reopened = Workbench::new(storage(&product), Some("en-US"), Box::new(Recorder::default()), vec![]);
        assert_eq!(reopened.config().engine, session.engine, "reopened after {fault}");
        assert_eq!(ResourceStore::new(&root).inventory().unwrap().weights.len(), 1);
    }
    assert_eq!(read_back_commands(&product).len(), 3);
    assert_eq!(std::fs::read_dir(root.join("java-import/history")).unwrap().count(), 2);
    assert_eq!(ResourceStore::new(&root).inventory().unwrap().weights.len(), 2);
}

#[cfg(unix)]
#[test]
fn relocated_roots_respect_components_links_and_replacement_retries() {
    use lizzie_core::api::{CommandResult, JavaEngineChoice, JavaEngineRepair};
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let product = tmp.path().join("product");
    let java = tmp.path().join("java");
    let old = tmp.path().join("old");
    let weights = tmp.path().join("models");
    let other = tmp.path().join("outside");
    write(&other.join("private.cfg"), b"outside");
    std::fs::create_dir(&old).unwrap();
    symlink(&other, old.join("link")).unwrap();
    let program = java.join("new files");
    write(&program.join("bin/tool"), b"program");
    write(&program.join("bin/lib.so"), b"lib");
    write(&program.join("main.cfg"), b"main");
    write(&program.join("unselected.cfg"), b"not selected");
    symlink(&other, program.join("redirect")).unwrap();
    let model = java.join("weights/m.bin.gz");
    write(&model, b"net");
    let local = format!("{0}/bin/tool -config {0}/main.cfg --model={1}/m.bin.gz", old.display(), weights.display());
    let outside = format!("{0}-twin/tool -config {0}/link/private.cfg -config {0}/redirect/private.cfg -config {0}/../outside/private.cfg", old.display());
    let remote = format!("ssh test@host {local}");
    let config = java.join("config.txt");
    let source = JavaSource::new(&java, None);
    let launcher = Recorder::default();
    let mut wb = workbench(&product, launcher.clone());
    write(&config, json!({"leelaz":{"engine-settings-list":[{"name":"A","command":"weights/m.bin.gz"}]}}).to_string().as_bytes());
    let first = wb.preview_java_engines(java_import::read_engines(&source).unwrap());
    let first = wb.apply_java_engines(first.id, &additions(&[0]), false, None, java_import::read_engines(&source).unwrap()).unwrap().unwrap();
    let old_id = first[0].added_id.clone();
    write(&config, json!({"leelaz":{"engine-settings-list":[
        {"name":"A","id":"../../escape","command":local},
        {"name":"Others","command":outside}, {"name":"Remote","command":remote},
        {"name":"B","command":format!("{0}/bin/tool -config {0}/unselected.cfg",old.display())}
    ]}}).to_string().as_bytes());
    let before = product_files(&product);
    let original = wb.config().engine.clone();
    let mut p = wb.preview_java_engines(java_import::read_engines(&source).unwrap());
    for (from, to) in [(&old, &program), (&weights, &java.join("weights"))] {
        let edit = JavaEngineRepair::Root { old: from.display().to_string(), new: to.display().to_string() };
        let pending = wb.java_engine_repair(p.id, edit, vec![]).unwrap()().unwrap();
        let CommandResult::JavaEnginesPreview { preview } = wb.finish_java_engine_repair(pending) else { panic!() };
        p = preview;
    }
    assert_eq!(p.rows[1].command, outside);
    assert_eq!(p.rows[2].command, remote);
    assert!(p.rows[3].command.contains("new files/unselected.cfg"));
    assert_eq!(p.rows[0].conflicts[0].target_id, old_id);
    assert!(!p.rows[0].can_keep_missing);
    let choice = [JavaEngineChoice { index: 0, replace_id: old_id.clone() }];
    let (plan, rows, bytes) = selected_plan(&mut wb, p.id, &[0]);
    assert_eq!(bytes, Some(17));
    assert!(rows[0].files.iter().all(|f| Path::new(f.destination.as_ref().unwrap()).starts_with(storage(&product).resources_dir)));
    let job = wb.selected_engine_copy(p.id, plan, &[0]).unwrap();
    let moved = java.join("aside");
    std::fs::rename(&model, &moved).unwrap();
    assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).is_err());
    assert_eq!(before, product_files(&product));
    assert_eq!(workbench(&product, launcher.clone()).config().engine, original);
    std::fs::rename(moved, &model).unwrap();
    let fresh = java_import::read_engines(wb.java_engine_source(p.id).unwrap()).unwrap();
    p = wb.refresh_java_engines(fresh, Some(p.id));
    assert_eq!(p.rows[0].previous_index, Some(0));
    assert!(p.rows[0].command.contains("new files/bin/tool"));
    assert_eq!(p.rows[0].conflicts[0].target_id, old_id);
    let plan = selected_plan(&mut wb, p.id, &[0]).0;
    let job = wb.selected_engine_copy(p.id, plan, &[0]).unwrap();
    assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
    let current = java_import::read_engines(wb.java_engine_source(p.id).unwrap()).unwrap();
    let result = wb.apply_java_engines(p.id, &choice, true, Some(plan), current).unwrap().unwrap();
    assert_eq!(result[0].replaced_id, old_id);
    assert_eq!(result[0].copied_bytes, 17);
    assert_eq!(read_back_commands(&product), [result[0].command.clone()]);
    let root = storage(&product).resources_dir;
    assert!(holding(&root, b"outside").is_empty() && holding(&root, b"not selected").is_empty());
    assert!(!tmp.path().join("escape").exists());
    assert_eq!(std::fs::read(other.join("private.cfg")).unwrap(), b"outside");
    assert!(launcher.0.lock().unwrap().is_empty());
}

#[test]
fn an_original_or_all_external_append_must_own_the_placement_lock() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let id = wb.preview_java_engines(read()).id;
    let parent = storage(&product).resources_dir.join("java-import");
    std::fs::create_dir_all(&parent).unwrap();
    let file = std::fs::File::create(parent.join(".lock")).unwrap();
    file.try_lock().unwrap();
    let before = product_files(&product);
    for index in [3, 4] {
        assert!(wb.apply_java_engines(id, &additions(&[index]), false, None, read()).is_err());
        assert_eq!(product_files(&product), before);
        assert!(read_back_commands(&product).is_empty());
    }
    drop(file);
    std::fs::remove_file(parent.join(".lock")).unwrap();
    std::fs::remove_dir(&parent).unwrap();
    wb.apply_java_engines(id, &additions(&[3, 4]), false, None, read()).unwrap().unwrap();
    assert_eq!(read_back_commands(&product).len(), 2);
    assert!(!parent.exists());
}

#[test]
fn a_late_winner_survives_a_busy_stopped_or_stale_jobs_later_save_and_layout_upgrade() {
    for reason in ["busy", "stop", "stale", "unrelated"] {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_fixture(tmp.path());
        let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
        let product = tmp.path().join("product");
        write(&storage(&product).config_file, br#"{"engine":{"engines":[]}}"#);
        let open = || Workbench::new(storage(&product), Some("en-US"), Box::new(Recorder::default()), vec![]);
        let mut winner = open();
        let mut loser = open();
        let start = |wb: &mut Workbench, index| {
            let id = wb.preview_java_engines(read()).id;
            let token = selected_plan(wb, id, &[index]).0;
            let job = wb.selected_engine_copy(id, token, &[index]).unwrap();
            assert!(wb.finish_selected_engine_copy(token, job.run(|_, _| {})).unwrap());
            (id, token)
        };
        let (id, token) = start(&mut loser, 3);
        let apply = |wb: &mut Workbench| wb.apply_java_engines(id, &additions(&[3]), false, Some(token), read());
        if reason == "busy" {
            let file = std::fs::File::create(storage(&product).resources_dir.join("java-import/.lock")).unwrap();
            file.try_lock().unwrap();
            assert!(apply(&mut loser).is_err());
        }
        if reason == "unrelated" {
            winner.set_replace_file_hint(!winner.config().record.show_replace_file_hint).unwrap();
        } else {
            let (other, plan) = start(&mut winner, 0);
            winner.apply_java_engines(other, &additions(&[0]), false, Some(plan), read()).unwrap().unwrap();
        }
        let saved = std::fs::read(storage(&product).config_file).unwrap();
        match reason {
            "stop" => { assert!(loser.cancel_selected_engine_copy(token)); }
            "stale" => write(&java.join("configs/mine.cfg"), b"a different source"),
            _ => {}
        }
        if reason != "busy" { assert!(apply(&mut loser).unwrap().is_err()); }
        let before = product_files(&product);
        assert_eq!(loser.set_replace_file_hint(!loser.config().record.show_replace_file_hint).unwrap_err().message, "product.jei_reopen");
        assert_eq!(loser.persist_ui(None, None, None).unwrap_err().message, "product.jei_reopen");
        assert_eq!(std::fs::read(storage(&product).config_file).unwrap(), saved);
        assert_eq!(product_files(&product), before);
        let reopened = open();
        assert_eq!(reopened.config().engine, winner.config().engine);
        assert_eq!(reopened.config().record.show_replace_file_hint, winner.config().record.show_replace_file_hint);
        assert_eq!(reopened.config().engine.engines.len(), usize::from(reason != "unrelated"));
        if reason == "unrelated" { assert!(snapshot(&storage(&product).resources_dir).is_empty()); }
    }
}

/// The desktop claims a submission before it re-reads the source. Ending there, with nothing
/// copied or applied, must not let this session's next save undo what another window imported.
#[test]
fn an_import_that_ends_before_copying_or_applying_still_cannot_overwrite_the_winner() {
    // 0 uses the Java folders in place, 4 only files outside them.
    for (index, stop, upgrade) in [(0, false, false), (0, true, true), (4, true, false), (4, false, true)] {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_fixture(tmp.path());
        let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
        let product = tmp.path().join("product");
        // Settings from before layouts were definitions: the next window-state write upgrades them.
        write(&storage(&product).config_file, br#"{"engine":{"engines":[]}}"#);
        let open = || Workbench::new(storage(&product), Some("en-US"), Box::new(Recorder::default()), vec![]);
        let end_early = |wb: &mut Workbench| {
            let id = wb.preview_java_engines(read()).id;
            let token = selected_plan(wb, id, &[index]).0;
            let flag = wb.begin_selected_engine_import(id, token, &additions(&[index])).unwrap();
            if stop {
                flag.store(true, std::sync::atomic::Ordering::Release);
                assert_eq!(wb.apply_java_engines(id, &additions(&[index]), false, None, read()).unwrap(), Err("product.importCopyStopped"));
            } else {
                std::fs::rename(java.join("config.txt"), java.join("aside")).unwrap();
                assert!(java_import::read_engines(wb.java_engine_source(id).unwrap()).is_err());
                std::fs::rename(java.join("aside"), java.join("config.txt")).unwrap();
            }
            wb.discard_java_engine_copy(id);
        };
        let mut winner = open();
        let mut loser = open();
        let id = loser.preview_java_engines(read()).id;
        let token = selected_plan(&mut loser, id, &[index]).0;
        let flag = loser.begin_selected_engine_import(id, token, &additions(&[index])).unwrap();
        let other = winner.preview_java_engines(read()).id;
        let plan = selected_plan(&mut winner, other, &[2]).0;
        let job = winner.selected_engine_copy(other, plan, &[2]).unwrap();
        assert!(winner.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
        winner.apply_java_engines(other, &additions(&[2]), false, Some(plan), read()).unwrap().unwrap();
        let before = product_files(&product);
        // The host returns before either protected entry point, then drops the submission.
        if stop { flag.store(true, std::sync::atomic::Ordering::Release); }
        loser.discard_java_engine_copy(id);
        let hint = !loser.config().record.show_replace_file_hint;
        let refused = if upgrade { loser.persist_ui(None, None, None) } else { loser.set_replace_file_hint(hint).map(|_| ()) };
        assert_eq!(refused.unwrap_err().message, "product.jei_reopen");
        assert_eq!(product_files(&product), before);
        let mut reopened = open();
        assert_eq!(reopened.config().engine, winner.config().engine);
        assert_eq!(reopened.config().engine.java_origins.len(), 1);

        // Alone, an early end costs nothing: this session still saves, and a retry adds one batch.
        end_early(&mut reopened);
        reopened.set_replace_file_hint(hint).unwrap();
        reopened.persist_ui(None, None, None).unwrap();
        let id = reopened.preview_java_engines(read()).id;
        let token = selected_plan(&mut reopened, id, &[index]).0;
        reopened.begin_selected_engine_import(id, token, &additions(&[index])).unwrap();
        reopened.apply_java_engines(id, &additions(&[index]), false, None, read()).unwrap().unwrap();
        let last = open();
        assert_eq!(last.config().engine.engines.len(), 2);
        assert_eq!(last.config().record.show_replace_file_hint, hint);
    }
}

#[test]
fn certificates_named_by_the_launch_command_stay_in_java_without_extending_the_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let cert = java.join("certs/ca.pem");
    write(&cert, b"CA");
    let cfg = java.join("config.txt");
    let text = std::fs::read_to_string(&cfg).unwrap().replace("gtp -model", "gtp -cacerts certs/ca.pem -model")
        .replace("analysis -model", "analysis --cacerts=certs/ca.pem -model");
    write(&cfg, text.as_bytes());
    let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let preview = wb.preview_java_engines(read());
    let (plan, rows, _) = selected_plan(&mut wb, preview.id, &[0, 1]);
    let job = wb.selected_engine_copy(preview.id, plan, &[0, 1]).unwrap();
    assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
    let report = wb.apply_java_engines(preview.id, &additions(&[0, 1]), false, Some(plan), read()).unwrap().unwrap();
    for stage in [&preview.rows, &rows, &report] {
        for row in &stage[..2] {
            assert!(row.depends_on_java);
            let file = row.files.iter().find(|f| f.kind == lizzie_core::api::ImportFileKind::Certificate).unwrap();
            assert_eq!(file.source, s(&cert));
            assert!(file.destination.is_none());
        }
    }
    for command in read_back_commands(&product) { assert!(command.contains(&s(&cert))); }
    assert!(!snapshot(&storage(&product).resources_dir).iter().any(|(_, bytes)| bytes == b"CA"));
}

/// A certificate inside a program folder comes along with it, but the command keeps naming the
/// original: every projection must say so, in both modes and for the customized analysis command.
#[test]
fn a_certificate_copied_with_its_program_folder_is_still_reported_where_the_command_reads_it() {
    use lizzie_core::api::{ImportFileKind, ImportFileView};
    let certificate = |files: &[ImportFileView]| files.iter().find(|f| f.kind == ImportFileKind::Certificate).unwrap().clone();
    let setup = |root: &Path| {
        let java = java_fixture(root);
        let cert = java.join("engines/katago/linux-x64/ca.pem");
        write(&cert, b"CA");
        let cfg = java.join("config.txt");
        let mut config: serde_json::Value = serde_json::from_slice(&std::fs::read(&cfg).unwrap()).unwrap();
        for (i, flag) in [(0, "-cacerts engines/katago/linux-x64/ca.pem"), (1, "--cacerts=engines/katago/linux-x64/ca.pem")] {
            let entry = &mut config["leelaz"]["engine-settings-list"][i]["command"];
            *entry = format!("{} {flag}", entry.as_str().unwrap()).into();
        }
        config["ui"]["analysis-engine-command-customized"] = true.into();
        config["ui"]["analysis-engine-command"] =
            "engines/katago/linux-x64/katago analysis -model weights/net.bin.gz -config configs/mine.cfg -cacerts engines/katago/linux-x64/ca.pem".into();
        write(&cfg, config.to_string().as_bytes());
        (java, cert)
    };
    // What each command reads once the Java folder is gone: only the certificate is missing.
    let check_commands = |commands: &[String], cert: &Path| {
        for command in commands {
            let missing: Vec<_> = split_command(command).into_iter().skip(1)
                .map(|t| t.strip_prefix("--cacerts=").map(str::to_owned).unwrap_or(t))
                .filter(|t| Path::new(t).is_absolute() && !Path::new(t).exists()).collect();
            assert_eq!(missing, [s(cert)], "{command}");
        }
    };

    let tmp = tempfile::tempdir().unwrap();
    let (java, cert) = setup(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
    let id = wb.preview_java_engines(read()).id;
    let (plan, rows, bytes) = selected_plan(&mut wb, id, &[0, 1, 2]);
    let job = wb.selected_engine_copy(id, plan, &[0, 1, 2]).unwrap();
    assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
    let report = wb.apply_java_engines(id, &additions(&[0, 1, 2]), false, Some(plan), read()).unwrap().unwrap();
    for stage in [&rows, &report] {
        for (i, other) in [(0, 1), (1, 0)] {
            assert!(stage[i].depends_on_java);
            let file = certificate(&stage[i].files);
            assert_eq!((file.source, file.destination), (s(&cert), None));
            assert_eq!((file.users, file.original_users), (vec![other], vec![other]));
            assert!(stage[i].files.iter().filter(|f| f.kind != ImportFileKind::Certificate).all(|f| f.destination.is_some()));
        }
        // The same program and copy, without naming the certificate, is complete.
        assert!(!stage[2].depends_on_java);
        // The copy that came with the folder still counts as added space.
        assert_eq!(stage.iter().map(|r| r.copied_bytes).sum::<u64>(), bytes.unwrap());
    }
    assert_eq!(holding(&storage(&product).resources_dir, b"CA").len(), 1);
    std::fs::rename(&java, tmp.path().join("away")).unwrap();
    let commands = read_back_commands(&product);
    check_commands(&commands[..2], &cert);
    assert!(missing_files(&commands[2]).is_empty());

    // Full import, with the analysis command.
    let tmp = tempfile::tempdir().unwrap();
    let (java, cert) = setup(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let (report, _) = import_with_copy(&mut wb, p.id);
    for (planned, done) in [(&p.engines[0].files, &report.engines[0].files), (&p.engines[1].files, &report.engines[1].files),
        (&p.analysis_files, &report.analysis_files)] {
        assert_eq!(certificate(planned).destination, None);
        assert_eq!(certificate(done).destination, None);
        assert!(done.iter().filter(|f| f.kind != ImportFileKind::Certificate).all(|f| f.destination.is_some()));
    }
    assert!(certificate(&report.engines[0].files).analysis);
    let kinds: Vec<_> = report.engines[..3].iter().map(|e| e.java_files).collect();
    assert_eq!(kinds, [JavaEngineFiles::InJavaFolders, JavaEngineFiles::InJavaFolders, JavaEngineFiles::Copied]);
    assert_eq!(report.analysis_java_files, JavaEngineFiles::InJavaFolders);
    assert!(report.engines[0].command.contains("java-import"));
    std::fs::rename(&java, tmp.path().join("away")).unwrap();
    let mut commands = read_back_commands(&product);
    commands.truncate(2);
    let st = storage(&product);
    commands.push(settings::load_config(&st.config_file, &st.resources_dir).config.analysis_engine.command);
    check_commands(&commands, &cert);
}

#[test]
fn external_hard_link_and_copied_config_share_only_before_the_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let original = java.join("configs/mine.cfg");
    let external = tmp.path().join("outside/alias.cfg");
    std::fs::hard_link(&original, &external).unwrap();
    let cfg = java.join("config.txt");
    let escaped = |path: &Path| serde_json::to_string(&s(path)).unwrap().trim_matches('"').to_owned();
    let old = std::fs::read_to_string(&cfg).unwrap();
    let text = old.replace(&escaped(&original), &escaped(&external));
    assert_ne!(text, old);
    write(&cfg, text.as_bytes());
    let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let id = wb.preview_java_engines(read()).id;
    let (plan, rows, _) = selected_plan(&mut wb, id, &[2, 3]);
    let job = wb.selected_engine_copy(id, plan, &[2, 3]).unwrap();
    assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
    let report = wb.apply_java_engines(id, &additions(&[2, 3]), false, Some(plan), read()).unwrap().unwrap();
    for stage in [&rows, &report] {
        for (index, other) in [(2, 3), (3, 2)] {
            let file = &stage[index].files[2];
            assert_eq!(file.original_users, [other]);
            assert!(file.users.is_empty());
        }
    }
    let copy = PathBuf::from(report[2].files[2].destination.as_ref().unwrap());
    let reopened = read_back_commands(&product);
    assert!(reopened[0].contains(&s(&copy)) && reopened[1].contains(&s(&external)));
    write(&copy, b"changed here");
    assert_eq!(std::fs::read(&external).unwrap(), b"numSearchThreads = 3\n");
    write(&original, b"changed in Java");
    assert_eq!(std::fs::read(&copy).unwrap(), b"changed here");
    assert_eq!(std::fs::read(&external).unwrap(), b"changed in Java");
}


#[test]
fn copying_from_two_previews_does_not_overwrite_the_winner() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
    let product = tmp.path().join("product");
    let mut a = workbench(&product, Recorder::default());
    let mut b = workbench(&product, Recorder::default());
    let staged = |wb: &mut Workbench, index| {
        let id = wb.preview_java_engines(read()).id;
        let token = selected_plan(wb, id, &[index]).0;
        let job = wb.selected_engine_copy(id, token, &[index]).unwrap();
        assert!(wb.finish_selected_engine_copy(token, job.run(|_, _| {})).unwrap());
        (id, token)
    };
    let (first, ta) = staged(&mut a, 0);
    let (second, tb) = staged(&mut b, 3);
    let mut later = workbench(&product, Recorder::default());
    let id = later.preview_java_engines(read()).id;
    let token = selected_plan(&mut later, id, &[0]).0;
    let job = later.selected_engine_copy(id, token, &[0]).unwrap();
    a.apply_java_engines(first, &additions(&[0]), false, Some(ta), read()).unwrap().unwrap();
    let winner = product_files(&product).1.into_iter().filter(|(p, _)| !p.components().any(|c| c.as_os_str().to_string_lossy().starts_with(".staging-"))).collect::<Vec<_>>();
    // The winner took the later job's target before it even got to staging.
    assert_eq!(later.finish_selected_engine_copy(token, job.run(|_, _| {})).unwrap_err().message, "product.jei_reopen");
    assert_eq!(later.set_replace_file_hint(!later.config().record.show_replace_file_hint).unwrap_err().message, "product.jei_reopen");
    assert_eq!(b.apply_java_engines(second, &additions(&[3]), false, Some(tb), read()).unwrap(), Err("product.jei_reopen"));
    // Refresh in the losing window cannot silently overwrite the other session, with
    // or without resource placement. Only a reopened session knows the winner's list.
    let (refreshed, tc) = staged(&mut b, 3);
    assert_eq!(b.apply_java_engines(refreshed, &additions(&[3]), false, Some(tc), read()).unwrap_err().message, "product.jei_reopen");
    assert_eq!(b.apply_java_engines(refreshed, &additions(&[3]), false, None, read()).unwrap_err().message, "product.jei_reopen");
    let hint = b.config().record.show_replace_file_hint;
    assert_eq!(b.set_replace_file_hint(!hint).unwrap_err().message, "product.jei_reopen");
    assert_eq!(b.config().record.show_replace_file_hint, hint);
    assert!(b.config().engine.engines.is_empty());
    assert_eq!(product_files(&product).1, winner);
    let mut reopened = workbench(&product, Recorder::default());
    assert_eq!(reopened.config().engine, a.config().engine);
    let (retry, plan) = staged(&mut reopened, 3);
    let hint = !reopened.config().record.show_replace_file_hint;
    reopened.set_replace_file_hint(hint).unwrap();
    reopened.apply_java_engines(retry, &additions(&[3]), false, Some(plan), read()).unwrap().unwrap();
    assert_eq!(workbench(&product, Recorder::default()).config().record.show_replace_file_hint, hint);
    assert_eq!(read_back_commands(&product).len(), 2);
    assert_eq!(ResourceStore::new(storage(&product).resources_dir).inventory().unwrap().weights.len(), 1);
}

#[test]
fn refreshing_matches_unchanged_profiles_across_insertions_without_selecting_changed_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let id = wb.preview_java_engines(read()).id;
    let token = selected_plan(&mut wb, id, &[0, 2]).0;
    let job = wb.selected_engine_copy(id, token, &[0, 2]).unwrap();
    let cfg = java.join("config.txt");
    let mut text: serde_json::Value = serde_json::from_slice(&std::fs::read(&cfg).unwrap()).unwrap();
    let entries = text["leelaz"]["engine-settings-list"].as_array_mut().unwrap();
    entries[2]["command"] = json!("engines/katago/linux-x64/katago gtp -new");
    entries.insert(0, json!({"name":"new", "command":"engines/katago/linux-x64/katago gtp -different"}));
    write(&cfg, text.to_string().as_bytes());
    assert!(wb.finish_selected_engine_copy(token, job.run(|_, _| {})).is_err());
    let fresh = wb.refresh_java_engines(read(), Some(id));
    assert_eq!(fresh.rows.iter().map(|r| r.previous_index).collect::<Vec<_>>(), [None, Some(0), Some(1), None, Some(3), Some(4)]);
    assert!(wb.selected_engine_copy(id, token, &[0, 2]).is_none());
    assert!(wb.config().engine.engines.is_empty());
    assert!(snapshot(&storage(&product).resources_dir).is_empty());
}

#[cfg(unix)]
#[test]
fn redirecting_a_selected_alias_between_preview_and_planning_or_staging_cannot_copy_the_new_target() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let before = product_files(&product);
    let name = java.join("configs/mine.cfg");
    let swap = |to: &str| {
        std::fs::remove_file(&name).unwrap();
        std::os::unix::fs::symlink(to, &name).unwrap();
    };
    write(&java.join("configs/one"), b"chosen");
    write(&java.join("configs/two"), b"unselected");
    swap("one");
    let id = wb.preview_java_engines(read()).id;
    let prepare = wb.java_engine_selection(id, &[3], vec![]).unwrap();
    swap("two");
    assert!(matches!(wb.finish_java_engine_selection(prepare()), lizzie_core::api::CommandResult::JavaEnginesPlan { error: Some(_), .. }));
    swap("one");
    let token = selected_plan(&mut wb, id, &[3]).0;
    swap("two");
    let job = wb.selected_engine_copy(id, token, &[3]).unwrap();
    assert!(wb.finish_selected_engine_copy(token, job.run(|_, _| panic!("copied a changed selection"))).is_err());
    assert_eq!(before, product_files(&product));
    assert_eq!(std::fs::read(name).unwrap(), b"unselected");
    let fresh = wb.refresh_java_engines(read(), Some(id));
    assert_eq!(fresh.rows.iter().map(|r| r.previous_index).collect::<Vec<_>>(), [Some(0), Some(1), None, None, Some(4)]);
    let token = selected_plan(&mut wb, fresh.id, &[0]).0;
    assert!(wb.selected_engine_copy(fresh.id, token, &[0, 3]).is_none());
    let job = wb.selected_engine_copy(fresh.id, token, &[0]).unwrap();
    assert!(wb.finish_selected_engine_copy(token, job.run(|_, _| {})).unwrap());
    wb.apply_java_engines(fresh.id, &additions(&[0]), false, Some(token), read()).unwrap().unwrap();
    assert_eq!(read_back_commands(&product).len(), 1);
    assert!(!snapshot(&storage(&product).resources_dir).iter().any(|(_, bytes)| bytes == b"unselected"));
}

#[test]
fn copying_brings_the_engine_files_here_and_the_commands_keep_working_without_the_java_folder() {
    use JavaEngineFiles::*;
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let java_before = snapshot(&java);
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let resources = storage(&product).resources_dir;

    let p = preview(&mut wb, &java);
    let files: Vec<_> = p.engines.iter().map(|e| e.java_files).collect();
    assert_eq!(files, [InJavaFolders, InJavaFolders, InJavaFolders, InJavaFolders, Elsewhere]);
    // Each source config once, including the original line endings.
    let folder = java.join("engines/katago/linux-x64");
    let expected = size_of(&[folder.join("katago"), folder.join("libz.so.1"), folder.join("docs/readme.txt"), java.join("weights/net.bin.gz")])
        + size_of(&[java.join("configs/mine.cfg"), java.join("engines/katago/configs/analysis.cfg")])
        + JAVA_GTP.len() as u64;
    assert_eq!(p.engine_copy_bytes, Some(expected));

    let (report, progress) = import_with_copy(&mut wb, p.id);
    assert_eq!(progress.last(), Some(&(expected, expected)), "{progress:?}");
    assert!(progress.windows(2).all(|w| w[0].0 <= w[1].0));
    let files: Vec<_> = report.engines.iter().map(|e| e.java_files).collect();
    assert_eq!(files, [Copied, Copied, Copied, Copied, Elsewhere]);
    assert_eq!(snapshot(&java), java_before, "the Java files are only read");

    // One copy of the shared program folder, whole.
    let engines: Vec<PathBuf> = std::fs::read_dir(resources.join("java-import/engines")).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(engines.len(), 1, "{engines:?}");
    let copy = &engines[0];
    assert!(copy.file_name().unwrap().to_string_lossy().starts_with("linux-x64-"), "{copy:?}");
    assert_eq!(std::fs::read(copy.join("docs/readme.txt")).unwrap(), b"readme");
    assert_eq!(std::fs::read(copy.join("libz.so.1")).unwrap(), b"library");
    let commands = read_back_commands(&product);
    let configs: Vec<_> = commands[..4].iter().map(|c| option_values(c, "-config")[0].clone()).collect();
    assert_eq!(std::fs::read(&configs[0]).unwrap(), JAVA_GTP);
    assert_eq!(std::fs::read(&configs[1]).unwrap(), std::fs::read(java.join("engines/katago/configs/analysis.cfg")).unwrap());
    assert_eq!(configs[2], configs[3]);
    assert_eq!(holding(&resources, b"numSearchThreads = 3\n"), [PathBuf::from(&configs[2])]);
    let detail = p.engines[2].files.iter().find(|f| f.kind == lizzie_core::api::ImportFileKind::Config).unwrap();
    assert_eq!(detail.users, [3]);
    assert_eq!(detail.destination.as_deref(), Some(configs[2].as_str()));
    assert_eq!(report.engines[2].files, p.engines[2].files);
    assert!(report.engines[3].files.iter().filter(|f| f.kind != lizzie_core::api::ImportFileKind::Config).all(|f| f.destination.is_none()));
    // The weight came in as an imported custom weight.
    let store = ResourceStore::new(&resources);
    let inventory = store.inventory().unwrap();
    assert_eq!(inventory.weights.iter().map(|w| w.path.clone()).collect::<Vec<_>>(), [resources.join("weights/net.bin.gz")]);
    assert!(inventory.weights[0].sha256.is_some());
    // Not an engine package: nothing in the 引擎包 list, and the entries are not managed.
    assert!(inventory.packages.is_empty(), "{:?}", inventory.packages);
    assert!(settings::load_config(&storage(&product).config_file, &resources).config.engine.engines.iter().all(|e| e.managed.is_none()));

    // In the settings file the copies are relative to the resources folder; read back, actual paths.
    let saved: Vec<String> = saved_commands(&product).iter().map(|c| slashed(c)).collect();
    for command in &saved[..3] {
        assert!(command.contains("{resources}/java-import/engines/linux-x64-"), "{command}");
        assert!(!command.contains("Lizzie Next"), "{command}");
    }
    assert!(saved[0].contains("{resources}/java-import/configs/") && saved[0].contains("{resources}/weights/net.bin.gz"), "{}", saved[0]);
    assert!(saved[1].contains("{resources}/java-import/configs/"), "{}", saved[1]);
    assert!(saved[2].contains("{resources}/java-import/configs/"), "{}", saved[2]);
    // Outside the Java folders: kept; the changed config inside them: copied.
    let outside = tmp.path().join("outside");
    assert!(saved[3].contains(&slashed(&s(&outside.join("katago-other")))) && saved[3].contains(&slashed(&s(&outside.join("far.bin.gz")))), "{}", saved[3]);
    assert!(saved[3].contains("{resources}/java-import/configs/"), "{}", saved[3]);
    assert!(!saved[4].contains("{resources}"), "{}", saved[4]);

    // Without the Java folder, every file the copied engines name is still there.
    std::fs::rename(&java, tmp.path().join("moved away")).unwrap();
    let commands = read_back_commands(&product);
    for command in &commands[..3] {
        let tokens = split_command(command);
        assert!(Path::new(&tokens[0]).is_file(), "{command}");
        for w in tokens.windows(2).filter(|w| w[0] == "-model" || w[0] == "-config") {
            assert!(Path::new(&w[1]).is_file(), "{command}");
        }
    }
    // Started again, the default engine runs from the copy.
    drop(wb);
    let again = Recorder::default();
    workbench(&product, again.clone()).start_engines();
    let started = again.0.lock().unwrap().first().cloned().expect("an engine started");
    assert!(Path::new(&started.program).starts_with(copy), "{:?}", started.program);
}

#[test]
fn importing_again_uses_the_earlier_copies() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    import_with_copy(&mut wb, p.id);
    let resources = storage(&product).resources_dir;
    let shared = |resources: &Path| (snapshot(&resources.join("java-import/engines")), snapshot(&resources.join("weights")), snapshot(&resources.join("java-import/configs")));
    let before = shared(&resources);
    let original = read_back_commands(&product);
    drop(wb);
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert_eq!(p.engine_copy_bytes, Some(0));
    assert!(p.engines[0].files.iter().all(|f| f.reuse));
    import_with_copy(&mut wb, p.id);
    assert_eq!(shared(&resources), before, "no second copy of the program folder, the weight or the configs");
    assert_eq!(read_back_commands(&product), original);
}

#[test]
fn this_programs_own_configs_are_not_adopted_or_written_over() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let resources = storage(&product).resources_dir;
    write(&resources.join("configs/gtp.cfg"), b"# my gtp settings\n");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    import_with_copy(&mut wb, p.id);
    assert_eq!(std::fs::read(resources.join("configs/gtp.cfg")).unwrap(), b"# my gtp settings\n");
    let saved = saved_commands(&product);
    assert!(slashed(&saved[0]).contains("{resources}/java-import/configs/"), "{}", saved[0]);
    assert_eq!(std::fs::read(&option_values(&read_back_commands(&product)[0], "-config")[0]).unwrap(), JAVA_GTP);
}

#[test]
fn a_stopped_or_failed_copy_leaves_the_settings_and_the_resources_folder_as_they_were() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let before = product_files(&product);
    let p = preview(&mut wb, &java);

    // Stopped after the first bytes: nothing kept, the preview still usable.
    let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
    assert_eq!(wb.view(false).java_import.copy.as_ref().map(|c| (c.bytes, c.cancelling)), Some((0, false)));
    let staged = job.run(|_, _| {
        wb.cancel_java_engine_copy();
    });
    assert!(wb.view(false).java_import.copy.as_ref().is_some_and(|c| c.cancelling));
    assert!(!wb.finish_java_engine_copy(p.id, staged).unwrap(), "stopped");
    assert_eq!(wb.view(false).java_import.copy, None);
    assert_eq!(product_files(&product), before);

    // A file gone while copying fails the copy: nothing kept.
    let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
    let lib = java.join("engines/katago/linux-x64/libz.so.1");
    std::fs::rename(&lib, tmp.path().join("lib aside")).unwrap();
    let staged = job.run(|_, _| {});
    let failed = wb.finish_java_engine_copy(p.id, staged).unwrap_err();
    assert!(failed.message.starts_with("product.importCopyError\n"), "{failed:?}");
    assert_eq!(product_files(&product), before);
    std::fs::rename(tmp.path().join("lib aside"), &lib).unwrap();
    let p = preview(&mut wb, &java);

    // Copied, but the settings cannot be written: the copies are taken back out.
    let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
    let staged = job.run(|_, _| {});
    assert!(wb.finish_java_engine_copy(p.id, staged).unwrap());
    let st = storage(&product);
    let aside = product.join("settings aside");
    std::fs::rename(&st.config_file, &aside).unwrap();
    std::fs::create_dir(&st.config_file).unwrap();
    let failed = wb.apply_java_import(p.id, &[], false, false, true, None);
    assert!(failed.as_ref().is_err_and(|e| e.message.starts_with(&format!("{SETTINGS_SAVE_FAILED}\n"))), "{failed:?}");
    std::fs::remove_dir(&st.config_file).unwrap();
    std::fs::rename(&aside, &st.config_file).unwrap();
    assert_eq!(product_files(&product), before);

    // The same preview imports with its copy after all.
    let (report, _) = import_with_copy(&mut wb, p.id);
    assert_eq!(report.engines[0].java_files, JavaEngineFiles::Copied);
}

#[test]
fn without_the_copy_the_report_names_the_engines_that_still_use_java_files() {
    use JavaEngineFiles::*;
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let report = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    let files: Vec<_> = report.engines.iter().map(|e| e.java_files).collect();
    assert_eq!(files, [InJavaFolders, InJavaFolders, InJavaFolders, InJavaFolders, Elsewhere]);
    assert_eq!(report.engines[2].files.iter().find(|f| f.kind == lizzie_core::api::ImportFileKind::Config).unwrap().users, [3]);
    assert!(report.engines.iter().flat_map(|e| &e.files).all(|f| f.destination.is_none()));
    assert!(!storage(&product).resources_dir.join("java-import").exists());
    assert!(saved_commands(&product)[0].contains(&s(&java.join("engines/katago/linux-x64/katago"))));
}

#[test]
fn this_programs_own_folder_is_not_taken_as_the_java_program_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    let own = tmp.path().join("LizzieYzy Next.app");
    write(&own.join("Contents/app/engines/katago/macos-arm64/katago"), b"this program's file");
    let config = json!({ "leelaz": { "engine-settings-list": [
        { "name": "Bundled", "command": "engines/katago/macos-arm64/katago gtp" },
    ] } });
    write(&java.join("config.txt"), config.to_string().as_bytes());
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let source = JavaSource::new(&java, Some(&own.join("Contents/app"))).without_own_program(&[own.clone()]);
    let p = wb.preview_java_import(java_import::read(&source).unwrap());
    assert_eq!(p.program_dir, None);
    assert_eq!(p.program_dir_refused, Some(s(&own.join("Contents/app"))));
    // Not looked up there: the engine's program is not found, and there is nothing to copy.
    assert!(matches!(p.engines[0].problems[..], [EngineProblem::ProgramNotFound { .. }]), "{:?}", p.engines[0].problems);
    assert_eq!(p.engine_copy_bytes, None);
    // Another program folder is used.
    let other = tmp.path().join("Java program");
    write(&other.join("engines/katago/macos-arm64/katago"), b"java");
    let source = JavaSource::new(&java, Some(&other)).without_own_program(&[own]);
    let p = wb.preview_java_import(java_import::read(&source).unwrap());
    assert_eq!((p.program_dir, p.program_dir_refused), (Some(s(&other)), None));
    assert!(p.engines[0].problems.is_empty(), "{:?}", p.engines[0].problems);
    assert_eq!(p.engines[0].java_files, JavaEngineFiles::InJavaFolders);
}

#[test]
fn a_bundled_engine_of_the_replaced_java_app_is_marked_for_the_package_guidance() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    let app = tmp.path().join("Applications/LizzieYzy Next.app/Contents/app");
    let bundled = format!("\"{}\" gtp -model \"{}\"", s(&app.join("engines/katago/macos-arm64/katago")), s(&app.join("weights/default.bin.gz")));
    let config = json!({ "leelaz": { "engine-settings-list": [
        { "name": "Bundled", "command": bundled },
        { "name": "Mine", "command": format!("\"{}\" gtp", s(&tmp.path().join("gone/katago"))) },
        // A remote engine whose missing SSH key happens to lie in such a folder: the key is missing,
        // but no bundled engine is.
        { "name": "Remote", "command": "katago gtp", "useJavaSSH": true, "ip": "h", "userName": "u",
          "useKeyGen": true, "keyGenPath": s(&app.join("id_ed25519")) },
    ] } });
    write(&java.join("config.txt"), config.to_string().as_bytes());
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    assert!(p.engines[0].java_app_missing && !p.engines[0].problems.is_empty(), "{:?}", p.engines[0]);
    assert!(!p.engines[1].java_app_missing && !p.engines[1].problems.is_empty(), "{:?}", p.engines[1]);
    assert!(!p.engines[2].java_app_missing && !p.engines[2].problems.is_empty(), "{:?}", p.engines[2]);
}

#[test]
fn a_weight_of_the_engine_catalog_is_this_programs_copy_of_it() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
    // The catalog's lightweight network stands for this test's weight.
    let weight = java.join("weights/net.bin.gz");
    let mut catalog = Catalog::embedded().unwrap();
    let model = catalog.models.get_mut("b10-lightweight").unwrap();
    model.size_bytes = std::fs::metadata(&weight).unwrap().len();
    model.sha256 = lizzie_core::resources::sha256_file(&weight).unwrap();
    let file_name = model.file_name.clone();
    let resources = tmp.path().join("resources");
    let store = ResourceStore::new(&resources);
    let first = &candidate.mapped.engines.as_ref().unwrap()[0].profile;
    let (engines, command) = ([(0, first.id.clone())], first.command.clone());
    let cancel = std::sync::atomic::AtomicBool::new(false);

    // Missing here: copied in under the model's file name and recorded as that model.
    let plan = engine_files::plan(&candidate.engine_files, &engines, &store, &catalog).unwrap();
    let copied = plan.stage(&cancel, |_, _| {}).unwrap().commit(&store, &catalog).unwrap();
    let rewritten = copied.rewrite(0, &command).unwrap();
    copied.keep();
    let here = resources.join("weights").join(&file_name);
    assert!(split_command(&rewritten).contains(&s(&here)), "{rewritten}");
    let recorded: Vec<_> = store.inventory().unwrap().weights.into_iter().map(|w| (w.path, w.catalog_model_id)).collect();
    assert_eq!(recorded, [(here.clone(), Some("b10-lightweight".to_string()))]);

    // Here already: this program's copy is used and nothing is copied for it (nor for the
    // program folder and the config, copied the first time).
    let plan = engine_files::plan(&candidate.engine_files, &engines, &store, &catalog).unwrap();
    assert_eq!(plan.bytes, 0);
    let copied = plan.stage(&cancel, |_, _| {}).unwrap().commit(&store, &catalog).unwrap();
    assert!(split_command(&copied.rewrite(0, &command).unwrap()).contains(&s(&here)));
    copied.keep();
    assert_eq!(store.inventory().unwrap().weights.len(), 1);
}

// ---- Review repair t09 (R09-1..7): regressions from the admission probes.

/// A Java work directory with the bundled KataGo layout of [`java_fixture`], the engine list
/// `engines` and the `ui` keys `ui` (the default engine starting).
fn java_with(root: &Path, name: &str, engines: serde_json::Value, ui: serde_json::Value) -> PathBuf {
    let java = root.join(name);
    write(&java.join("engines/katago/linux-x64/katago"), b"#!/bin/sh\necho katago\n");
    write(&java.join("engines/katago/linux-x64/libz.so.1"), b"library");
    write(&java.join("engines/katago/linux-x64/docs/readme.txt"), b"readme");
    write(&java.join("engines/katago/configs/gtp.cfg"), JAVA_GTP);
    write(&java.join("configs/mine.cfg"), b"numSearchThreads = 3\n");
    write(&java.join("weights/net.bin.gz"), b"a weight of my own");
    let mut ui = ui;
    ui["autoload-default"] = json!(true);
    write(&java.join("config.txt"), json!({ "ui": ui, "leelaz": { "engine-settings-list": engines } }).to_string().as_bytes());
    java
}

const KATA_MINE: &str = "engines/katago/linux-x64/katago gtp -model weights/net.bin.gz -config configs/mine.cfg";

/// Copies the engine files of preview `id` and applies it.
fn copy_and_apply(wb: &mut Workbench, id: u64) -> Result<Result<ImportReportView, &'static str>, lizzie_core::api::ApiError> {
    let job = wb.java_engine_copy(id, &[]).unwrap().expect("engines to copy");
    let staged = job.run(|_, _| {});
    assert!(wb.finish_java_engine_copy(id, staged).unwrap());
    wb.apply_java_import(id, &[], false, false, true, None)
}

/// Copies the engine files of preview `id` and applies it while `config.json` cannot be written.
fn copy_and_fail_apply(wb: &mut Workbench, product: &Path, id: u64) {
    let job = wb.java_engine_copy(id, &[]).unwrap().expect("engines to copy");
    let staged = job.run(|_, _| {});
    assert!(wb.finish_java_engine_copy(id, staged).unwrap());
    let st = storage(product);
    let aside = product.join("settings aside");
    std::fs::rename(&st.config_file, &aside).unwrap();
    std::fs::create_dir(&st.config_file).unwrap();
    let failed = wb.apply_java_import(id, &[], false, false, true, None);
    assert!(failed.as_ref().is_err_and(|e| e.message.starts_with(&format!("{SETTINGS_SAVE_FAILED}\n"))), "{failed:?}");
    std::fs::remove_dir(&st.config_file).unwrap();
    std::fs::rename(&aside, &st.config_file).unwrap();
}

fn option_values(command: &str, option: &str) -> Vec<String> {
    split_command(command).windows(2).filter(|w| w[0] == option).map(|w| w[1].clone()).collect()
}

/// The files the command names (program, `-jar`, weights, configs) that are missing.
fn missing_files(command: &str) -> Vec<String> {
    let tokens = split_command(command);
    let named = tokens.first().filter(|p| Path::new(p).is_absolute()).into_iter().chain(
        tokens.windows(2).filter(|w| ["-jar", "-model", "-human-model", "-config"].contains(&w[0].as_str())).map(|w| &w[1]),
    );
    named.filter(|p| !Path::new(p).is_file()).cloned().collect()
}

/// R09-1: an engine id from Java's settings that is a path (`..` or absolute) still names a
/// folder right in `java-import/configs/`; nothing outside it is written or removed, whether the
/// import succeeds or fails.
#[test]
fn an_engine_id_that_is_a_path_keeps_its_configs_in_java_import() {
    for (absolute, fail) in [(false, false), (false, true), (true, false), (true, true)] {
        let tmp = tempfile::tempdir().unwrap();
        let product = tmp.path().join("product");
        let configs = storage(&product).resources_dir.join("java-import/configs");
        let (id, outside) = if absolute {
            let dir = tmp.path().join("outside");
            (s(&dir), dir)
        } else {
            // `<resources>/java-import/configs/../../../escaped` is `product/data/escaped`.
            ("../../../escaped".to_string(), product.join("data/escaped"))
        };
        write(&outside.join("mine.cfg"), b"not the imported config\n");
        write(&outside.join("keep.txt"), b"keep\n");
        let before = snapshot(&outside);
        let java = java_with(tmp.path(), "Lizzie Next", json!([{ "id": id, "name": "Kata mine", "isDefault": true, "command": KATA_MINE }]), json!({}));
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        if fail {
            copy_and_fail_apply(&mut wb, &product, p.id);
        } else {
            copy_and_apply(&mut wb, p.id).unwrap().unwrap();
            let command = read_back_commands(&product)[0].clone();
            let config = PathBuf::from(&option_values(&command, "-config")[0]);
            assert!(config.parent().and_then(Path::parent) == Some(configs.as_path()) && !s(&config).contains(".."), "{command}");
            assert_eq!(std::fs::read(&config).unwrap(), b"numSearchThreads = 3\n");
        }
        assert_eq!(snapshot(&outside), before, "absolute {absolute}, failing {fail}");
    }
}

/// R09-2: a customized local 精析 command comes over naming the copies, and keeps working once
/// the Java folder is gone; one that runs on the SSH host is kept as written; without the copy
/// the report says it still uses the Java files.
#[test]
fn a_customized_analysis_command_uses_the_copies() {
    use JavaEngineFiles::*;
    let analysis = "engines/katago/linux-x64/katago analysis -model weights/net.bin.gz -config configs/mine.cfg -quit-without-waiting";
    let ui = json!({ "analysis-engine-command": analysis, "analysis-engine-command-customized": true });
    let engines = json!([{ "name": "Kata mine", "isDefault": true, "command": KATA_MINE }]);
    let saved_analysis = |product: &Path| {
        let st = storage(product);
        settings::load_config(&st.config_file, &st.resources_dir).config.analysis_engine.command
    };

    // Copied.
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Lizzie Next", engines.clone(), ui.clone());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let report = copy_and_apply(&mut wb, p.id).unwrap().unwrap();
    assert_eq!(report.analysis_java_files, Copied);
    assert_eq!(p.analysis_files.len(), 3);
    assert_eq!(report.analysis_files, p.analysis_files);
    assert!(report.analysis_files.iter().all(|f| f.users == [0] && f.destination.is_some() && !f.reuse));
    assert!(report.engines[0].files.iter().all(|f| f.analysis && f.original_analysis));
    std::fs::rename(&java, tmp.path().join("moved away")).unwrap();
    let command = saved_analysis(&product);
    assert!(command.contains(" analysis ") && missing_files(&command).is_empty(), "{command}");
    assert!(Path::new(&split_command(&command)[0]).starts_with(storage(&product).resources_dir), "{command}");

    // Not copied: still the Java files, and the report says so.
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Lizzie Next", engines.clone(), ui.clone());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let report = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(report.analysis_java_files, InJavaFolders);
    assert!(report.analysis_files.iter().all(|f| f.destination.is_none() && f.users == [0]));
    assert!(saved_analysis(&product).contains(&s(&java.join("weights/net.bin.gz"))));

    // On the SSH host: as written, nothing of it copied.
    let tmp = tempfile::tempdir().unwrap();
    let key = tmp.path().join("id_ed25519");
    write(&key, b"key");
    let java = java_with(tmp.path(), "Lizzie Next", engines, ui);
    let mut config: serde_json::Value = serde_json::from_slice(&std::fs::read(java.join("config.txt")).unwrap()).unwrap();
    config["leelaz"]["analysis-engine-ssh-info"] = json!({
        "useJavaSSH": true, "ip": "10.0.0.9", "port": "22", "userName": "go", "useKeyGen": true, "keyGenPath": s(&key),
    });
    write(&java.join("config.txt"), config.to_string().as_bytes());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let report = copy_and_apply(&mut wb, p.id).unwrap().unwrap();
    assert_eq!(report.analysis_java_files, Elsewhere);
    assert!(p.analysis_files.is_empty() && report.analysis_files.is_empty());
    assert_eq!(saved_analysis(&product), analysis);
}

/// R09-3: a `java -jar` engine's JAR in the Java folder is offered, copied (the command keeps its
/// `java`) and, without the copy, reported as still using the Java files.
#[test]
fn a_java_jar_engine_brings_its_jar() {
    use JavaEngineFiles::*;
    let setup = |root: &Path| {
        let java = root.join("Lizzie Next");
        write(&java.join("engines/leela.jar"), b"a jar of 13 b");
        let config = json!({ "leelaz": { "engine-settings-list": [{ "name": "Jar", "command": "java -jar engines/leela.jar gtp" }] } });
        write(&java.join("config.txt"), config.to_string().as_bytes());
        java
    };
    let tmp = tempfile::tempdir().unwrap();
    let java = setup(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert_eq!((p.engines[0].java_files, p.engine_copy_bytes), (InJavaFolders, Some(13)));
    let report = copy_and_apply(&mut wb, p.id).unwrap().unwrap();
    assert_eq!(report.engines[0].java_files, Copied);
    std::fs::rename(&java, tmp.path().join("moved away")).unwrap();
    let command = read_back_commands(&product)[0].clone();
    let tokens = split_command(&command);
    assert_eq!((tokens[0].as_str(), tokens[1].as_str(), tokens[3].as_str()), ("java", "-jar", "gtp"), "{command}");
    assert!(Path::new(&tokens[2]).starts_with(storage(&product).resources_dir.join("java-import/engines")), "{command}");
    assert_eq!(std::fs::read(&tokens[2]).unwrap(), b"a jar of 13 b");

    let tmp = tempfile::tempdir().unwrap();
    let java = setup(tmp.path());
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    let report = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(report.engines[0].java_files, InJavaFolders);
}

/// R09-4: two changed configs of one file name each keep their bytes, in the command's order.
#[test]
fn two_changed_configs_of_one_name_keep_their_own_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Lizzie Next", json!([{ "name": "Two", "isDefault": true,
        "command": "engines/katago/linux-x64/katago gtp -model weights/net.bin.gz -config a/tuning.cfg -config b/tuning.cfg" }]), json!({}));
    write(&java.join("a/tuning.cfg"), b"# A\nmaxVisits = 100\n");
    write(&java.join("b/tuning.cfg"), b"# B\nnumSearchThreads = 7\n");
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    copy_and_apply(&mut wb, p.id).unwrap().unwrap();
    std::fs::rename(&java, tmp.path().join("moved away")).unwrap();
    let command = read_back_commands(&product)[0].clone();
    let bytes: Vec<Vec<u8>> = option_values(&command, "-config").iter().map(|c| std::fs::read(c).unwrap()).collect();
    assert_eq!(bytes, [b"# A\nmaxVisits = 100\n".to_vec(), b"# B\nnumSearchThreads = 7\n".to_vec()], "{command}");
}

/// Two changed configs whose names differ only by letter case are two files on Windows and macOS
/// too: each keeps its bytes and the command names two distinct files.
#[test]
fn two_changed_configs_whose_names_differ_only_by_case_keep_their_own_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Lizzie Next", json!([{ "name": "Two", "isDefault": true,
        "command": "engines/katago/linux-x64/katago gtp -model weights/net.bin.gz -config a/Gtp.cfg -config b/gtp.cfg" }]), json!({}));
    write(&java.join("a/Gtp.cfg"), b"# A upper\nmaxVisits = 100\n");
    write(&java.join("b/gtp.cfg"), b"# B lower\nnumSearchThreads = 7\n");
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    copy_and_apply(&mut wb, p.id).unwrap().unwrap();
    std::fs::rename(&java, tmp.path().join("moved away")).unwrap();
    let command = read_back_commands(&product)[0].clone();
    let configs = option_values(&command, "-config");
    assert_eq!(configs.len(), 2, "{command}");
    assert_ne!(configs[0].to_lowercase(), configs[1].to_lowercase(), "{command}");
    let bytes: Vec<Vec<u8>> = configs.iter().map(|c| std::fs::read(c).unwrap()).collect();
    assert_eq!(bytes, [b"# A upper\nmaxVisits = 100\n".to_vec(), b"# B lower\nnumSearchThreads = 7\n".to_vec()], "{command}");
}

/// The 引擎对战 sides Java remembers follow the engine they name: with the copy they name the
/// copies (in the settings file's relative form) and still select that engine after a restart
/// once the Java folder is gone; without it they keep the Java files.
#[test]
fn remembered_match_engines_follow_the_copied_engine() {
    let engines = json!([
        { "name": "Kata GTP", "isDefault": true, "command": "engines/katago/linux-x64/katago gtp -model weights/net.bin.gz -config engines/katago/configs/gtp.cfg" },
        { "name": "Kata mine", "command": KATA_MINE },
    ]);
    let ui = json!({
        "engine-pk-black-commands": KATA_MINE, "engine-pk-black-name": "Kata mine",
        "engine-pk-white-commands": KATA_MINE, "engine-pk-white-name": "Kata mine",
    });
    for copy in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_with(tmp.path(), "Lizzie Next", engines.clone(), ui.clone());
        let product = tmp.path().join("product");
        {
            let mut wb = workbench(&product, Recorder::default());
            let p = preview(&mut wb, &java);
            if copy {
                copy_and_apply(&mut wb, p.id).unwrap().unwrap();
            } else {
                wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
            }
        }
        let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(storage(&product).config_file).unwrap()).unwrap();
        let sides = [&raw["matches"]["first"]["commands"], &raw["matches"]["second"]["commands"]];
        if copy {
            std::fs::rename(&java, tmp.path().join("moved away")).unwrap();
            for side in sides {
                assert_eq!(side.as_str(), Some(saved_commands(&product)[1].as_str()), "copy");
                assert!(side.as_str().unwrap().starts_with("\"{resources}"), "{side}");
            }
        } else {
            for side in sides {
                assert!(side.as_str().unwrap().contains(&s(&java.join("configs/mine.cfg"))), "{side}");
            }
        }
        let mut wb = workbench(&product, Recorder::default());
        let view = wb.view(false).settings.matches;
        assert_eq!((view.first_engine, view.second_engine), (Some(1), Some(1)), "copy {copy}");
        assert!(missing_files(&view.settings.first.commands).is_empty(), "copy {copy}: {}", view.settings.first.commands);
    }
}

/// A changed config requires a new preview, even for a factory file.
#[test]
fn a_config_changed_after_the_preview_is_not_taken_for_the_shipped_one() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Lizzie Next", json!([{ "name": "Kata GTP", "isDefault": true,
        "command": "engines/katago/linux-x64/katago gtp -model weights/net.bin.gz -config engines/katago/configs/gtp.cfg" }]), json!({}));
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let changed = b"# changed after the preview\nmaxVisits = 1\n";
    write(&java.join("engines/katago/configs/gtp.cfg"), changed);
    let before = product_files(&product);
    let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
    assert!(wb.finish_java_engine_copy(p.id, job.run(|_, _| {})).is_err());
    assert_eq!(product_files(&product), before);
    let p = preview(&mut wb, &java);
    copy_and_apply(&mut wb, p.id).unwrap().unwrap();
    let gtp = storage(&product).resources_dir.join("configs/gtp.cfg");
    assert!(!gtp.exists(), "this program's gtp.cfg was made from the changed config");
    let command = read_back_commands(&product)[0].clone();
    assert_eq!(std::fs::read(&option_values(&command, "-config")[0]).unwrap(), changed, "{command}");
}

/// R09-5: a weight that was this program's catalog model when the copy was planned and changed
/// before it is staged is not taken for that model: staging refuses (nothing kept), or the
/// command names a weight of the bytes copied.
#[test]
fn a_weight_changed_after_the_plan_is_not_taken_for_this_programs_model() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Lizzie Next", json!([{ "name": "Kata mine", "command": KATA_MINE }]), json!({}));
    let weight = java.join("weights/net.bin.gz");
    let mut catalog = Catalog::embedded().unwrap();
    let model = catalog.models.get_mut("b10-lightweight").unwrap();
    model.size_bytes = std::fs::metadata(&weight).unwrap().len();
    model.sha256 = lizzie_core::resources::sha256_file(&weight).unwrap();
    let file_name = model.file_name.clone();
    let resources = tmp.path().join("resources");
    let store = ResourceStore::new(&resources);
    let candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
    let first = &candidate.mapped.engines.as_ref().unwrap()[0].profile;
    let (engines, command) = ([(0, first.id.clone())], first.command.clone());
    let cancel = std::sync::atomic::AtomicBool::new(false);
    // This program has the model.
    let plan = engine_files::plan(&candidate.engine_files, &engines, &store, &catalog).unwrap();
    plan.stage(&cancel, |_, _| {}).unwrap().commit(&store, &catalog).unwrap().keep();
    assert!(resources.join("weights").join(&file_name).is_file());
    let before = snapshot(&resources);

    let plan = engine_files::plan(&candidate.engine_files, &engines, &store, &catalog).unwrap();
    std::fs::write(&weight, b"another weight 18b").unwrap();
    match plan.stage(&cancel, |_, _| {}) {
        Err(_) => assert_eq!(snapshot(&resources), before),
        Ok(staged) => {
            let copied = staged.commit(&store, &catalog).unwrap();
            let rewritten = copied.rewrite(0, &command).unwrap();
            copied.keep();
            let used = option_values(&rewritten, "-model")[0].clone();
            assert_eq!(std::fs::read(&used).unwrap(), b"another weight 18b", "{rewritten}");
        }
    }
}

/// R09-6: an import that has put its files in place and then fails takes them back without
/// removing files another import, applied meanwhile, uses. The first import waits, after placing
/// its files, on reading a strength model's display name, here a FIFO.
#[cfg(unix)]
#[test]
fn a_failed_import_never_removes_files_another_import_uses() {
    let tmp = tempfile::tempdir().unwrap();
    let java_a = java_with(tmp.path(), "Java A", json!([{ "name": "Kata mine", "isDefault": true, "command": KATA_MINE }]), json!({}));
    write(&java_a.join("strength-models/m/booster.json"), b"{}");
    let fifo = java_a.join("strength-models/m/display-name.txt");
    assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let product = tmp.path().join("product");
    // A model folder of the same name makes A read the display name.
    std::fs::create_dir_all(product.join("data/resources/strength-models/m")).unwrap();
    let resources = storage(&product).resources_dir;

    let mut wb_b = workbench(&product, Recorder::default());
    let before = product_files(&product);
    let original_commands = read_back_commands(&product);
    let (tx, rx) = std::sync::mpsc::channel();
    let (product_a, java_a2) = (product.clone(), java_a.clone());
    let a = std::thread::spawn(move || {
        let mut wb = workbench(&product_a, Recorder::default());
        let p = preview(&mut wb, &java_a2);
        tx.send(copy_and_apply(&mut wb, p.id).map(|r| r.is_ok()).map_err(|e| e.message)).unwrap();
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while std::fs::read_dir(resources.join("java-import/engines")).map_or(true, |mut d| d.next().is_none()) {
        assert!(std::time::Instant::now() < deadline, "A never placed its engine folder");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(rx.try_recv().is_err(), "A is still applying");

    // B uses A's program folder and weight (A's work directory is B's program folder).
    let java_b = java_with(tmp.path(), "Java B", json!([{ "name": "B", "isDefault": true, "command": format!("\"{}\" gtp -model \"{}\"",
        s(&java_a.join("engines/katago/linux-x64/katago")), s(&java_a.join("weights/net.bin.gz"))) }]), json!({}));
    let p = wb_b.preview_java_import(java_import::read(&JavaSource::new(&java_b, Some(&java_a))).unwrap());
    let in_flight = product_files(&product);
    let b_first = copy_and_apply(&mut wb_b, p.id);
    let after_attempt = product_files(&product);

    // A fails at its settings write.
    let st = storage(&product);
    let aside = product.join("settings aside");
    let had = st.config_file.exists();
    if had {
        std::fs::rename(&st.config_file, &aside).unwrap();
    }
    std::fs::create_dir_all(&st.config_file).unwrap();
    let writer = loop {
        use std::os::unix::fs::OpenOptionsExt;
        match std::fs::OpenOptions::new().write(true).custom_flags(0o4000 /* O_NONBLOCK */).open(&fifo) {
            Ok(f) => break f,
            Err(_) => {
                assert!(std::time::Instant::now() < deadline, "A never opened the FIFO");
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    };
    std::io::Write::write_all(&mut &writer, b"A model\n").unwrap();
    drop(writer);
    let a_result = rx.recv_timeout(std::time::Duration::from_secs(30)).unwrap();
    a.join().unwrap();
    std::fs::remove_dir(&st.config_file).unwrap();
    if had {
        std::fs::rename(&aside, &st.config_file).unwrap();
    }
    assert!(a_result.as_ref().is_err_and(|e| e.starts_with(SETTINGS_SAVE_FAILED)), "{a_result:?}");

    assert!(b_first.is_err(), "B must wait until A releases the import lock");
    assert_eq!(after_attempt, in_flight);
    assert_eq!(product_files(&product), before);
    assert_eq!(read_back_commands(&product), original_commands);
    let p = wb_b.preview_java_import(java_import::read(&JavaSource::new(&java_b, Some(&java_a))).unwrap());
    copy_and_apply(&mut wb_b, p.id).unwrap().unwrap();
    assert_eq!(ResourceStore::new(&resources).inventory().unwrap().weights.len(), 1);
    assert_eq!(snapshot(&resources.join("java-import/history")).len(), 1);
    let command = read_back_commands(&product)[0].clone();
    assert!(split_command(&command)[0].starts_with(&s(&resources)), "{command}");
    assert!(missing_files(&command).is_empty(), "{command}");
}

/// R09-7: a staging folder name already in use is left alone, after a stopped copy and after an
/// applied one.
#[test]
fn a_staging_name_in_use_is_left_alone() {
    for stop in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_with(tmp.path(), "Lizzie Next", json!([{ "name": "Kata mine", "isDefault": true, "command": KATA_MINE }]), json!({}));
        let product = tmp.path().join("product");
        let import = storage(&product).resources_dir.join("java-import");
        // Every name this test's copy could take (the counter is shared by the tests here).
        for n in 1..=2000u64 {
            write(&import.join(format!(".staging-{}-{n}", std::process::id())).join("SENTINEL.txt"), format!("{n}").as_bytes());
        }
        let sentinels = |dir: &Path| snapshot(dir).into_iter().filter(|(p, _)| p.ends_with("SENTINEL.txt")).collect::<Vec<_>>();
        let before = sentinels(&import);
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        if stop {
            let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
            let staged = job.run(|_, _| {
                wb.cancel_java_engine_copy();
            });
            assert!(!wb.finish_java_engine_copy(p.id, staged).unwrap());
        } else {
            copy_and_apply(&mut wb, p.id).unwrap().unwrap();
        }
        assert_eq!(sentinels(&import), before, "stopped {stop}");
    }
}

/// A stop that comes once the copy has copied everything still stops it: nothing is kept and the
/// import, applied after all, uses the Java files.
#[test]
fn a_stop_after_the_copy_finished_copying_keeps_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let before = product_files(&product);
    let p = preview(&mut wb, &java);
    let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
    let staged = job.run(|_, _| {});
    assert!(staged.is_ok());
    assert!(wb.cancel_java_engine_copy());
    assert!(!wb.finish_java_engine_copy(p.id, staged).unwrap(), "stopped");
    assert_eq!(product_files(&product), before);
    let report = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert_eq!(report.engines[0].java_files, JavaEngineFiles::InJavaFolders);
}

#[test]
fn stopping_after_staging_before_settings_does_not_publish_any_resource() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let original = read_back_commands(&product);
    let p = preview(&mut wb, &java);
    let before = product_files(&product);
    let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
    assert!(wb.finish_java_engine_copy(p.id, job.run(|_, _| {})).unwrap());
    assert!(wb.cancel_java_engine_copy());
    assert_eq!(wb.apply_java_import(p.id, &[], false, false, true, None).unwrap(), Err(lizzie_core::workbench::IMPORT_COPY_STOPPED));
    assert_eq!(product_files(&product), before);
    assert_eq!(read_back_commands(&product), original);
    import_with_copy(&mut wb, p.id);
    assert_eq!(std::fs::read_dir(storage(&product).resources_dir.join("java-import/history")).unwrap().count(), 1);
}

/// A blocked product config does not prevent importing Java's own independent file.
#[test]
fn a_folder_in_place_of_this_programs_gtp_cfg_is_not_taken_for_it() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    std::fs::create_dir_all(storage(&product).resources_dir.join("configs/gtp.cfg")).unwrap();
    let p = preview(&mut wb, &java);
    copy_and_apply(&mut wb, p.id).unwrap().unwrap();
    assert!(storage(&product).resources_dir.join("configs/gtp.cfg").is_dir());
    assert_eq!(std::fs::read(&option_values(&read_back_commands(&product)[0], "-config")[0]).unwrap(), JAVA_GTP);
}

/// A weight receipt left without its weight, where a copied weight is recorded, is as it was
/// once a failed import takes its files back.
#[test]
fn a_failed_import_keeps_a_weight_receipt_that_was_there_before() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let receipt = storage(&product).resources_dir.join("weights/net.bin.gz.resource.json");
    write(&receipt, br#"{"sha256":"00","size":1,"modified_nanos":0,"catalog_model_id":null}"#);
    let before = product_files(&product);
    let p = preview(&mut wb, &java);
    copy_and_fail_apply(&mut wb, &product, p.id);
    assert_eq!(product_files(&product), before);
}

// ---- Where the engine files really are, one copy of a weight, and drives without hard links.

#[test]
fn shared_and_independent_equal_configs_survive_reopen_and_local_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java folder", json!([
        {"name":"A", "command":"engines/katago/linux-x64/katago gtp -config a/gtp.cfg -config b/gtp.cfg"},
        {"name":"B", "command":"engines/katago/linux-x64/katago gtp -config a/sub/../gtp.cfg"},
        {"name":"Independent", "command":"engines/katago/linux-x64/katago gtp -config b/gtp.cfg"}
    ]), json!({}));
    std::fs::create_dir_all(java.join("a/sub")).unwrap();
    for name in ["a/gtp.cfg", "b/gtp.cfg"] { write(&java.join(name), JAVA_GTP); }
    let product = tmp.path().join("product");
    let resources = storage(&product).resources_dir;
    write(&resources.join("configs/gtp.cfg"), JAVA_GTP);
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let report = import_with_copy(&mut wb, p.id).0;
    drop(wb);
    let configs = |commands: &[String]| commands.iter().map(|c| option_values(c, "-config")).collect::<Vec<_>>();
    let old = configs(&read_back_commands(&product));
    assert_eq!(old[0], [old[1][0].clone(), old[2][0].clone()]);
    assert_ne!(old[1], old[2]);
    assert_eq!(holding(&resources, JAVA_GTP).len(), 3);
    assert_eq!(report.engines[0].files[1].users, [1]);
    assert_eq!(report.engines[0].files[2].users, [2]);
    write(Path::new(&old[1][0]), b"edited");
    let read: Vec<Vec<_>> = configs(&read_back_commands(&product)).iter().map(|paths| {
        paths.iter().map(|path| std::fs::read(path).unwrap()).collect()
    }).collect();
    assert_eq!(read, [vec![b"edited".to_vec(), JAVA_GTP.to_vec()], vec![b"edited".to_vec()], vec![JAVA_GTP.to_vec()]]);
    assert_eq!(std::fs::read(resources.join("configs/gtp.cfg")).unwrap(), JAVA_GTP);
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let choice = p.engines[0].files[1].config.as_ref().unwrap().source_choice.clone();
    let prepare = wb.java_file_selection(p.id, vec![], vec![choice]).unwrap();
    wb.finish_java_file_selection(prepare());
    import_with_copy(&mut wb, p.id);
    let new = configs(&read_back_commands(&product));
    assert_eq!(new[0][0], new[1][0]);
    assert_ne!(new[1], old[1]);
    assert_eq!(new[2], old[2]);
    assert_eq!(std::fs::read(&old[1][0]).unwrap(), b"edited");
    assert_eq!(std::fs::read(&new[1][0]).unwrap(), JAVA_GTP);
}

fn config_files(product: &Path) -> Vec<PathBuf> {
    read_back_commands(product).iter().map(|cmd| PathBuf::from(&option_values(cmd, "-config")[0])).collect()
}

fn plan_configs(wb: &mut Workbench, id: u64, indices: &[u32], decisions: Vec<String>)
    -> (u64, Vec<lizzie_core::api::JavaEngineRow>) {
    let prepare = wb.java_engine_selection(id, indices, decisions).unwrap();
    match wb.finish_java_engine_selection(prepare()) {
        lizzie_core::api::CommandResult::JavaEnginesPlan { plan, rows, error: None, .. } => (plan, rows),
        result => panic!("{result:?}"),
    }
}

fn stage_selection(wb: &mut Workbench, id: u64, plan: u64, indices: &[u32]) {
    let job = wb.selected_engine_copy(id, plan, indices).unwrap();
    assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
}

fn shared_batch(root: &Path) -> PathBuf {
    let java = java_with(root, "Java", json!([
        {"id":"A","name":"Alpha","command": KATA_MINE},
        {"id":"B","name":"Beta","command": format!("{KATA_MINE} -b")},
        {"id":"C","name":"Gamma","command": format!("{KATA_MINE} -c")},
        {"id":"D","name":"Delta","command": KATA_MINE.replace("mine.cfg", "other.cfg")}
    ]), json!({}));
    std::fs::copy(java.join("configs/mine.cfg"), java.join("configs/other.cfg")).unwrap();
    java
}

fn append_copies(wb: &mut Workbench, source: &JavaSource, indices: &[u32]) {
    let id = wb.preview_java_engines(java_import::read_engines(source).unwrap()).id;
    let plan = selected_plan(wb, id, indices).0;
    stage_selection(wb, id, plan, indices);
    wb.apply_java_engines(id, &additions(indices), false, Some(plan), java_import::read_engines(source).unwrap()).unwrap().unwrap();
}

#[test]
fn either_import_mode_can_follow_the_other_across_reopen_with_only_a_hard_link_in_common() {
    for full_first in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let java = shared_batch(tmp.path());
        let product = tmp.path().join("product");
        let source = JavaSource::new(&java, None);
        let settings = java.join("config.txt");
        let mut all: serde_json::Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
        let rows = all["leelaz"]["engine-settings-list"].as_array_mut().unwrap();
        rows[2]["command"] = json!(KATA_MINE.replace("mine.cfg", "alias.cfg"));
        std::fs::hard_link(java.join("configs/mine.cfg"), java.join("configs/alias.cfg")).unwrap();
        write(&settings, json!({"leelaz":{"engine-settings-list": &rows[..2]}}).to_string().as_bytes());
        let mut wb = workbench(&product, Recorder::default());
        if full_first {
            let p = preview(&mut wb, &java);
            import_with_copy(&mut wb, p.id);
        } else { append_copies(&mut wb, &source, &[0, 1]); }
        drop(wb);
        let pair = config_files(&product);
        assert_eq!(pair[0], pair[1]);
        write(&settings, all.to_string().as_bytes());
        let mut wb = workbench(&product, Recorder::default());
        if full_first {
            let p = wb.preview_java_engines(java_import::read_engines(&source).unwrap());
            assert!(p.rows[0].conflicts.iter().any(|c| c.previous_import && c.differences.is_empty()));
            let (_, rows, _) = selected_plan(&mut wb, p.id, &[2, 3]);
            let h = rows[2].files[2].config.as_ref().unwrap();
            assert_eq!(h.versions[0].users, ["#1 Alpha", "#2 Beta"]);
            assert!(rows[3].files[2].config.is_none());
            append_copies(&mut wb, &source, &[2, 3]);
        } else {
            let p = preview(&mut wb, &java);
            assert_eq!(p.engines[2].files[2].config.as_ref().unwrap().versions[0].users, ["#1 Alpha", "#2 Beta"]);
            assert!(p.engines[3].files[2].config.is_none());
            import_with_copy(&mut wb, p.id);
        }
        drop(wb);
        let paths = config_files(&product);
        assert_eq!(paths[..3], [pair[0].clone(), pair[0].clone(), pair[0].clone()]);
        write(&pair[0], b"local");
        assert_eq!(std::fs::read(&paths[2]).unwrap(), b"local");
        assert_eq!(std::fs::read(&paths[3]).unwrap(), b"numSearchThreads = 3\n");
    }
}

/// The folder with engines copied from Java goes to another disk: a configuration two of them
/// share is still one file, and importing from Java again knows the copies.
#[test]
fn copies_keep_their_shared_configuration_and_their_source_on_another_disk() {
    use lizzie_core::storage::location::{self, FolderPlace};
    use lizzie_core::storage::moving::{self, Record, Resumed};

    let tmp = tempfile::tempdir().unwrap();
    let java = shared_batch(tmp.path());
    let settings_file = java.join("config.txt");
    let mut all: serde_json::Value = serde_json::from_slice(&std::fs::read(&settings_file).unwrap()).unwrap();
    std::fs::hard_link(java.join("configs/mine.cfg"), java.join("configs/alias.cfg")).unwrap();
    let rows = all["leelaz"]["engine-settings-list"].as_array_mut().unwrap();
    rows[2]["command"] = json!(KATA_MINE.replace("mine.cfg", "alias.cfg"));
    write(&settings_file, json!({"leelaz":{"engine-settings-list": &rows[..2]}}).to_string().as_bytes());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    import_with_copy(&mut wb, p.id);
    drop(wb);

    // Moved, and the program ended right after the switch: the start finishes it.
    let (data, from) = (storage(&product).data_dir, storage(&product).resources_dir);
    write(&from.join(lizzie_core::storage::folder::MARKER), b"");
    let disk = tmp.path().join("disk");
    let to = disk.join("moved");
    std::fs::create_dir_all(&disk).unwrap();
    let files = move_files::Fake { other_volume: Some(disk), coarse_times: true, ..Default::default() };
    let record = Record { local_data: data.clone(), named: None, left: Vec::new() };
    let survey = moving::survey(&from, &files).unwrap();
    let mut moved = moving::begin(&from, &to, &survey, record, &files, &mut |_, _| true).unwrap();
    moved.switch(Some(to.clone()), Vec::new(), &files).unwrap();
    let found = location::read(&data, FolderPlace::Default);
    assert_eq!(found.folder, to);
    let resumed = moving::resume(&data, &found, Some(&storage(&product).config_file), &files);
    assert!(matches!(resumed, Some(Resumed::Done(ended)) if ended.remaining.is_empty() && ended.pending.is_none()));
    assert!(!from.exists());

    write(&settings_file, all.to_string().as_bytes());
    let source = JavaSource::new(&java, None);
    let moved_storage = Storage { resources_dir: to.clone(), folder_place: FolderPlace::Chosen, ..storage(&product) };
    let mut wb = Workbench::new(moved_storage, Some("en-US"), Box::new(Recorder::default()), Vec::new());
    let id = wb.preview_java_engines(java_import::read_engines(&source).unwrap()).id;
    let rows = selected_plan(&mut wb, id, &[2]).1;
    let config = rows[2].files[2].config.as_ref().expect("the shared configuration is known");
    assert_eq!(config.versions[0].users, ["#1 Alpha", "#2 Beta"]);
    append_copies(&mut wb, &source, &[2]);
    let paths: Vec<String> = wb.config().engine.engines.iter().map(|e| option_values(&e.command, "-config")[0].clone()).collect();
    assert_eq!(paths.len(), 3);
    assert!(paths.iter().all(|path| *path == paths[0] && Path::new(path).starts_with(&to)), "{paths:?}");
}

#[test]
fn a_choice_for_one_name_does_not_expand_to_more_selected_hard_links_or_a_later_source() {
    let tmp = tempfile::tempdir().unwrap();
    let java = shared_batch(tmp.path());
    let source = JavaSource::new(&java, None);
    let product = tmp.path().join("product");
    let settings = java.join("config.txt");
    let first = java.join("configs/mine.cfg");
    let alias = java.join("configs/other.cfg");
    std::fs::remove_file(&alias).unwrap();
    std::fs::hard_link(&first, &alias).unwrap();
    let mut wb = workbench(&product, Recorder::default());
    append_copies(&mut wb, &source, &[0, 1]);
    let local = config_files(&product)[0].clone();
    write(&local, b"manual");
    let id = wb.preview_java_engines(java_import::read_engines(&source).unwrap()).id;
    let (_, rows) = plan_configs(&mut wb, id, &[2], vec![]);
    let choice = rows[2].files[2].config.as_ref().unwrap();
    let (token, rows) = plan_configs(&mut wb, id, &[2, 3], vec![choice.versions[0].choice.clone()]);
    assert!(wb.selected_engine_copy(id, token, &[2, 3]).is_none());
    assert_eq!(rows[2].files[2].config, rows[3].files[2].config);
    assert!(rows[2].files[2].config.as_ref().unwrap().selected.is_none());
    let raw = std::fs::read_to_string(&settings).unwrap();
    write(&settings, raw.replace("Gamma", "Another").as_bytes());
    let id = wb.preview_java_engines(java_import::read_engines(&source).unwrap()).id;
    let (_, rows) = plan_configs(&mut wb, id, &[2], vec![]);
    assert_ne!(choice.identity, rows[2].files[2].config.as_ref().unwrap().identity);
    // Replacing one name by an independent file with the same bytes splits the pair.
    std::fs::remove_file(&alias).unwrap();
    std::fs::copy(&first, &alias).unwrap();
    let id = wb.preview_java_engines(java_import::read_engines(&source).unwrap()).id;
    let (_, rows) = plan_configs(&mut wb, id, &[2, 3], vec![]);
    assert!(rows[2].files[2].config.is_some());
    assert!(rows[3].files[2].config.is_none());
    // Even a matching receipt cannot license a managed destination linked to Java.
    std::fs::remove_file(&local).unwrap();
    std::fs::hard_link(&first, &local).unwrap();
    let before = product_files(&product);
    let prepare = wb.java_engine_selection(id, &[2], vec![]).unwrap();
    assert!(matches!(wb.finish_java_engine_selection(prepare()),
        lizzie_core::api::CommandResult::JavaEnginesPlan { error: Some(_), .. }));
    assert_eq!(product_files(&product), before);
}

#[test]
fn config_versions_track_both_edits_and_reject_cross_source_or_obsolete_choices() {
    use lizzie_core::api::ConfigChange;
    let tmp = tempfile::tempdir().unwrap();
    let java = shared_batch(tmp.path());
    let product = tmp.path().join("product");
    let source = JavaSource::new(&java, None);
    let read = || java_import::read_engines(&source).unwrap();
    let mut wb = workbench(&product, Recorder::default());
    append_copies(&mut wb, &source, &[0, 1, 3]);
    let old = config_files(&product);
    write(&old[0], b"local");
    write(&old[2], b"other local");
    let id = wb.preview_java_engines(read()).id;
    let (token, rows) = plan_configs(&mut wb, id, &[2], vec![]);
    let earlier = &rows[2].files[2].config.as_ref().unwrap().versions[0];
    assert_eq!(earlier.change, ConfigChange::Local);
    assert!(wb.selected_engine_copy(id, token, &[2]).is_none());
    write(&java.join("configs/mine.cfg"), b"source 2");
    let id = wb.preview_java_engines(read()).id;
    let (token, rows) = plan_configs(&mut wb, id, &[2, 3], vec![earlier.choice.clone()]);
    let both = rows[2].files[2].config.as_ref().unwrap();
    assert_eq!(both.versions[0].change, ConfigChange::Both);
    assert_eq!(both.selected, None);
    assert!(wb.selected_engine_copy(id, token, &[2, 3]).is_none());
    let local = both.versions[0].choice.clone();
    let (token, rows) = plan_configs(&mut wb, id, &[3], vec![local.clone()]);
    assert!(rows[3].files[2].config.as_ref().unwrap().selected.is_none());
    assert!(wb.selected_engine_copy(id, token, &[3]).is_none());
    let (token, _) = plan_configs(&mut wb, id, &[2], vec![local.clone()]);
    stage_selection(&mut wb, id, token, &[2]);
    write(&old[0], b"local 2");
    assert!(wb.apply_java_engines(id, &additions(&[2]), false, Some(token), read()).is_err());
    assert_eq!(config_files(&product), old);
    let (token, rows) = plan_configs(&mut wb, id, &[2], vec![local]);
    assert!(wb.selected_engine_copy(id, token, &[2]).is_none());
    let current = &rows[2].files[2].config.as_ref().unwrap().versions[0];
    let (token, _) = plan_configs(&mut wb, id, &[2], vec![current.choice.clone()]);
    stage_selection(&mut wb, id, token, &[2]);
    wb.apply_java_engines(id, &additions(&[2]), false, Some(token), read()).unwrap().unwrap();
    assert_eq!(config_files(&product)[3], old[0]);
    assert_eq!(std::fs::read(&old[0]).unwrap(), b"local 2");
    let mut wb = workbench(&product, Recorder::default());
    let id = wb.preview_java_engines(read()).id;
    let (_, rows) = plan_configs(&mut wb, id, &[2], vec![]);
    assert_eq!(rows[2].files[2].config.as_ref().unwrap().versions[0].change, ConfigChange::Unchanged);
    write(&java.join("configs/mine.cfg"), b"source 3");
    let id = wb.preview_java_engines(read()).id;
    let (token, rows) = plan_configs(&mut wb, id, &[2], vec![]);
    let source_only = rows[2].files[2].config.as_ref().unwrap();
    assert_eq!(source_only.versions[0].change, ConfigChange::Source);
    assert_eq!(source_only.selected.as_ref(), Some(&source_only.source_choice));
    stage_selection(&mut wb, id, token, &[2]);
    wb.apply_java_engines(id, &additions(&[2]), false, Some(token), read()).unwrap().unwrap();
    let paths = config_files(&product);
    assert_eq!(std::fs::read(&paths[4]).unwrap(), b"source 3");
    assert_eq!(std::fs::read(&paths[0]).unwrap(), b"local 2");
    let id = wb.preview_java_engines(read()).id;
    let (_, rows) = plan_configs(&mut wb, id, &[0], vec![]);
    let current = &rows[0].files[2];
    assert_eq!(current.destination.as_deref(), paths[4].to_str());
    let versions = &current.config.as_ref().unwrap().versions;
    assert_eq!(versions.len(), 2);
    assert!(versions.iter().any(|v| v.users == ["#1 Alpha", "#2 Beta", "#4 Gamma"]));
    assert!(versions.iter().any(|v| v.users == ["#5 Gamma (2)"]));
}

#[test]
fn hard_linked_implicit_config_tracks_the_chosen_version_but_not_an_equal_replacement() {
    let tmp = tempfile::tempdir().unwrap();
    let java = shared_batch(tmp.path());
    let folder = java.join("engines/katago/linux-x64");
    let source = JavaSource::new(&java, None);
    std::fs::hard_link(java.join("configs/mine.cfg"), folder.join("default.cfg")).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    append_copies(&mut wb, &source, &[0, 1]);
    let old = config_files(&product);
    let implicit = |index: usize| PathBuf::from(&split_command(&read_back_commands(&product)[index])[0]).with_file_name("default.cfg");
    let previous = implicit(0);
    assert!(same_file::is_same_file(&previous, &old[0]).unwrap());
    // The directory still looks byte-for-byte identical; it lost a relationship.
    std::fs::remove_file(&previous).unwrap();
    std::fs::copy(&old[0], &previous).unwrap();
    let mut wb = workbench(&product, Recorder::default());
    append_copies(&mut wb, &source, &[2]);
    let current = implicit(2);
    assert_ne!(current, previous);
    assert!(same_file::is_same_file(&current, &old[0]).unwrap());
    write(&old[0], b"batch edit");
    assert_eq!(std::fs::read(current).unwrap(), b"batch edit");
    assert_eq!(std::fs::read(previous).unwrap(), b"numSearchThreads = 3\n");
    assert_eq!(std::fs::read(folder.join("default.cfg")).unwrap(), b"numSearchThreads = 3\n");
}

#[test]
fn full_copy_requires_its_current_version_choice_even_after_a_successful_append() {
    let tmp = tempfile::tempdir().unwrap();
    let java = shared_batch(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    append_copies(&mut wb, &JavaSource::new(&java, None), &[0, 1]);
    let old = config_files(&product);
    write(&old[0], b"local");
    let p = preview(&mut wb, &java);
    let local = p.engines[0].files[2].config.as_ref().unwrap().versions[0].choice.clone();
    let q = preview(&mut wb, &java);
    let config = q.engines[0].files[2].config.as_ref().unwrap();
    let plan = |wb: &mut Workbench, choice: &str| {
        let prepare = wb.java_file_selection(q.id, vec![], vec![choice.into()]).unwrap();
        match wb.finish_java_file_selection(prepare()) {
            lizzie_core::api::CommandResult::JavaImportFiles { revision, error: None, .. } => revision,
            result => panic!("{result:?}"),
        }
    };
    let stale = plan(&mut wb, &local);
    assert!(!wb.java_files_current(q.id, Some(stale), &[]));
    let use_local = plan(&mut wb, &config.versions[0].choice);
    assert!(wb.java_files_current(q.id, Some(use_local), &[]));
    let separate = plan(&mut wb, &config.source_choice);
    assert!(!wb.java_files_current(q.id, Some(use_local), &[]));
    assert!(wb.java_files_current(q.id, Some(separate), &[]));
    import_with_copy(&mut wb, q.id);
    let new = config_files(&product);
    assert_eq!(new[0], new[1]);
    assert_eq!(new[0], new[2]);
    assert_ne!(new[0], old[0]);
    assert_eq!(std::fs::read(&old[0]).unwrap(), b"local");
    assert_eq!(std::fs::read(&new[0]).unwrap(), b"numSearchThreads = 3\n");
}

#[test]
fn identical_sources_from_another_java_root_or_with_no_entry_binding_stay_independent() {
    for other in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let java = shared_batch(&tmp.path().join("first"));
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        append_copies(&mut wb, &JavaSource::new(&java, None), &[0, 1]);
        let old = config_files(&product);
        drop(wb);
        let source = if other {
            shared_batch(&tmp.path().join("second"))
        } else {
            let settings = storage(&product).config_file;
            let mut config: serde_json::Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
            let engine = config["engine"].as_object_mut().unwrap();
            assert!(engine.remove("javaOrigins").is_some());
            write(&settings, config.to_string().as_bytes());
            java
        };
        let mut wb = workbench(&product, Recorder::default());
        append_copies(&mut wb, &JavaSource::new(&source, None), &[2]);
        let next = config_files(&product);
        assert_ne!(next[2], old[0]);
        write(&old[0], b"local");
        assert_eq!(std::fs::read(&next[2]).unwrap(), b"numSearchThreads = 3\n");
    }
}

#[test]
fn only_a_confirmed_rebuild_can_restore_a_missing_copy_and_a_save_failure_rolls_it_back() {
    let tmp = tempfile::tempdir().unwrap();
    let java = shared_batch(tmp.path());
    let product = tmp.path().join("product");
    let source = JavaSource::new(&java, None);
    let read = || java_import::read_engines(&source).unwrap();
    let mut wb = workbench(&product, Recorder::default());
    append_copies(&mut wb, &source, &[0, 1]);
    let old = config_files(&product);
    std::fs::remove_file(&old[0]).unwrap();
    let history = storage(&product).resources_dir.join("java-import/history");
    let before = product_files(&product);
    let original = wb.config().engine.clone();
    let id = wb.preview_java_engines(read()).id;
    let (_, rows) = plan_configs(&mut wb, id, &[2], vec![]);
    let version = &rows[2].files[2].config.as_ref().unwrap().versions[0];
    assert_eq!(version.users, ["#1 Alpha", "#2 Beta"]);
    assert_eq!(version.change, lizzie_core::api::ConfigChange::Missing);
    for outcome in ["declined", "cancelled", "failed", "retry"] {
        let (plan, rows) = plan_configs(&mut wb, id, &[2], vec![version.choice.clone()]);
        assert_eq!(rows[2].files[2].destination.as_deref(), old[0].to_str());
        stage_selection(&mut wb, id, plan, &[2]);
        if outcome == "cancelled" { assert!(wb.cancel_selected_engine_copy(plan)); }
        let settings = storage(&product).config_file;
        let aside = product.join("config-aside");
        if outcome == "failed" {
            std::fs::rename(&settings, &aside).unwrap();
            std::fs::create_dir(&settings).unwrap();
        }
        let result = wb.apply_java_engines(id, &additions(&[2]), outcome != "declined", Some(plan), read());
        match outcome {
            "retry" => {
                let rows = result.unwrap().unwrap();
                let versions = &rows[2].files[2].config.as_ref().unwrap().versions;
                assert_eq!(versions.len(), 1);
                assert_eq!(versions[0].change, ConfigChange::Restored);
                assert_eq!(versions[0].users, ["#1 Alpha", "#2 Beta", "#3 Gamma"]);
                break;
            }
            "failed" => {
                std::fs::remove_dir(&settings).unwrap();
                std::fs::rename(aside, settings).unwrap();
                assert!(result.unwrap_err().message.starts_with(SETTINGS_SAVE_FAILED));
            }
            _ => assert!(result.unwrap().is_err()),
        }
        assert_eq!(wb.config().engine, original);
        assert_eq!(product_files(&product), before, "{outcome}");
        let reopened = Workbench::new(storage(&product), Some("en-US"), Box::new(Recorder::default()), vec![]);
        assert_eq!(reopened.config().engine, original);
    }
    assert_eq!(config_files(&product), [old[0].clone(), old[0].clone(), old[0].clone()]);
    assert_eq!(std::fs::read(&old[0]).unwrap(), b"numSearchThreads = 3\n");
    assert_eq!(std::fs::read_dir(history).unwrap().count(), 2);
    std::fs::remove_file(&old[0]).unwrap();
    std::fs::remove_file(java.join("configs/mine.cfg")).unwrap();
    let before = product_files(&product);
    let p = wb.preview_java_engines(read());
    // The earlier import is also a conflict. Explicitly keeping its missing source never
    // offers to restore it, nor skips confirmation.
    assert_eq!(p.rows[2].skip, Some(lizzie_core::api::JavaEngineSkip::Conflict));
    assert!(p.rows[2].can_keep_missing && !p.rows[2].problems.is_empty());
    let (plan, rows) = plan_configs(&mut wb, p.id, &[2], vec![]);
    assert!(rows[2].files.iter().all(|f| f.config.is_none()));
    stage_selection(&mut wb, p.id, plan, &[2]);
    assert_eq!(wb.apply_java_engines(p.id, &additions(&[2]), false, Some(plan), read()).unwrap(),
        Err(lizzie_core::workbench::IMPORT_NEEDS_REPLACE));
    assert_eq!(product_files(&product), before);
}

/// `dir` itself, or a link to it: every path below then differs from where the file really is.
#[cfg(unix)]
fn reached(dir: &Path, linked: bool) -> PathBuf {
    if !linked { return dir.to_path_buf(); }
    let (real, link) = (dir.join("real"), dir.join("link"));
    std::fs::create_dir(&real).unwrap();
    std::os::unix::fs::symlink(real, &link).unwrap();
    link
}

#[cfg(not(unix))]
fn reached(dir: &Path, _: bool) -> PathBuf { dir.to_path_buf() }

#[test]
fn lost_import_tree_does_not_reactivate_old_commands_even_after_retry() {
    for (embedded, linked) in [(false, false), (true, false), (false, true), (true, true)] {
        let tmp = tempfile::tempdir().unwrap();
        let root = reached(tmp.path(), linked);
        let product = root.join("product");
        let java = shared_batch(&root);
        if embedded { embed_config(&java); }
        let source = JavaSource::new(&java, None);
        let read = || java_import::read_engines(&source).unwrap();
        append_copies(&mut workbench(&product, Recorder::default()), &source, &[0, 1]);
        let st = storage(&product);
        let original = read_back_commands(&product);
        let program = PathBuf::from(&split_command(&original[0])[0]);
        let local = config_files(&product)[0].clone();
        std::fs::rename(st.resources_dir.join("java-import"), tmp.path().join("aside")).unwrap();
        let mut wb = workbench(&product, Recorder::default());
        let before = product_files(&product);
        let id = wb.preview_java_engines(read()).id;
        for trial in ["cancel", "fail", "retry"] {
            let (plan, rows, _) = selected_plan(&mut wb, id, &[2]);
            assert!(rows[2].files[2].config.is_none());
            stage_selection(&mut wb, id, plan, &[2]);
            match trial {
                "cancel" => {
                    assert!(wb.cancel_selected_engine_copy(plan));
                    assert!(wb.apply_java_engines(id, &additions(&[2]), false, Some(plan), read()).unwrap().is_err());
                }
                "fail" => {
                    let aside = tmp.path().join("settings");
                    std::fs::rename(&st.config_file, &aside).unwrap();
                    std::fs::create_dir(&st.config_file).unwrap();
                    let err = wb.apply_java_engines(id, &additions(&[2]), false, Some(plan), read()).unwrap_err();
                    std::fs::remove_dir(&st.config_file).unwrap();
                    std::fs::rename(aside, &st.config_file).unwrap();
                    assert!(err.message.starts_with(SETTINGS_SAVE_FAILED));
                }
                _ => { wb.apply_java_engines(id, &additions(&[2]), false, Some(plan), read()).unwrap().unwrap(); }
            }
            let reopened = read_back_commands(&product);
            assert_eq!(reopened[..2], original);
            assert!(!local.exists() && !program.exists());
            if trial == "retry" {
                assert!(config_files(&product)[2].exists());
                assert!(Path::new(&split_command(&reopened[2])[0]).exists());
            } else { assert_eq!(product_files(&product), before); }
        }
    }
}

#[test]
fn renamed_source_keeps_its_copy_but_an_equal_file_at_the_old_name_does_not() {
    for batches in [vec![vec![2, 3]], vec![vec![2], vec![3]], vec![vec![3], vec![2]]] {
        let tmp = tempfile::tempdir().unwrap();
        let java = shared_batch(tmp.path());
        let product = tmp.path().join("product");
        let source = JavaSource::new(&java, None);
        append_copies(&mut workbench(&product, Recorder::default()), &source, &[0]);
        let moved = java.join("configs/other.cfg");
        let original = java.join("configs/mine.cfg");
        std::fs::rename(&original, &moved).unwrap();
        std::fs::copy(&moved, &original).unwrap();
        for batch in &batches { append_copies(&mut workbench(&product, Recorder::default()), &source, batch); }
        let paths = config_files(&product);
        let c = if batches[0][0] == 2 { 1 } else { 2 };
        assert_eq!(paths[3 - c], paths[0]);
        write(&paths[c], b"private change");
        assert_eq!(std::fs::read(&paths[0]).unwrap(), std::fs::read(&moved).unwrap());
    }
}

#[test]
fn an_unreferenced_backup_link_does_not_hide_a_conflict_after_an_atomic_save() {
    let tmp = tempfile::tempdir().unwrap();
    let java = shared_batch(tmp.path());
    let product = tmp.path().join("product");
    let source = JavaSource::new(&java, None);
    let original = java.join("configs/mine.cfg");
    std::fs::hard_link(&original, java.join("backup.cfg")).unwrap();
    append_copies(&mut workbench(&product, Recorder::default()), &source, &[0, 1]);
    write(&config_files(&product)[0], b"local edit");
    let save = java.join("saved");
    write(&save, b"source edit");
    std::fs::rename(save, original).unwrap();
    let mut wb = workbench(&product, Recorder::default());
    let id = wb.preview_java_engines(java_import::read_engines(&source).unwrap()).id;
    let (plan, rows, _) = selected_plan(&mut wb, id, &[2]);
    assert_eq!(rows[2].files[2].config.as_ref().unwrap().versions[0].change, ConfigChange::Both);
    assert!(wb.selected_engine_copy(id, plan, &[2]).is_none());
}

fn embed_config(java: &Path) {
    let settings = java.join("config.txt");
    let embedded = "engines/katago/linux-x64/mine.cfg";
    let command = std::fs::read_to_string(&settings).unwrap().replace("configs/mine.cfg", embedded);
    write(&settings, command.as_bytes());
    std::fs::copy(java.join("configs/mine.cfg"), java.join(embedded)).unwrap();
}

#[test]
fn restoring_a_launch_alias_lists_all_affected_entries_even_without_origin_proof() {
    for form in ["indirect", "relative", #[cfg(unix)] "link"] {
        let tmp = tempfile::tempdir().unwrap();
        let java = shared_batch(tmp.path());
        if form == "relative" { embed_config(&java); }
        let source = JavaSource::new(&java, None);
        let product = tmp.path().join("product");
        append_copies(&mut workbench(&product, Recorder::default()), &source, &[0, 1]);
        let path = config_files(&product)[0].clone();
        let parent = path.parent().unwrap();
        let alias = match form {
            "relative" => PathBuf::from(path.file_name().unwrap()),
            #[cfg(unix)]
            "link" => {
                let alias = tmp.path().join("active.cfg");
                std::os::unix::fs::symlink(&path, &alias).unwrap();
                alias
            }
            _ => parent.join("..").join(parent.file_name().unwrap()).join(path.file_name().unwrap()),
        };
        let file = storage(&product).config_file;
        let mut settings: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let cmd = &mut settings["engine"]["engines"][1]["command"];
        let old = cmd.as_str().unwrap();
        *cmd = json!(old.replace(&option_values(old, "-config")[0], &s(&alias)));
        write(&file, settings.to_string().as_bytes());
        let command = &read_back_commands(&product)[1];
        let launch = lizzie_core::engine::gtp::prepare_launch(command, &[]).unwrap();
        let actual = launch.resolve(Path::new(&option_values(command, "-config")[0]));
        assert!(same_file::is_same_file(&actual, &path).unwrap());
        std::fs::remove_file(&path).unwrap();
        let mut wb = workbench(&product, Recorder::default());
        let read = || java_import::read_engines(&source).unwrap();
        let id = wb.preview_java_engines(read()).id;
        let (_, rows, _) = selected_plan(&mut wb, id, &[2]);
        let v = &rows[2].files[2].config.as_ref().unwrap().versions[0];
        assert_eq!(v.users, ["#1 Alpha", "#2 Beta"]);
        for confirmed in [false, true] {
            let (token, _) = plan_configs(&mut wb, id, &[2], vec![v.choice.clone()]);
            stage_selection(&mut wb, id, token, &[2]);
            let result = wb.apply_java_engines(id, &additions(&[2]), confirmed, Some(token), read()).unwrap();
            assert_eq!(result.is_ok(), confirmed);
            assert_eq!(actual.exists(), confirmed);
        }
        assert!(same_file::is_same_file(&actual, &config_files(&product)[2]).unwrap());
    }
}

#[test]
fn implicit_loader_and_explicit_name_recover_together_or_keep_a_detached_file_untouched() {
    for detached in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_with(tmp.path(), "Java", json!([
            {"name":"Alpha", "command":"engines/katago/linux-x64/katago gtp"},
            {"name":"Beta", "command":KATA_MINE}, {"name":"Gamma", "command":format!("{KATA_MINE} -c")}
        ]), json!({}));
        let source = JavaSource::new(&java, None);
        let product = tmp.path().join("product");
        std::fs::hard_link(java.join("configs/mine.cfg"), java.join("engines/katago/linux-x64/default.cfg")).unwrap();
        append_copies(&mut workbench(&product, Recorder::default()), &source, &[0, 1]);
        let loader = |commands: &[String]| PathBuf::from(&split_command(&commands[0])[0]).with_file_name("default.cfg");
        let commands = read_back_commands(&product);
        let default = loader(&commands);
        let local = PathBuf::from(&option_values(&commands[1], "-config")[0]);
        assert!(same_file::is_same_file(&local, &default).unwrap());
        if detached {
            std::fs::remove_file(&default).unwrap();
            std::fs::copy(&local, &default).unwrap();
        }
        std::fs::remove_file(&local).unwrap();
        let mut wb = workbench(&product, Recorder::default());
        let read = || java_import::read_engines(&source).unwrap();
        let id = wb.preview_java_engines(read()).id;
        let (_, rows, _) = selected_plan(&mut wb, id, &[2]);
        let h = rows[2].files[2].config.as_ref().unwrap();
        let version = &h.versions[0];
        let (token, _) = plan_configs(&mut wb, id, &[2], vec![version.choice.clone()]);
        let token = if detached {
            assert_eq!(version.change, ConfigChange::Unavailable);
            assert!(wb.selected_engine_copy(id, token, &[2]).is_none());
            plan_configs(&mut wb, id, &[2], vec![h.source_choice.clone()]).0
        } else {
            assert_eq!(version.users, ["#1 Alpha", "#2 Beta"]);
            token
        };
        stage_selection(&mut wb, id, token, &[2]);
        let result = wb.apply_java_engines(id, &additions(&[2]), !detached, Some(token), read()).unwrap().unwrap();
        let versions = &result[2].files[2].config.as_ref().unwrap().versions;
        let after = read_back_commands(&product);
        assert_eq!(loader(&after), default);
        let copied = PathBuf::from(&option_values(&after[2], "-config")[0]);
        write(&copied, b"changed");
        if detached {
            assert!(!local.exists());
            assert_eq!(versions[1].change, ConfigChange::Unavailable);
            assert_eq!(std::fs::read(default).unwrap(), b"numSearchThreads = 3\n");
        } else {
            assert_eq!(versions[0].change, ConfigChange::Restored);
            assert_eq!(versions[0].users, ["#1 Alpha", "#2 Beta", "#3 Gamma"]);
            assert_eq!(local, copied);
            assert_eq!(std::fs::read(default).unwrap(), b"changed");
        }
    }
}

#[test]
fn a_credential_in_initial_commands_needs_no_command_key_to_track_the_copied_file() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([
        {"name":"Alpha", "command":KATA_MINE, "initialCommand":"demo --token SAMPLE"},
        {"name":"Denied", "command":format!("{KATA_MINE} -d"), "initialCommand":"demo --token DENIED"}
    ]), json!({}));
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert!(p.engines.iter().all(|row| row.credential));
    let prepared = wb.java_file_selection(p.id, vec![0], vec![]).unwrap()();
    assert!(matches!(wb.finish_java_file_selection(prepared), lizzie_core::api::CommandResult::JavaImportFiles { error: None, .. }));
    let job = wb.java_engine_copy(p.id, &[0]).unwrap().unwrap();
    assert!(wb.finish_java_engine_copy(p.id, job.run(|_, _| {})).unwrap());
    let report = wb.apply_java_import(p.id, &[0], false, false, true, None).unwrap().unwrap();
    assert!(report.engines[1].files.is_empty());
    let engine = &wb.config().engine;
    assert!(engine.java_origins.is_empty());
    assert_eq!(engine.java_file_receipts.len(), 1);
    assert!(engine.java_file_receipts.contains_key(&engine.engines[0].id));
    drop(wb);
    for (path, bytes) in snapshot(&storage(&product).resources_dir.join("java-import/history")) {
        if path.extension().is_some() {
            let data = String::from_utf8(bytes).unwrap();
            assert!(!["SAMPLE", "DENIED", "demo", "--token", "-config"].iter().any(|part| data.contains(part)));
        }
    }
    write(&config_files(&product)[0], b"edited");
    let java = shared_batch(tmp.path());
    let mut wb = workbench(&product, Recorder::default());
    let id = wb.preview_java_engines(java_import::read_engines(&JavaSource::new(&java, None)).unwrap()).id;
    let (plan, rows, _) = selected_plan(&mut wb, id, &[2]);
    assert_eq!(rows[2].files[2].config.as_ref().unwrap().versions[0].change, ConfigChange::Local);
    assert!(wb.selected_engine_copy(id, plan, &[2]).is_none());
}

#[test]
fn full_restore_reports_only_surviving_users() {
    let tmp = tempfile::tempdir().unwrap();
    let java = shared_batch(tmp.path());
    let product = tmp.path().join("product");
    append_copies(&mut workbench(&product, Recorder::default()), &JavaSource::new(&java, None), &[0, 1]);
    let local = config_files(&product)[0].clone();
    std::fs::remove_file(&local).unwrap();
    write(&java.join("config.txt"), json!({"leelaz":{"engine-settings-list":[{"name":"Gamma", "command":KATA_MINE}]}}).to_string().as_bytes());
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let before = &p.engines[0].files[2].config.as_ref().unwrap().versions[0];
    assert_eq!(before.users, ["#1 Alpha", "#2 Beta"]);
    let plan = wb.java_file_selection(p.id, vec![], vec![before.choice.clone()]).unwrap()();
    wb.finish_java_file_selection(plan);
    let report = import_with_copy(&mut wb, p.id).0;
    let versions = &report.engines[0].files[2].config.as_ref().unwrap().versions;
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].change, ConfigChange::Restored);
    assert_eq!(versions[0].users, ["#1 Gamma"]);
    assert_eq!(config_files(&product), [local.clone()]);
    assert!(local.is_file());
}

#[test]
fn declined_program_cannot_supply_a_shared_model_or_receipt() {
    use lizzie_core::api::CommandResult;
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([
        {"name":"A", "command":KATA_MINE},
        {"name":"B", "command":"declined/katago gtp -model declined/secret.bin.gz --token DEMO"}
    ]), json!({}));
    write(&java.join("declined/katago"), b"other program");
    write(&java.join("declined/secret.bin.gz"), b"a weight of my own");
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert!(p.engines[1].credential);
    let model = &p.engines[0].files[1];
    assert!(model.users.is_empty());
    let destination = model.destination.as_deref().unwrap();
    assert!(Path::new(destination).ends_with("weights/net.bin.gz"));
    for selected in [&[1][..], &[]] {
        let plan = wb.java_file_selection(p.id, selected.to_vec(), vec![]).unwrap()();
        let CommandResult::JavaImportFiles { files, bytes, .. } = wb.finish_java_file_selection(plan) else { panic!() };
        if selected.is_empty() {
            assert_eq!(files[0], p.engines[0].files);
            assert_eq!(bytes, p.engine_copy_bytes);
        } else {
            assert_eq!(files[0][1].users, [1]);
            assert_eq!(files[0][1].destination, files[1][1].destination);
        }
    }
    let stale = wb.java_file_selection(p.id, vec![1], vec![]).unwrap()();
    let p = preview(&mut wb, &java);
    assert!(matches!(wb.finish_java_file_selection(stale), CommandResult::Refused { .. }));
    std::fs::rename(java.join("declined"), tmp.path().join("gone")).unwrap();
    let report = import_with_copy(&mut wb, p.id).0;
    assert!(report.engines[1].files.is_empty());
    assert_eq!(report.engines[0].files[1], *model);
    assert_eq!(option_values(&read_back_commands(&product)[0], "-model"), [destination]);
    for (path, bytes) in snapshot(&storage(&product).resources_dir) {
        assert!(!s(&path).contains("declined") && !s(&path).contains("secret.bin.gz"));
        if path.extension().is_some_and(|ext| ext == "json") {
            let record = String::from_utf8(bytes).unwrap();
            assert!(!record.contains("declined") && !record.contains("secret.bin.gz"));
        }
    }
}

#[test]
fn dependency_change_reuses_the_embedded_model_across_program_versions() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([{"name":"A", "command":"bin/katago gtp -model bin/net.bin.gz"}]), json!({}));
    write(&java.join("bin/katago"), b"empty");
    write(&java.join("bin/net.bin.gz"), b"model");
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let mut programs = Vec::new();
    for (library, bytes) in [("v1", 12), ("v2", 7), ("v2", 0)] {
        write(&java.join("bin/lib.so"), library.as_bytes());
        let p = preview(&mut wb, &java);
        assert_eq!(p.engine_copy_bytes, Some(bytes));
        let r = import_with_copy(&mut wb, p.id).0;
        assert_eq!(r.engines[0].files[1].reuse, bytes != 12);
        programs.push(split_command(&read_back_commands(&product)[0]));
    }
    std::fs::rename(java, tmp.path().join("away")).unwrap();
    assert_eq!(programs[1], programs[2]);
    assert_ne!(programs[0][0], programs[1][0]);
    for (program, library) in programs.iter().zip(["v1", "v2", "v2"]) {
        assert_eq!(std::fs::read_to_string(Path::new(&program[0]).with_file_name("lib.so")).unwrap(), library);
        assert_eq!(std::fs::read(&program[3]).unwrap(), b"model");
        assert_eq!(program[3], programs[0][3]);
    }
    assert_eq!(holding(&storage(&product).resources_dir, b"model").len(), 1);
}

#[cfg(unix)]
#[test]
fn linked_settings_accept_either_entry_and_reject_retargeting() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let config = java.join("config.txt");
    std::fs::rename(&config, java.join("settings.json")).unwrap();
    symlink("settings.json", &config).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    for input in [&java, &config] {
        let p = preview(&mut wb, input);
        assert!(p.engine_copy_bytes.is_some());
        import_with_copy(&mut wb, p.id);
    }
    let p = preview(&mut wb, &config);
    let before = product_files(&product);
    let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
    assert!(wb.finish_java_engine_copy(p.id, job.run(|_, _| {})).unwrap());
    std::fs::copy(&config, java.join("other.json")).unwrap();
    std::fs::remove_file(&config).unwrap();
    symlink("other.json", &config).unwrap();
    assert!(wb.apply_java_import(p.id, &[], false, false, true, None).is_err());
    assert_eq!(product_files(&product), before);
    let resources = storage(&product).resources_dir;
    std::fs::rename(resources.join("java-import"), resources.join("moved")).unwrap();
    symlink("moved", resources.join("java-import")).unwrap();
    let guarded = preview(&mut wb, &config);
    assert!(guarded.engine_copy_bytes.is_none());
    assert!(guarded.engine_copy_error.as_deref().is_some_and(|reason| reason.contains("link")));
}

#[test]
fn standalone_analysis_reports_reused_file_destinations() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([]), json!({
        "analysis-engine-command": "engines/katago/linux-x64/katago analysis -config configs/mine.cfg -model weights/net.bin.gz",
        "analysis-engine-command-customized": true
    }));
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    for reuse in [false, true] {
        let p = preview(&mut wb, &java);
        let r = import_with_copy(&mut wb, p.id).0;
        for (file, planned) in r.analysis_files.iter().zip(&p.analysis_files) {
            assert_eq!(file.destination, planned.destination);
        }
        if reuse {
            let version = &r.analysis_files[1].config.as_ref().unwrap().versions[0];
            assert_eq!(version.change, ConfigChange::Reused);
            assert_eq!(version.users, [""]);
        }
        assert_eq!(r.analysis_files.len(), 3);
        assert!(r.analysis_files.iter().all(|f| f.reuse == reuse && f.users.is_empty()));
        let st = storage(&product);
        let command = settings::load_config(&st.config_file, &st.resources_dir).config.analysis_engine.command;
        assert_eq!(option_values(&command, "-config"), [r.analysis_files[1].destination.as_deref().unwrap()]);
    }
}

#[cfg(unix)]
#[test]
fn implicit_alias_to_the_second_config_name_in_the_same_folder_tracks_the_representative() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([
        {"name":"One", "command":"bin/tool gtp -config bin/one.cfg"},
        {"name":"Two", "command":"bin/tool gtp -config bin/two.cfg"}
    ]), json!({}));
    let folder = java.join("bin");
    write(&folder.join("tool"), b"program");
    write(&folder.join("one.cfg"), b"original");
    std::fs::hard_link(folder.join("one.cfg"), folder.join("two.cfg")).unwrap();
    std::os::unix::fs::symlink("two.cfg", folder.join("default.cfg")).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    import_with_copy(&mut wb, p.id);
    let old = config_files(&product);
    assert_eq!(old[0], old[1]);
    let implicit = old[0].with_file_name("default.cfg");
    assert!(same_file::is_same_file(&implicit, &old[0]).unwrap());
    drop(wb);
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert_eq!(p.engine_copy_bytes, Some(0));
    import_with_copy(&mut wb, p.id);
    write(&implicit, b"local");
    for path in config_files(&product) { assert_eq!(std::fs::read(path).unwrap(), b"local"); }
    assert_eq!(std::fs::read(folder.join("two.cfg")).unwrap(), b"original");
}

#[cfg(unix)]
#[test]
fn a_byte_identical_replacement_of_a_linked_model_is_not_an_implicit_dependency() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([{"name":"One", "command":KATA_MINE}]), json!({}));
    std::os::unix::fs::symlink("../../../weights/net.bin.gz", java.join("engines/katago/linux-x64/default.bin.gz")).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    import_with_copy(&mut wb, p.id);
    let implicit = || PathBuf::from(&split_command(&read_back_commands(&product)[0])[0]).with_file_name("default.bin.gz");
    let model = PathBuf::from(&option_values(&read_back_commands(&product)[0], "-model")[0]);
    let old = implicit();
    assert!(same_file::is_same_file(&old, &model).unwrap());
    assert_eq!(preview(&mut wb, &java).engine_copy_bytes, Some(0));
    std::fs::remove_file(&old).unwrap();
    std::fs::copy(&model, &old).unwrap();
    let p = preview(&mut wb, &java);
    import_with_copy(&mut wb, p.id);
    assert_ne!(implicit(), old);
    assert!(same_file::is_same_file(implicit(), &model).unwrap());
    assert!(!same_file::is_same_file(old, model).unwrap());
}

#[cfg(unix)]
#[test]
fn implicit_config_name_stays_linked_to_the_copied_config() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([
        {"name":"Default", "command":"engines/katago/linux-x64/katago gtp"}, {"name":"Explicit", "command":KATA_MINE}
    ]), json!({}));
    std::os::unix::fs::symlink("../../../configs/mine.cfg", java.join("engines/katago/linux-x64/default.cfg")).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    import_with_copy(&mut wb, p.id);
    let q = preview(&mut wb, &java);
    assert_eq!(q.engine_copy_bytes, Some(0));
    import_with_copy(&mut wb, q.id);
    std::fs::rename(&java, tmp.path().join("away")).unwrap();
    let commands = read_back_commands(&product);
    let implicit = Path::new(&split_command(&commands[0])[0]).with_file_name("default.cfg");
    let explicit = &option_values(&commands[1], "-config")[0];
    assert!(same_file::is_same_file(&implicit, explicit).unwrap());
    write(&implicit, b"changed");
    assert_eq!(std::fs::read(explicit).unwrap(), b"changed");
}

#[test]
fn leela_weights_outside_the_program_folder_are_copied_but_other_w_options_are_not() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([
        {"name":"Leela", "command":"bin/leelaz -g -w weights/net.bin.gz"},
        {"name":"Other", "command":"bin/other -w weights/other.gz"},
        {"name":"Twin", "command":"bin/leelaz -g -w weights/twin.gz"}
    ]), json!({}));
    write(&java.join("bin/leelaz"), b"program");
    write(&java.join("bin/other"), b"other");
    write(&java.join("weights/other.gz"), b"unrelated");
    std::fs::copy(java.join("weights/net.bin.gz"), java.join("weights/twin.gz")).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    assert_eq!(p.engines[0].files[1].users, [2]);
    let r = import_with_copy(&mut wb, p.id).0;
    assert_eq!(r.engines[0].files, p.engines[0].files);
    assert_eq!(r.engines[1].files.len(), 1);
    std::fs::rename(java, tmp.path().join("away")).unwrap();
    let commands = read_back_commands(&product);
    let weights = option_values(&commands[0], "-w");
    assert_eq!(weights, option_values(&commands[2], "-w"));
    assert_eq!(std::fs::read(&weights[0]).unwrap(), b"a weight of my own");
    assert_eq!(option_values(&commands[1], "-w"), ["weights/other.gz"]);
    assert!(holding(&storage(&product).resources_dir, b"unrelated").is_empty());
}

/// A program started through a link whose name differs from the file's: the launcher reads the
/// name in the command, so a copy has to keep it.
#[cfg(unix)]
mod launch_names {
    use super::*;
    use lizzie_core::api::{ApiError, CommandResult, ImportFileView, JavaCredentialConsent, JavaCredentialKind, JavaEngineRow, SshPasswordState};
    use lizzie_core::engine::ikatago::{self, PasswordPort, StoreUnavailable};
    use lizzie_core::workbench::{JavaPasswordStore, PasswordSnapshot, PasswordWrite, IMPORT_STALE};
    use std::collections::HashMap;
    use std::os::unix::fs::symlink;

    const SECRET: &str = "offline-secret";
    /// Says what it was started as, with which arguments, and what the library beside it holds.
    const CLIENT: &[u8] = b"#!/bin/sh\necho \"$(basename \"$0\") $(cat \"$(dirname \"$0\")/libdep.so.1\") $*\"\n";

    /// Stands in for the system credential store, for both import modes.
    #[derive(Default)]
    struct Vault(Mutex<HashMap<String, String>>);

    impl JavaPasswordStore for Vault {
        fn snapshot(&self, _: JavaCredentialKind, account: &str) -> Result<PasswordSnapshot, ApiError> {
            Ok(PasswordSnapshot { stored: self.read(account), session: None })
        }
        fn commit(&self, writes: &[PasswordWrite<'_>], save: &mut dyn FnMut() -> Result<(), ApiError>) -> Result<(), ApiError> {
            let before = self.0.lock().unwrap().clone();
            self.0.lock().unwrap().extend(writes.iter().map(|w| (w.account.to_owned(), w.value.to_owned())));
            save().inspect_err(|_| *self.0.lock().unwrap() = before)
        }
    }

    impl PasswordPort for Vault {
        fn read(&self, user: &str) -> Option<String> { self.0.lock().unwrap().get(user).cloned() }
        fn scan_write(&self, _: &str, _: &str) -> SshPasswordState { unreachable!() }
        fn migration_write(&self, user: &str, password: &str) -> Result<Option<String>, StoreUnavailable> {
            Ok(self.0.lock().unwrap().insert(user.into(), password.into()))
        }
        fn migration_undo(&self, _: &str, _: Option<&str>) { unreachable!() }
    }

    fn open(product: &Path, vault: &Arc<Vault>) -> Workbench {
        let mut wb = workbench(product, Recorder::default());
        wb.set_java_password_store(vault.clone());
        wb.set_ikatago_passwords(vault.clone());
        wb
    }

    fn client(command: &str) -> String {
        format!("{command} --username Alice --password {SECRET} --platform all")
    }

    fn java_entries(root: &Path, engines: serde_json::Value, ui: serde_json::Value) -> PathBuf {
        let java = root.join("Java");
        write(&java.join("config.txt"), json!({"ui":ui, "leelaz":{"engine-settings-list":engines}}).to_string().as_bytes());
        java
    }

    /// `link` in the Java folder leading to the client `program`, with a library beside the latter.
    fn link_client(java: &Path, link: &str, program: &str) {
        let program = java.join(program);
        write(&program, CLIENT);
        write(&program.with_file_name("libdep.so.1"), b"dependency");
        std::fs::create_dir_all(java.join(link).parent().unwrap()).unwrap();
        symlink(program, java.join(link)).unwrap();
    }

    struct Imported {
        files: Vec<ImportFileView>,
        depends_on_java: bool,
        /// What the plan said the copies would take.
        bytes: u64,
    }

    fn plan_rows(wb: &mut Workbench, id: u64, copy: bool) -> (u64, Vec<JavaEngineRow>, Option<u64>, Option<String>) {
        let prepared = wb.java_engine_selection(id, &[0], vec![]).unwrap()();
        let CommandResult::JavaEnginesPlan { plan, rows, bytes, error } = wb.finish_java_engine_selection(prepared) else { panic!() };
        assert!(!copy || error.is_none(), "{error:?}");
        (plan, rows, bytes, error)
    }

    /// Imports the first Java entry with its password allowed, copying every file but maybe its
    /// program.
    fn import(wb: &mut Workbench, java: &Path, full: bool, copy: bool) -> Imported {
        let imported = import_any(wb, java, full, copy);
        assert!(!copy || imported.files.iter().all(|f| f.kind == lizzie_core::api::ImportFileKind::Program || f.destination.is_some()));
        imported
    }

    fn import_any(wb: &mut Workbench, java: &Path, full: bool, copy: bool) -> Imported {
        let source = JavaSource::new(java, None);
        let mut bytes = 0;
        let (files, depends_on_java) = if full {
            let id = wb.preview_java_import(java_import::read(&source).unwrap()).id;
            if copy {
                let prepared = wb.java_file_selection(id, vec![0], vec![]).unwrap()();
                let CommandResult::JavaImportFiles { revision, bytes: total, error: None, .. } = wb.finish_java_file_selection(prepared) else { panic!() };
                assert!(wb.java_files_current(id, Some(revision), &[0]));
                if let Some(job) = wb.java_engine_copy(id, &[0]).unwrap() {
                    assert!(wb.finish_java_engine_copy(id, job.run(|_, _| {})).unwrap());
                }
                bytes = total.unwrap_or(0);
            }
            let report = wb.apply_java_import(id, &[0], false, false, true, None).unwrap().unwrap();
            wb.log_java_import(&report);
            assert!(!serde_json::to_string(&report).unwrap().contains(SECRET));
            (report.engines[0].files.clone(), report.engines[0].java_files == JavaEngineFiles::InJavaFolders)
        } else {
            let p = wb.preview_java_engines(java_import::read_engines(&source).unwrap());
            let choices = additions(&[0]);
            let CommandResult::JavaCredentialChecked { token, overwrite } = wb.check_java_credential(p.id, choices[0].clone(), JavaCredentialKind::Ikatago).unwrap() else { panic!() };
            let shared = overwrite || !p.rows[0].credentials[0].local.is_empty();
            let (plan, rows, total, _) = plan_rows(wb, p.id, copy);
            let copied = copy && total.is_some();
            if copied {
                let job = wb.selected_engine_copy(p.id, plan, &[0]).unwrap();
                assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
                bytes = total.unwrap();
            }
            let report = wb.apply_java_engines_with_credentials(p.id, &choices, false, copied.then_some(plan),
                java_import::read_engines(&source).unwrap(), &[JavaCredentialConsent { token, shared }]).unwrap().unwrap();
            assert!(!serde_json::to_string(&report).unwrap().contains(SECRET));
            if copy { assert_eq!((&report[0].files, report[0].depends_on_java), (&rows[0].files, rows[0].depends_on_java), "as planned"); }
            assert_eq!(report[0].copied_bytes, bytes);
            (report[0].files.clone(), report[0].depends_on_java)
        };
        assert!(!format!("{:?}", journal::daily(wb)).contains(SECRET));
        Imported { files, depends_on_java, bytes }
    }

    /// The program the last engine starts after a restart, once it is known to get the saved
    /// password and nothing on disk holds it.
    fn starts_with_password(product: &Path, vault: &Arc<Vault>) -> LaunchSpec {
        for (path, bytes) in snapshot(product) {
            assert!(!String::from_utf8_lossy(&bytes).contains(SECRET), "{} holds the password", path.display());
        }
        assert_eq!(vault.read("Alice").as_deref(), Some(SECRET));
        let wb = open(product, vault);
        let command = &wb.config().engine.engines.last().unwrap().command;
        assert!(ikatago::parse(command).is_some_and(|c| c.is_saved()), "{command}");
        let spec = lizzie_core::engine::gtp::prepare_launch(command, &[]).unwrap();
        let started = ikatago::launch_spec(&spec, Some(vault.as_ref())).unwrap().into_owned();
        assert!(started.args.iter().any(|a| a == SECRET), "the placeholder is not replaced in {command}");
        started
    }

    fn sizes_below(dir: &Path) -> u64 {
        snapshot(dir).iter().map(|(_, bytes)| bytes.len() as u64).sum()
    }

    /// (link the command names, client it leads to): beside it, in another folder, and the client
    /// right in the Java root with the link beside it or elsewhere.
    const LAYOUTS: [(&str, &str); 4] = [
        ("engines/ikatago-alias", "engines/renamed"),
        ("bin/ikatago", "engines/renamed"),
        ("./ikatago", "renamed"),
        ("bin/iKataGo-new", "renamed"),
    ];

    fn check_layout(link: &str, program: &str, full: bool) {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_entries(tmp.path(), json!([{"name":"Client", "command":client(link)}]), json!({}));
        link_client(&java, link, program);
        let product = tmp.path().join("product");
        let resources = storage(&product).resources_dir;
        let vault = Arc::new(Vault::default());
        let imported = import(&mut open(&product, &vault), &java, full, true);
        let started = starts_with_password(&product, &vault);
        let copy = PathBuf::from(&started.program);
        assert!(copy.starts_with(&resources), "{}", copy.display());
        assert_eq!(copy.file_name(), Path::new(link).file_name(), "the name the command used");
        // The plan, the report and the import record name the file the command starts.
        assert!(!imported.depends_on_java);
        assert_eq!(imported.files[0].destination.as_deref(), copy.to_str());
        assert_eq!(imported.bytes, sizes_below(&resources.join("java-import/engines")), "the files really added");
        let history = std::fs::read_dir(resources.join("java-import/history")).unwrap().next().unwrap().unwrap().path();
        let record: serde_json::Value = serde_json::from_slice(&std::fs::read(history).unwrap()).unwrap();
        assert_eq!(resources.join(record["entries"][0]["files"][0]["target"].as_str().unwrap()), copy);

        // Unchanged, it is used again.
        let before = snapshot(&resources.join("java-import/engines"));
        let again = import(&mut open(&product, &vault), &java, full, true);
        assert_eq!((again.bytes, again.files[0].reuse), (0, true));
        assert_eq!(again.files[0].destination.as_deref(), copy.to_str());
        assert_eq!(snapshot(&resources.join("java-import/engines")), before);

        std::fs::rename(&java, tmp.path().join("away")).unwrap();
        let started = starts_with_password(&product, &vault);
        let output = std::process::Command::new("sh").arg(&started.program).args(&started.args).output().unwrap();
        assert_eq!(String::from_utf8(output.stdout).unwrap(),
            format!("{} dependency --username Alice --password {SECRET} --platform all\n", copy.file_name().unwrap().to_str().unwrap()));
    }

    #[test]
    fn a_linked_client_beside_its_program_keeps_its_name_when_only_engines_are_imported() { check_layout(LAYOUTS[0].0, LAYOUTS[0].1, false); }
    #[test]
    fn a_linked_client_in_another_folder_keeps_its_name_when_only_engines_are_imported() { check_layout(LAYOUTS[1].0, LAYOUTS[1].1, false); }
    #[test]
    fn a_linked_client_in_the_java_root_keeps_its_name_when_only_engines_are_imported() {
        for (link, program) in &LAYOUTS[2..] { check_layout(link, program, false); }
    }
    #[test]
    fn a_linked_client_beside_its_program_keeps_its_name_in_a_full_import() { check_layout(LAYOUTS[0].0, LAYOUTS[0].1, true); }
    #[test]
    fn a_linked_client_in_another_folder_keeps_its_name_in_a_full_import() { check_layout(LAYOUTS[1].0, LAYOUTS[1].1, true); }
    #[test]
    fn a_linked_client_in_the_java_root_keeps_its_name_in_a_full_import() {
        for (link, program) in &LAYOUTS[2..] { check_layout(link, program, true); }
    }

    /// Folders whose names a shell would read as more than text do not leave an allowed password
    /// in the settings, wherever the files stay.
    #[test]
    fn folder_names_with_shell_characters_do_not_keep_an_allowed_password_in_the_settings() {
        for (full, copy, absolute) in [(true, false, false), (true, true, false), (false, false, false), (false, true, false),
            (true, false, true), (true, true, true)] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("R&D;x");
            let link = if absolute { root.join("Java").join(LAYOUTS[0].0).display().to_string() } else { LAYOUTS[0].0.to_owned() };
            let java = java_entries(&root, json!([{"name":"Client", "command":client(&link)}]), json!({}));
            link_client(&java, LAYOUTS[0].0, LAYOUTS[0].1);
            let product = root.join("product");
            let vault = Arc::new(Vault::default());
            import(&mut open(&product, &vault), &java, full, copy);
            let started = starts_with_password(&product, &vault);
            assert_eq!(Path::new(&started.program).file_name().unwrap(), "ikatago-alias", "full {full}, copy {copy}");
        }
    }

    /// The other way round only the file is called ikatago. Left in place the command is saved as
    /// Java wrote it; its copy takes the file's name, by which the password leaves the settings.
    /// Without a password the command's name stays.
    #[test]
    fn a_client_behind_another_name_is_copied_under_its_own_only_for_its_password() {
        for (command, copy) in [(client("engines/client"), true), (client("engines/client"), false), ("engines/client --platform all".to_owned(), true)] {
            let tmp = tempfile::tempdir().unwrap();
            let java = java_entries(tmp.path(), json!([{"name":"Client", "command":command}]), json!({}));
            link_client(&java, "engines/client", "engines/ikatago-real");
            let product = tmp.path().join("product");
            let vault = Arc::new(Vault::default());
            import(&mut open(&product, &vault), &java, true, copy);
            let name = |program: &str| Path::new(program).file_name().unwrap().to_owned();
            if copy && command.contains(SECRET) {
                assert_eq!(name(&starts_with_password(&product, &vault).program), "ikatago-real");
                continue;
            }
            let saved = &read_back_commands(&product)[0];
            assert_eq!(name(&split_command(saved)[0]), "client");
            assert_eq!((saved.contains(SECRET), vault.read("Alice")), (!copy, None));
        }
    }

    /// A path the client's start cannot put a password beside, with nothing copied: the whole
    /// full import is refused, and works once that engine is left out.
    #[test]
    fn a_full_import_that_could_not_move_an_allowed_password_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_entries(&tmp.path().join("back`tick"), json!([
            {"name":"Other", "command":"engines/ikatago-alias"},
            {"name":"Client", "command":client("engines/ikatago-alias -config cfg/client.cfg")}]), json!({}));
        link_client(&java, LAYOUTS[0].0, LAYOUTS[0].1);
        write(&java.join("cfg/client.cfg"), b"config");
        let product = tmp.path().join("product");
        let vault = Arc::new(Vault::default());
        let mut wb = open(&product, &vault);
        let (before, session) = (snapshot(&product), wb.config().clone());
        let id = wb.preview_java_import(java_import::read(&JavaSource::new(&java, None)).unwrap()).id;
        // Known before it is submitted, and only for that choice: with the files copied it works.
        for (allowed, uncopied) in [(&[][..], None), (&[1], Some("product.jei_pathBlocked\n2"))] {
            let prepared = wb.java_file_selection(id, allowed.to_vec(), vec![]).unwrap()();
            let CommandResult::JavaImportFiles { error: None, uncopied_error, .. } = wb.finish_java_file_selection(prepared) else { panic!() };
            assert_eq!(uncopied_error.as_deref(), uncopied);
        }
        let refused = wb.apply_java_import(id, &[1], false, false, true, None).unwrap_err();
        assert_eq!(refused.message, "product.jei_pathBlocked\n2");
        assert_eq!((snapshot(&product), wb.config(), vault.read("Alice")), (before, &session, None));
        wb.apply_java_import(id, &[], false, false, true, None).unwrap().unwrap();
        assert_eq!(read_back_commands(&product).len(), 1);
    }

    /// A certificate always stays where it is, so copying the rest does not help here: the plan
    /// says that neither way works, and a submission writes nothing.
    #[test]
    fn a_certificate_left_in_a_folder_the_password_cannot_be_used_from_is_named_by_the_plan() {
        const REFUSED: &str = "product.jei_pathBlocked\n1";
        let tmp = tempfile::tempdir().unwrap();
        let java = java_entries(&tmp.path().join("back`tick"), json!([
            {"name":"Client", "command":client("engines/ikatago-alias -cacerts certs/ca.pem")}]), json!({}));
        link_client(&java, LAYOUTS[0].0, LAYOUTS[0].1);
        write(&java.join("certs/ca.pem"), b"certificate");
        let product = tmp.path().join("product");
        let vault = Arc::new(Vault::default());
        let mut wb = open(&product, &vault);
        let before = snapshot(&product);
        let id = wb.preview_java_import(java_import::read(&JavaSource::new(&java, None)).unwrap()).id;
        let prepared = wb.java_file_selection(id, vec![0], vec![]).unwrap()();
        let CommandResult::JavaImportFiles { error, uncopied_error, .. } = wb.finish_java_file_selection(prepared) else { panic!() };
        assert_eq!((error.as_deref(), uncopied_error.as_deref()), (Some(REFUSED), Some(REFUSED)));
        assert_eq!(wb.java_engine_copy(id, &[0]).err().unwrap().message, REFUSED);
        assert_eq!(wb.apply_java_import(id, &[0], false, false, true, None).unwrap_err().message, REFUSED);
        assert_eq!((snapshot(&product), vault.read("Alice")), (before, None));
    }

    /// What decides is the command finally saved: a path the password could not be put beside is
    /// no obstacle once the files it leads to are copied.
    #[test]
    fn a_copy_lets_a_client_use_its_password_that_could_not_from_its_java_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_entries(&tmp.path().join("back`tick"), json!([
            {"name":"Client", "command":client("engines/ikatago-alias -config cfg/client.cfg")}]), json!({}));
        link_client(&java, LAYOUTS[0].0, LAYOUTS[0].1);
        write(&java.join("cfg/client.cfg"), b"config");
        let product = tmp.path().join("product");
        let vault = Arc::new(Vault::default());
        let imported = import(&mut open(&product, &vault), &java, true, true);
        assert!(!imported.depends_on_java);
        assert!(Path::new(&starts_with_password(&product, &vault).program).starts_with(storage(&product).resources_dir));
    }

    /// A copy whose path cannot be written into the command is not used, so it is not made: the
    /// command keeps the original and everything says so. The other files are still copied.
    #[test]
    fn a_copy_the_command_cannot_name_stays_in_the_java_folder() {
        for full in [false, true] {
            for odd in ["program", "weight", "config"] {
                let tmp = tempfile::tempdir().unwrap();
                let name = |file: &str, plain: &str| if odd == file { format!("it's {plain}") } else { plain.to_owned() };
                let (program, weight, config) = (name("program", "ikatago"), name("weight", "net.bin.gz"), name("config", "client.cfg"));
                let java = java_entries(tmp.path(), json!([{"name":"Client",
                    "command":client(&format!("\"engines/{program}\" -model \"weights/{weight}\" -config \"cfg/{config}\""))
                        .replace("engines/it's ikatago", "engines/ikatago's")}]), json!({}));
                let program = program.replace("it's ikatago", "ikatago's");
                let named = [java.join("engines").join(&program), java.join("weights").join(&weight), java.join("cfg").join(&config)];
                write(&named[0], CLIENT);
                write(&named[1], b"a weight");
                write(&named[2], b"config");
                let product = tmp.path().join("p\"q");
                let resources = storage(&product).resources_dir;
                let vault = Arc::new(Vault::default());
                let imported = import_any(&mut open(&product, &vault), &java, full, true);
                let case = format!("full {full}, {odd}");
                assert!(imported.depends_on_java, "{case}");
                let started = starts_with_password(&product, &vault);
                let used = [started.program.clone(), started.args[1].clone(), started.args[3].clone()];
                let mut bytes = 0;
                for (i, file) in imported.files.iter().enumerate() {
                    let kept = ["program", "weight", "config"][i] == odd;
                    assert_eq!(file.destination.is_none(), kept, "{case}: {file:?}");
                    assert_eq!(Path::new(&used[i]), file.destination.as_ref().map_or(named[i].as_path(), Path::new), "{case}");
                    let content = std::fs::read(&named[i]).unwrap();
                    if kept { assert!(holding(&resources, &content).is_empty(), "{case}: no unused copy"); } else { bytes += content.len() as u64; }
                }
                assert_eq!(imported.bytes, bytes, "{case}");
                let history = std::fs::read_dir(resources.join("java-import/history")).unwrap().next().unwrap().unwrap().path();
                let record: serde_json::Value = serde_json::from_slice(&std::fs::read(history).unwrap()).unwrap();
                assert_eq!(record["entries"][0]["files"].as_array().unwrap().len(), 2, "{case}");
            }
        }
    }

    /// An allowed password can only be kept by its user name. Without one the whole full import is
    /// refused, wherever the client runs; without that password it imports.
    #[test]
    fn a_full_import_names_the_client_whose_password_has_no_user_name() {
        const REFUSED: &str = "product.jei_nameBlocked\n1";
        for remote in [false, true] {
            for user in ["", " --username \"\""] {
                for copy in [false, true] {
                    let tmp = tempfile::tempdir().unwrap();
                    let mut entry = json!({"name":"Client", "command":format!("engines/ikatago-alias{user} --password {SECRET} --platform all")});
                    if remote { entry.as_object_mut().unwrap().extend(json!({"useJavaSSH":true, "ip":"offline.invalid", "userName":"go"}).as_object().unwrap().clone()); }
                    let java = java_entries(tmp.path(), json!([entry, {"name":"Other", "command":"engines/ikatago-alias"}]), json!({}));
                    link_client(&java, LAYOUTS[0].0, LAYOUTS[0].1);
                    let product = tmp.path().join("product");
                    let vault = Arc::new(Vault::default());
                    let mut wb = open(&product, &vault);
                    let (before, session) = (snapshot(&product), wb.config().clone());
                    let id = wb.preview_java_import(java_import::read(&JavaSource::new(&java, None)).unwrap()).id;
                    let prepared = wb.java_file_selection(id, vec![0], vec![]).unwrap()();
                    let CommandResult::JavaImportFiles { error, uncopied_error, .. } = wb.finish_java_file_selection(prepared) else { panic!() };
                    assert_eq!((error.as_deref(), uncopied_error.as_deref()), (Some(REFUSED), Some(REFUSED)));
                    let refused = if copy { wb.java_engine_copy(id, &[0]).err().unwrap() }
                        else { wb.apply_java_import(id, &[0], false, false, true, None).unwrap_err() };
                    assert_eq!(refused.message, REFUSED);
                    assert_eq!((snapshot(&product), wb.config()), (before, &session));
                    assert!(vault.0.lock().unwrap().is_empty());
                    wb.apply_java_import(id, &[], false, false, true, None).unwrap().unwrap();
                    assert_eq!(read_back_commands(&product).len(), 1);
                }
            }
        }
    }

    /// What the user types into the engine settings is saved as typed, also where an import would
    /// have quoted it.
    #[test]
    fn a_typed_command_is_saved_as_typed() {
        let tmp = tempfile::tempdir().unwrap();
        let product = tmp.path().join("R&D;x");
        let resources = storage(&product).resources_dir;
        let typed = [
            format!("{} --username Alice --password {SECRET}", tmp.path().join("a&b/ikatago").display()),
            format!("{}/engines/ikatago --username Alice --password {SECRET}", resources.display()),
        ];
        let vault = Arc::new(Vault::default());
        let mut wb = open(&product, &vault);
        let engines = typed.iter().map(|command| lizzie_core::engine::profile::EngineProfile {
            id: format!("{}", command.len()), name: "Typed".into(), command: command.clone(), ..Default::default()
        }).collect();
        wb.save_engine_settings(engines, lizzie_core::engine::profile::EngineStartup::Empty).unwrap();
        drop(wb);
        assert_eq!(read_back_commands(&product), typed);
        assert_eq!(vault.read("Alice"), None);
    }

    /// The other readers of a program's name: Leela Zero's `-w` is a weight, the analysis command
    /// and the match sides follow the copy under the name they use.
    #[test]
    fn linked_leela_analysis_and_match_commands_keep_the_names_they_are_read_by() {
        for full in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let leela = "bin/leelaz -g -w weights/net.gz";
            let java = java_entries(tmp.path(), json!([{"name":"Leela", "command":leela}]), json!({
                "analysis-engine-command":"bin/katago analysis -model weights/net.gz", "analysis-engine-command-customized":true,
                "engine-pk-black-commands":leela, "engine-pk-black-name":"Leela",
            }));
            link_client(&java, "bin/leelaz", "engines/lz-0.17");
            link_client(&java, "bin/katago", "analysis/kata-v1");
            write(&java.join("weights/net.gz"), b"weight");
            let product = tmp.path().join("product");
            let mut wb = workbench(&product, Recorder::default());
            if full {
                let id = preview(&mut wb, &java).id;
                let report = copy_and_apply(&mut wb, id).unwrap().unwrap();
                assert_eq!((report.engines[0].java_files, report.analysis_java_files), (JavaEngineFiles::Copied, JavaEngineFiles::Copied));
            } else {
                let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
                let id = wb.preview_java_engines(read()).id;
                let plan = selected_plan(&mut wb, id, &[0]).0;
                let job = wb.selected_engine_copy(id, plan, &[0]).unwrap();
                assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
                let report = wb.apply_java_engines(id, &additions(&[0]), false, Some(plan), read()).unwrap().unwrap();
                assert_eq!(report[0].files[1].kind, lizzie_core::api::ImportFileKind::Weight);
            }
            drop(wb);
            std::fs::rename(&java, tmp.path().join("away")).unwrap();
            let wb = workbench(&product, Recorder::default());
            let config = wb.config();
            let command = &config.engine.engines[0].command;
            let program = |command: &str| PathBuf::from(&split_command(command)[0]);
            let mut commands = vec![(command, "leelaz")];
            if full {
                assert_eq!(&config.matches.first.commands, command);
                commands.push((&config.analysis_engine.command, "katago"));
            }
            for (command, name) in commands {
                assert_eq!(program(command).file_name().unwrap(), name);
                assert_eq!(std::fs::read(program(command)).unwrap(), CLIENT);
            }
            assert_eq!(std::fs::read(&option_values(command, "-w")[0]).unwrap(), b"weight");
        }
    }

    /// A different file already has the command's name beside the program: the copy cannot take it,
    /// so the command keeps starting the original and the import says so.
    #[test]
    fn a_name_another_file_has_keeps_the_original_program_and_its_password() {
        for full in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let java = java_entries(tmp.path(), json!([{"name":"Client", "command":client("bin/ikatago -config cfg/client.cfg")}]), json!({}));
            link_client(&java, "bin/ikatago", "engines/renamed");
            write(&java.join("engines/ikatago"), b"another program");
            write(&java.join("cfg/client.cfg"), b"config");
            let product = tmp.path().join("product");
            let resources = storage(&product).resources_dir;
            let vault = Arc::new(Vault::default());
            let imported = import(&mut open(&product, &vault), &java, full, true);
            assert!(imported.depends_on_java, "full {full}");
            assert_eq!(imported.files[0].destination, None);
            assert!(imported.files[1].destination.is_some(), "the rest is still copied");
            let started = starts_with_password(&product, &vault);
            assert_eq!(Path::new(&started.program), java.join("bin/ikatago"));
            assert!(Path::new(&option_values(&read_back_commands(&product)[0], "-config")[0]).starts_with(&resources));
            assert!(holding(&resources, b"another program").is_empty() && holding(&resources, CLIENT).is_empty(), "no unused program");
            assert_eq!(imported.bytes, b"config".len() as u64);
        }
    }

    /// Two programs of one folder cannot both take one name; nor does the second get another one.
    #[test]
    fn two_programs_wanting_one_name_in_a_folder_are_not_mixed_up() {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_entries(tmp.path(), json!([{"name":"A", "command":"one/katago gtp"}, {"name":"B", "command":"two/katago gtp"},
            {"name":"C", "command":"engines/b gtp"}]), json!({}));
        for (dir, name) in [("one", "a"), ("two", "b")] {
            write(&java.join("engines").join(name), name.as_bytes());
            std::fs::create_dir_all(java.join(dir)).unwrap();
            symlink(java.join("engines").join(name), java.join(dir).join("katago")).unwrap();
        }
        let product = tmp.path().join("product");
        let mut wb = workbench(&product, Recorder::default());
        let read = || java_import::read_engines(&JavaSource::new(&java, None)).unwrap();
        let id = wb.preview_java_engines(read()).id;
        let (plan, rows, _) = selected_plan(&mut wb, id, &[0, 1, 2]);
        assert_eq!(rows.iter().map(|r| r.depends_on_java).collect::<Vec<_>>(), [false, true, false]);
        assert_eq!(rows[1].copied_bytes, 0, "nothing is copied for it");
        let job = wb.selected_engine_copy(id, plan, &[0, 1, 2]).unwrap();
        assert!(wb.finish_selected_engine_copy(plan, job.run(|_, _| {})).unwrap());
        wb.apply_java_engines(id, &additions(&[0, 1, 2]), false, Some(plan), read()).unwrap().unwrap();
        let programs: Vec<_> = read_back_commands(&product).iter().map(|c| PathBuf::from(&split_command(c)[0])).collect();
        assert_eq!(programs[1], java.join("two/katago"));
        for (program, name, bytes) in [(&programs[0], "katago", b"a"), (&programs[2], "b", b"b")] {
            assert!(program.starts_with(storage(&product).resources_dir) && program.ends_with(name));
            assert_eq!(std::fs::read(program).unwrap(), bytes);
        }
    }

    /// A copied argument the client's start would not put a password beside: the plan says so and
    /// nothing is written; without the copy the same choices import.
    #[test]
    fn a_copy_that_could_not_use_the_saved_password_is_refused_before_anything_is_written() {
        for full in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let java = java_entries(tmp.path(), json!([{"name":"Client", "command":client("engines/ikatago-alias -config cfg/client.cfg")}]), json!({}));
            link_client(&java, LAYOUTS[0].0, LAYOUTS[0].1);
            write(&java.join("cfg/client.cfg"), b"config");
            let product = tmp.path().join("back`tick");
            let vault = Arc::new(Vault::default());
            let mut wb = open(&product, &vault);
            let before = snapshot(&product);
            let session = wb.config().clone();
            const BLOCKED: &str = "product.jei_copyBlocked\n1";
            let source = JavaSource::new(&java, None);
            if full {
                let id = wb.preview_java_import(java_import::read(&source).unwrap()).id;
                let prepared = wb.java_file_selection(id, vec![0], vec![]).unwrap()();
                let CommandResult::JavaImportFiles { revision, files, bytes: None, error, uncopied_error: None, .. } = wb.finish_java_file_selection(prepared) else { panic!() };
                assert_eq!(error.as_deref(), Some(BLOCKED));
                assert!(files[0].iter().all(|f| f.destination.is_none()));
                assert!(!wb.java_files_current(id, Some(revision), &[0]));
                assert_eq!(wb.java_engine_copy(id, &[0]).err().unwrap().message, BLOCKED);
                assert_eq!((snapshot(&product), wb.config()), (before, &session));
                assert_eq!(vault.read("Alice"), None);
                wb.apply_java_import(id, &[0], false, false, true, None).unwrap().unwrap();
                assert_eq!(wb.apply_java_import(id, &[0], false, false, true, None).unwrap(), Err(IMPORT_STALE));
            } else {
                let id = wb.preview_java_engines(java_import::read_engines(&source).unwrap()).id;
                let choices = additions(&[0]);
                let CommandResult::JavaCredentialChecked { token, .. } = wb.check_java_credential(id, choices[0].clone(), JavaCredentialKind::Ikatago).unwrap() else { panic!() };
                let (plan, rows, bytes, error) = plan_rows(&mut wb, id, false);
                assert_eq!((bytes, error.as_deref()), (None, Some(BLOCKED)));
                assert!(rows[0].files.iter().all(|f| f.destination.is_none()) && rows[0].depends_on_java);
                assert!(wb.selected_engine_copy(id, plan, &[0]).is_none());
                let mut apply = |copy| wb.apply_java_engines_with_credentials(id, &choices, false, copy,
                    java_import::read_engines(&source).unwrap(), &[JavaCredentialConsent { token, shared: false }]).unwrap();
                assert_eq!(apply(Some(plan)), Err(IMPORT_STALE));
                assert_eq!(snapshot(&product), before);
                assert_eq!(vault.read("Alice"), None);
                apply(None).unwrap();
                assert_eq!(apply(None), Err(IMPORT_STALE));
                assert_ne!(wb.config(), &session);
            }
            drop(wb);
            assert_eq!(read_back_commands(&product).len(), 1);
            assert_eq!(Path::new(&starts_with_password(&product, &vault).program), java.join("engines/ikatago-alias"));
        }
    }
}

#[test]
fn equal_weights_and_program_versions_with_different_dependencies() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([
        {"name":"A", "command": KATA_MINE},
        {"name":"B", "command":"engines/katago/linux-x64/katago gtp -model weights/twin.bin.gz"}
    ]), json!({}));
    let product = tmp.path().join("product");
    let resources = storage(&product).resources_dir;
    let net = b"same model";
    write(&java.join("weights/net.bin.gz"), net);
    write(&java.join("weights/twin.bin.gz"), net);
    let folder = java.join("engines/katago/linux-x64");
    let mut versions = Vec::new();
    for (program, library) in [("engine1", "lib1"), ("engine1", "lib2"), ("engine2", "lib2")] {
        write(&folder.join("katago"), program.as_bytes());
        write(&folder.join("libz.so.1"), library.as_bytes());
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        let before = product_files(&product);
        let old = read_back_commands(&product);
        copy_and_fail_apply(&mut wb, &product, p.id);
        assert_eq!(product_files(&product), before);
        assert_eq!(read_back_commands(&product), old);
        let report = import_with_copy(&mut wb, p.id).0;
        let commands = read_back_commands(&product);
        assert_eq!(option_values(&commands[0], "-model"), option_values(&commands[1], "-model"));
        assert_eq!(holding(&resources, net).len(), 1);
        assert_eq!(ResourceStore::new(&resources).inventory().unwrap().weights.len(), 1);
        assert_eq!(report.engines[0].files[1].users, [1]);
        let actual = split_command(&commands[0])[0].clone();
        assert_eq!(report.engines[0].files[0].destination.as_ref(), Some(&actual));
        versions.push((PathBuf::from(actual), program, library));
    }
    std::fs::rename(&java, tmp.path().join("away")).unwrap();
    for (path, program, library) in versions {
        assert_eq!(std::fs::read(&path).unwrap(), program.as_bytes());
        assert_eq!(std::fs::read(path.with_file_name("libz.so.1")).unwrap(), library.as_bytes());
    }
    assert_eq!(std::fs::read_dir(resources.join("java-import/engines")).unwrap().count(), 3);
    assert!(read_back_commands(&product).iter().all(|c| missing_files(c).is_empty()));
}

#[cfg(unix)]
#[test]
fn a_config_alias_cannot_redirect_a_preview_to_an_outside_file() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([
        {"name":"A", "command": KATA_MINE},
        {"name":"B", "command":"engines/katago/linux-x64/katago gtp -config configs/alias.cfg"}
    ]), json!({}));
    let alias = java.join("configs/alias.cfg");
    symlink("mine.cfg", &alias).unwrap();
    let outside = tmp.path().join("outside.cfg");
    write(&outside, b"outside");
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let before = product_files(&product);
    let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
    assert!(wb.java_engine_copy(p.id, &[]).is_err());
    assert!(wb.finish_java_engine_copy(p.id, job.run(|_, _| {})).unwrap());
    std::fs::remove_file(&alias).unwrap();
    symlink(&outside, &alias).unwrap();
    let failed = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap_err();
    assert!(failed.message.starts_with("product.importCopyError\n"), "{failed:?}");
    assert_eq!(product_files(&product), before);
    assert_eq!(std::fs::read(outside).unwrap(), b"outside");
}

#[test]
fn missing_history_never_connects_equal_configs_or_replaces_untracked_copies() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([{ "id":"A", "name":"A", "command": KATA_MINE }]), json!({}));
    let product = tmp.path().join("product");
    let resources = storage(&product).resources_dir;
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    import_with_copy(&mut wb, p.id);
    drop(wb);
    let first = read_back_commands(&product)[0].clone();
    let original_config = option_values(&first, "-config")[0].clone();
    let original_program = split_command(&first)[0].clone();
    let history = resources.join("java-import/history");
    let receipt = snapshot(&history).into_iter().next().unwrap();
    let record: serde_json::Value = serde_json::from_slice(&receipt.1).unwrap();
    let target = record["entries"][0]["files"].as_array().unwrap().iter().find(|f| {
        resources.join(f["target"].as_str().unwrap()) == Path::new(&original_config)
    }).unwrap();
    assert_eq!(target["baseline"], lizzie_core::resources::sha256_file(Path::new(&original_config)).unwrap());
    assert_eq!(record["entries"][0]["index"], 0);
    std::fs::rename(history, tmp.path().join("history aside")).unwrap();
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    import_with_copy(&mut wb, p.id);
    let current = read_back_commands(&product)[0].clone();
    assert_ne!(option_values(&current, "-config")[0], original_config);
    assert_ne!(split_command(&current)[0], original_program);
    assert_eq!(option_values(&current, "-model"), option_values(&first, "-model"));
    assert!(missing_files(&first).is_empty());
    assert_eq!(std::fs::read(original_config).unwrap(), b"numSearchThreads = 3\n");
}

#[test]
fn a_space_shortfall_stops_before_writing_or_registering_resources() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let before = product_files(&product);
    let candidate = java_import::read(&JavaSource::new(&java, None)).unwrap();
    let store = ResourceStore::new(storage(&product).resources_dir);
    let id = candidate.mapped.engines.as_ref().unwrap()[0].profile.id.clone();
    let mut plan = engine_files::plan(&candidate.engine_files, &[(0, id)], &store, &Catalog::embedded().unwrap()).unwrap();
    // Demand more free space than a real volume can supply without filling the test drive.
    plan.bytes = u64::MAX;
    let error = plan.stage(&std::sync::atomic::AtomicBool::new(false), |_, _| panic!("wrote before space check")).unwrap_err();
    assert!(matches!(error, lizzie_core::resources::ResourceError::Io(e) if e.kind() == std::io::ErrorKind::StorageFull));
    assert_eq!(product_files(&product), before);
    let p = preview(&mut wb, &java);
    import_with_copy(&mut wb, p.id);
    assert_eq!(store.inventory().unwrap().weights.len(), 1);
}

#[cfg(unix)]
#[test]
fn same_file_hard_links_share_but_copies_do_not() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([
        { "name":"A", "command": KATA_MINE },
        { "name":"B", "command":"engines/katago/linux-x64/katago gtp -config configs/linked.cfg" },
        { "name":"C", "command":"engines/katago/linux-x64/katago gtp -config configs/copy.cfg" }
    ]), json!({}));
    let original = java.join("configs/mine.cfg");
    std::fs::hard_link(&original, java.join("configs/linked.cfg")).unwrap();
    std::fs::copy(&original, java.join("configs/copy.cfg")).unwrap();
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let kept = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    for (i, users) in [vec![1], vec![0], vec![]].into_iter().enumerate() {
        assert_eq!(p.engines[i].files.last().unwrap().original_users, users);
        assert_eq!(kept.engines[i].files.last().unwrap().users, users);
    }
    let original_paths = read_back_commands(&product).into_iter().map(|c| option_values(&c, "-config")[0].clone()).collect::<Vec<_>>();
    write(&original, b"edited at source");
    assert_eq!(std::fs::read(&original_paths[1]).unwrap(), b"edited at source");
    assert_ne!(std::fs::read(&original_paths[2]).unwrap(), b"edited at source");
    write(&original, b"numSearchThreads = 3\n");
    let p = preview(&mut wb, &java);
    let report = import_with_copy(&mut wb, p.id).0;
    assert_eq!(report.engines[0].files.last().unwrap().users, [1]);
    let paths: Vec<_> = read_back_commands(&product).iter().map(|c| option_values(c, "-config")[0].clone()).collect();
    assert_eq!(paths[0], paths[1]);
    assert_ne!(paths[1], paths[2]);
    std::fs::write(&paths[1], b"local").unwrap();
    assert_eq!(std::fs::read(&paths[0]).unwrap(), b"local");
    assert_eq!(std::fs::read(&paths[2]).unwrap(), std::fs::read(original).unwrap());
}

#[cfg(unix)]
#[test]
fn embedded_config_aliases_and_equal_models_have_one_destination_each() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_with(tmp.path(), "Java", json!([
        {"name":"A", "command": KATA_MINE},
        {"name":"B", "command":"engines/katago/linux-x64/katago gtp -config engines/katago/linux-x64/one.cfg -model engines/katago/linux-x64/one.bin.gz"},
        {"name":"C", "command":"engines/katago/linux-x64/katago gtp -config engines/katago/linux-x64/two.cfg -model engines/katago/linux-x64/two.bin.gz"}
    ]), json!({}));
    let folder = java.join("engines/katago/linux-x64");
    for name in ["one", "two"] {
        std::fs::hard_link(java.join("configs/mine.cfg"), folder.join(format!("{name}.cfg"))).unwrap();
        std::fs::copy(java.join("weights/net.bin.gz"), folder.join(format!("{name}.bin.gz"))).unwrap();
    }
    let product = tmp.path().join("product");
    let resources = storage(&product).resources_dir;
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    import_with_copy(&mut wb, p.id);
    assert_eq!(holding(&resources, b"numSearchThreads = 3\n").len(), 1);
    assert_eq!(holding(&resources, b"a weight of my own").len(), 1);
    let commands = read_back_commands(&product);
    assert_eq!(commands.len(), 3);
    for command in &commands {
        assert!(missing_files(command).is_empty(), "{command}");
        for option in ["-config", "-model"] {
            let paths = option_values(command, option);
            assert_eq!(paths.len(), 1);
            assert_eq!(paths, option_values(&commands[0], option));
        }
    }
    assert_eq!(preview(&mut wb, &java).engine_copy_bytes, Some(0));
}

#[test]
fn an_occupied_destination_cannot_be_replaced_and_a_retry_has_one_receipt() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    let target = PathBuf::from(p.engines[0].files[0].destination.as_ref().unwrap());
    let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
    assert!(wb.finish_java_engine_copy(p.id, job.run(|_, _| {})).unwrap());
    write(&target, b"other batch");
    assert!(wb.apply_java_import(p.id, &[], false, false, true, None).is_err());
    let resources = storage(&product).resources_dir;
    assert_eq!(holding(&resources, b"other batch"), [target.clone()]);
    assert!(!resources.join("java-import/history").exists());
    let p = preview(&mut wb, &java);
    import_with_copy(&mut wb, p.id);
    drop(wb);
    assert_eq!(std::fs::read_dir(resources.join("java-import/history")).unwrap().count(), 1);
    assert_ne!(Path::new(&split_command(&read_back_commands(&product)[0])[0]), target);
    assert_eq!(std::fs::read(target).unwrap(), b"other batch");
}

/// The files below `dir` holding `bytes`.
fn holding(dir: &Path, bytes: &[u8]) -> Vec<PathBuf> {
    snapshot(dir).into_iter().filter(|(_, b)| b == bytes).map(|(p, _)| p).collect()
}

/// Links and `..` paths in the Java folders that lead out of them, named by a command or deep in
/// a program folder copied whole, are not copied, and the commands keep naming them; files really
/// inside, also in the program folder given through a link, are copied.
#[cfg(unix)]
#[test]
fn files_that_really_lie_outside_the_java_folders_are_not_copied() {
    use std::os::unix::fs::symlink;
    use JavaEngineFiles::*;
    let tmp = tempfile::tempdir().unwrap();
    let outside = tmp.path().join("outside");
    write(&outside.join("far.bin.gz"), b"far weight");
    write(&outside.join("far.cfg"), b"far config");
    write(&outside.join("katago-other"), b"other program");
    write(&outside.join("secret.txt"), b"outside secret");
    let program_dir = tmp.path().join("Java program");
    write(&program_dir.join("weights/second.bin.gz"), b"second root weight");
    let program_link = tmp.path().join("program link");
    symlink(&program_dir, &program_link).unwrap();
    let java = java_with(tmp.path(), "Lizzie Next", json!([
        { "name": "Linked", "isDefault": true, "command": "engines/katago/linux-x64/katago gtp -model weights/linked.bin.gz -config configs/linked.cfg" },
        { "name": "Dotdot", "command": "engines/katago/linux-x64/katago gtp -model weights/../../outside/far.bin.gz" },
        { "name": "Linked program", "command": "engines/elsewhere/katago-other gtp" },
        { "name": "Inside", "command": format!("engines/katago/linux-x64/katago gtp -model weights/net.bin.gz -human-model \"{}\"", s(&program_dir.join("weights/second.bin.gz"))) },
    ]), json!({}));
    symlink(outside.join("far.bin.gz"), java.join("weights/linked.bin.gz")).unwrap();
    symlink(outside.join("far.cfg"), java.join("configs/linked.cfg")).unwrap();
    symlink(&outside, java.join("engines/elsewhere")).unwrap();
    let folder = java.join("engines/katago/linux-x64");
    write(&folder.join("deep/er/kept.txt"), b"kept");
    symlink(outside.join("secret.txt"), folder.join("deep/er/escape.txt")).unwrap();
    symlink("../../../../../outside/secret.txt", folder.join("deep/up.txt")).unwrap();
    symlink("../docs/readme.txt", folder.join("deep/inside.txt")).unwrap();
    let product = tmp.path().join("product");
    let resources = storage(&product).resources_dir;
    let mut wb = workbench(&product, Recorder::default());

    let p = wb.preview_java_import(java_import::read(&JavaSource::new(&java, Some(&program_link))).unwrap());
    let files: Vec<_> = p.engines.iter().map(|e| e.java_files).collect();
    assert_eq!(files, [InJavaFolders, InJavaFolders, Elsewhere, InJavaFolders]);
    let inside = [folder.join("katago"), folder.join("libz.so.1"), folder.join("docs/readme.txt"), folder.join("deep/er/kept.txt"), folder.join("docs/readme.txt")];
    let weights = [java.join("weights/net.bin.gz"), program_dir.join("weights/second.bin.gz")];
    assert_eq!(p.engine_copy_bytes, Some(size_of(&inside) + size_of(&weights)));

    let (report, _) = import_with_copy(&mut wb, p.id);
    let files: Vec<_> = report.engines.iter().map(|e| e.java_files).collect();
    assert_eq!(files, [Copied, Copied, Elsewhere, Copied]);
    for bytes in [&b"far weight"[..], b"far config", b"other program", b"outside secret"] {
        assert_eq!(holding(&resources, bytes), Vec::<PathBuf>::new(), "{}", String::from_utf8_lossy(bytes));
    }
    let copy = std::fs::read_dir(resources.join("java-import/engines")).unwrap().next().unwrap().unwrap().path();
    assert_eq!(std::fs::read(copy.join("deep/inside.txt")).unwrap(), b"readme");
    assert_eq!(std::fs::read(copy.join("deep/er/kept.txt")).unwrap(), b"kept");

    let commands = read_back_commands(&product);
    let here = |path: &str| Path::new(path).starts_with(&resources);
    assert!(here(&split_command(&commands[0])[0]), "{}", commands[0]);
    assert_eq!(option_values(&commands[0], "-model"), [s(&java.join("weights/linked.bin.gz"))]);
    assert_eq!(option_values(&commands[0], "-config"), [s(&java.join("configs/linked.cfg"))]);
    let far = &option_values(&commands[1], "-model")[0];
    let far_target = outside.join("far.bin.gz").canonicalize().unwrap();
    assert!(!here(far) && Path::new(far).canonicalize().unwrap() == far_target, "{}", commands[1]);
    assert_eq!(split_command(&commands[2])[0], s(&java.join("engines/elsewhere/katago-other")));
    for option in ["-model", "-human-model"] {
        assert!(here(&option_values(&commands[3], option)[0]), "{}", commands[3]);
    }
    assert!(missing_files(&commands[3]).is_empty(), "{}", commands[3]);
}

#[cfg(unix)]
#[test]
fn command_links_in_the_program_folder_do_not_add_second_model_or_config_copies() {
    for linked in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let root = reached(tmp.path(), linked);
        let java = java_with(&root, "Java", json!([
            {"name":"Direct", "command":KATA_MINE},
            {"name":"Alias", "command":"engines/katago/linux-x64/katago gtp -model engines/katago/linux-x64/net.bin.gz -config engines/katago/linux-x64/mine.cfg"}
        ]), json!({}));
        let folder = java.join("engines/katago/linux-x64");
        std::os::unix::fs::symlink(java.join("weights/net.bin.gz"), folder.join("net.bin.gz")).unwrap();
        std::os::unix::fs::symlink(java.join("configs/mine.cfg"), folder.join("mine.cfg")).unwrap();
        let product = root.join("product");
        let resources = storage(&product).resources_dir;
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        import_with_copy(&mut wb, p.id);
        let commands = read_back_commands(&product);
        assert_eq!(commands[0], commands[1], "linked {linked}");
        assert_eq!(holding(&resources, b"a weight of my own").len(), 1, "linked {linked}");
        assert_eq!(holding(&resources, b"numSearchThreads = 3\n").len(), 1, "linked {linked}");
        let p = preview(&mut wb, &java);
        assert_eq!(p.engine_copy_bytes, Some(0), "linked {linked}");
    }
}

/// One weight named by two paths that differ only in how they lead to it is copied once and both
/// commands name that copy: beside the engines, and inside the program folder copied whole, where
/// the copy is the folder's.
#[test]
fn one_weight_named_two_ways_is_copied_once() {
    for weight_dir in ["weights", "engines/katago/linux-x64"] {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_with(tmp.path(), "Lizzie Next", json!([
            { "name": "A", "isDefault": true, "command": format!("engines/katago/linux-x64/katago gtp -model {weight_dir}/w.bin.gz") },
            { "name": "B", "command": format!("engines/katago/linux-x64/katago gtp -model {weight_dir}/sub/../w.bin.gz") },
        ]), json!({}));
        write(&java.join(weight_dir).join("w.bin.gz"), b"one weight");
        std::fs::create_dir_all(java.join(weight_dir).join("sub")).unwrap();
        let product = tmp.path().join("product");
        let resources = storage(&product).resources_dir;
        let mut wb = workbench(&product, Recorder::default());

        let p = preview(&mut wb, &java);
        let folder = java.join("engines/katago/linux-x64");
        let expected = size_of(&[folder.join("katago"), folder.join("libz.so.1"), folder.join("docs/readme.txt")]) + b"one weight".len() as u64;
        assert_eq!(p.engine_copy_bytes, Some(expected), "{weight_dir}");
        import_with_copy(&mut wb, p.id);

        assert_eq!(holding(&resources, b"one weight").len(), 1, "{weight_dir}: {:?}", holding(&resources, b"one weight"));
        let models: Vec<Vec<String>> = read_back_commands(&product).iter().map(|c| option_values(c, "-model")).collect();
        assert_eq!(models[0], models[1], "{weight_dir}");
        let model = Path::new(&models[0][0]);
        assert_eq!(std::fs::read(model).unwrap(), b"one weight");
        let inventory = ResourceStore::new(&resources).inventory().unwrap();
        if weight_dir == "weights" {
            assert_eq!(inventory.weights.iter().map(|w| w.path.clone()).collect::<Vec<_>>(), [resources.join("weights/w.bin.gz")]);
        } else {
            assert!(model.starts_with(resources.join("java-import/engines")), "{model:?}");
            assert!(inventory.weights.is_empty(), "{:?}", inventory.weights);
        }
    }
}

/// A managed subfolder must not redirect staging or publication outside the resource root.
#[cfg(unix)]
#[test]
fn linked_resource_folders_are_refused_without_writes() {
    for sub in ["java-import", "java-import/configs", "java-import/engines", "java-import/history", "weights"] {
        let tmp = tempfile::tempdir().unwrap();
        let java = java_fixture(tmp.path());
        let product = tmp.path().join("product");
        let resources = storage(&product).resources_dir;
        let outside = tmp.path().join("outside");
        let mut wb = workbench(&product, Recorder::default());
        let p = preview(&mut wb, &java);
        let link = resources.join(sub);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let before = product_files(&product);
        let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
        let stage = job.run(|_, _| {});
        if wb.finish_java_engine_copy(p.id, stage).is_ok() {
            assert!(wb.apply_java_import(p.id, &[], false, false, true, None).is_err());
        }
        assert_eq!(product_files(&product), before, "{sub}");
    }
}

#[test]
fn two_engines_on_javas_unchanged_config_share_one_imported_file() {
    let tmp = tempfile::tempdir().unwrap();
    let gtp = "-config engines/katago/configs/gtp.cfg";
    let java = java_with(tmp.path(), "Lizzie Next", json!([
        { "name": "A", "isDefault": true, "command": format!("engines/katago/linux-x64/katago gtp -model weights/net.bin.gz {gtp}") },
        { "name": "B", "command": format!("engines/katago/linux-x64/katago gtp {gtp}") },
    ]), json!({}));
    let product = tmp.path().join("product");
    let resources = storage(&product).resources_dir;
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    copy_and_apply(&mut wb, p.id).unwrap().unwrap();
    let copies = holding(&resources, JAVA_GTP);
    assert_eq!(copies.len(), 1);
    for command in read_back_commands(&product) {
        assert_eq!(option_values(&command, "-config"), [s(&copies[0])], "{command}");
    }
}

/// A value of any option naming a file the copied program folder brings (Leela Zero's `-w`) names
/// the copy; one naming a link in that folder to a file outside the Java folders keeps its path.
#[cfg(unix)]
#[test]
fn any_option_naming_a_file_of_a_copied_folder_names_the_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("Lizzie Next");
    let folder = java.join("engines/leelaz");
    write(&folder.join("leelaz"), b"#!/bin/sh\necho leelaz\n");
    write(&folder.join("weights.gz"), b"leela weights");
    write(&tmp.path().join("outside/far.gz"), b"far weights");
    std::os::unix::fs::symlink(tmp.path().join("outside/far.gz"), folder.join("far.gz")).unwrap();
    let config = json!({ "leelaz": { "engine-settings-list": [
        { "name": "Leela", "isDefault": true, "command": format!("\"{}\" -g -w \"{}\"", s(&folder.join("leelaz")), s(&folder.join("weights.gz"))) },
        { "name": "Leela far", "command": format!("\"{}\" -g -w \"{}\"", s(&folder.join("leelaz")), s(&folder.join("far.gz"))) },
    ] } });
    write(&java.join("config.txt"), config.to_string().as_bytes());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    copy_and_apply(&mut wb, p.id).unwrap().unwrap();
    std::fs::rename(&java, tmp.path().join("moved away")).unwrap();

    let commands = read_back_commands(&product);
    let copies = storage(&product).resources_dir.join("java-import/engines");
    let weight = &option_values(&commands[0], "-w")[0];
    assert!(Path::new(weight).starts_with(&copies), "{}", commands[0]);
    assert_eq!(std::fs::read(weight).unwrap(), b"leela weights");
    assert!(Path::new(&split_command(&commands[1])[0]).starts_with(&copies), "{}", commands[1]);
    assert_eq!(option_values(&commands[1], "-w"), [s(&folder.join("far.gz"))]);
}

/// Imports the engines `ids` of the Java settings, each on its own changed config, with their
/// copy; per engine: its saved id, the folder of its config, and that config's bytes.
fn import_engines_by_id(ids: &[&str]) -> Vec<(String, String, Vec<u8>)> {
    let tmp = tempfile::tempdir().unwrap();
    let engines: Vec<serde_json::Value> = ids.iter().enumerate().map(|(i, id)| json!({ "id": id, "name": format!("Engine {i}"), "isDefault": i == 0,
        "command": format!("engines/katago/linux-x64/katago gtp -model weights/net.bin.gz -config c{i}/kata.cfg") })).collect();
    let java = java_with(tmp.path(), "Lizzie Next", json!(engines), json!({}));
    for i in 0..ids.len() {
        write(&java.join(format!("c{i}/kata.cfg")), format!("# engine {i}\nmaxVisits = {}\n", 100 + i).as_bytes());
    }
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    let p = preview(&mut wb, &java);
    copy_and_apply(&mut wb, p.id).unwrap().unwrap();
    std::fs::rename(&java, tmp.path().join("moved away")).unwrap();
    let st = storage(&product);
    let configs = st.resources_dir.join("java-import/configs");
    settings::load_config(&st.config_file, &st.resources_dir).config.engine.engines.into_iter().map(|e| {
        let config = PathBuf::from(&option_values(&e.command, "-config")[0]);
        assert_eq!(config.parent().and_then(Path::parent), Some(configs.as_path()), "{}", e.command);
        let folder = config.parent().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        (e.id, folder, std::fs::read(&config).unwrap())
    }).collect()
}

fn assert_own_folders(imported: &[(String, String, Vec<u8>)], ids: &[&str]) {
    let saved: Vec<&str> = imported.iter().map(|(id, _, _)| id.as_str()).collect();
    assert_eq!(saved, ids, "the engine ids stay as in Java's settings");
    for (i, (_, folder, bytes)) in imported.iter().enumerate() {
        assert_eq!(*bytes, format!("# engine {i}\nmaxVisits = {}\n", 100 + i).into_bytes(), "{imported:?}");
        assert!(!imported[..i].iter().any(|(_, other, _)| other.eq_ignore_ascii_case(folder)), "one folder on Windows and macOS: {imported:?}");
    }
}

/// Two engines whose ids differ only by letter case get config folders that are two folders on
/// Windows and macOS too; each command names its own config.
#[test]
fn engine_ids_that_differ_only_by_case_get_their_own_config_folders() {
    let ids = ["KataGo", "katago"];
    assert_own_folders(&import_engines_by_id(&ids), &ids);
}

/// The name taken instead of a case-only twin (the id's hash) is itself the plain id of another
/// engine of this import: the folder is named once more.
#[test]
fn a_case_only_twin_whose_hash_name_is_another_engines_id_still_gets_its_own_folder() {
    use sha2::{Digest, Sha256};
    let hash = format!("{:x}", Sha256::digest(b"katago"))[..16].to_string();
    let ids = ["KataGo", hash.as_str(), "katago"];
    assert_own_folders(&import_engines_by_id(&ids), &ids);
}
