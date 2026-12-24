//! Copying the LizzieYzy Next (Java) engine files during a settings import, through the public
//! import operations: the preview offers the copy with its size, the copy runs off the workbench
//! with progress and a stop, and applying puts the files in place with the settings, the engine
//! commands naming the copies in the settings file's relative form. Java's files are only read.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use lizzie_core::api::{EngineProblem, ImportReportView, JavaEngineFiles};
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

/// Every file below `dir` with its bytes (nothing when it does not exist).
fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for e in entries {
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

fn size_of(paths: &[PathBuf]) -> u64 {
    paths.iter().map(|p| std::fs::metadata(p).unwrap().len()).sum()
}

fn preview(wb: &mut Workbench, java: &Path) -> lizzie_core::api::ImportPreviewView {
    wb.preview_java_import(java_import::read(&JavaSource::new(java, None)).unwrap())
}

/// Copies the engine files of preview `id` and applies it; the progress reported along the way.
fn import_with_copy(wb: &mut Workbench, id: u64) -> (ImportReportView, Vec<(u64, u64)>) {
    let job = wb.java_engine_copy(id, &[]).unwrap().expect("engines to copy");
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
    // The size: the program folder once (every file of it), the weight once, the changed config
    // once for each engine using it, and the two configs this program does not have yet: its
    // gtp.cfg from Java's unchanged one, its analysis.cfg from its own template.
    let folder = java.join("engines/katago/linux-x64");
    let expected = size_of(&[folder.join("katago"), folder.join("libz.so.1"), folder.join("docs/readme.txt"), java.join("weights/net.bin.gz")])
        + 2 * size_of(&[java.join("configs/mine.cfg")])
        + JAVA_GTP.len() as u64
        + JAVA_ANALYSIS.len() as u64;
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
    // The unchanged configs became this program's own; only the changed one was copied, per engine.
    assert_eq!(std::fs::read(resources.join("configs/gtp.cfg")).unwrap(), JAVA_GTP);
    assert_eq!(std::fs::read(resources.join("configs/analysis.cfg")).unwrap(), JAVA_ANALYSIS);
    let config_dirs: Vec<PathBuf> = std::fs::read_dir(resources.join("java-import/configs")).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(config_dirs.len(), 2, "{config_dirs:?}");
    for dir in &config_dirs {
        assert_eq!(std::fs::read(dir.join("mine.cfg")).unwrap(), b"numSearchThreads = 3\n");
    }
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
    assert!(saved[0].contains("{resources}/configs/gtp.cfg") && saved[0].contains("{resources}/weights/net.bin.gz"), "{}", saved[0]);
    assert!(saved[1].contains("{resources}/configs/analysis.cfg"), "{}", saved[1]);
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
    let shared = |resources: &Path| (snapshot(&resources.join("java-import/engines")), snapshot(&resources.join("weights")), snapshot(&resources.join("configs")));
    let before = shared(&resources);
    // Only the changed config comes again, into the folders of the new engine entries.
    let p = preview(&mut wb, &java);
    assert_eq!(p.engine_copy_bytes, Some(2 * "numSearchThreads = 3\n".len() as u64));
    import_with_copy(&mut wb, p.id);
    assert_eq!(shared(&resources), before, "no second copy of the program folder, the weight or the configs");
}

#[test]
fn this_programs_own_configs_are_used_and_never_written_over() {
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
    assert!(slashed(&saved[0]).contains("{resources}/configs/gtp.cfg"), "{}", saved[0]);
    // The shipped configs are not copied into the engines' own folders.
    assert_eq!(std::fs::read_dir(resources.join("java-import/configs")).unwrap().count(), 2);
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
    assert!(wb.finish_java_engine_copy(p.id, staged).is_err());
    assert_eq!(product_files(&product), before);
    std::fs::rename(tmp.path().join("lib aside"), &lib).unwrap();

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

/// R09-5: a config that was Java's shipped one at the preview and changed before the import is
/// not made this program's `configs/gtp.cfg`: the import copies the changed one.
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
    std::fs::create_dir_all(product.join("data/strength-models/m")).unwrap();
    let resources = storage(&product).resources_dir;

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
    let mut wb_b = workbench(&product, Recorder::default());
    let p = wb_b.preview_java_import(java_import::read(&JavaSource::new(&java_b, Some(&java_a))).unwrap());
    let config_before = std::fs::read(storage(&product).config_file).ok();
    let b_first = copy_and_apply(&mut wb_b, p.id);
    if b_first.is_err() {
        assert_eq!(std::fs::read(storage(&product).config_file).ok(), config_before, "B refused with its settings unchanged");
    }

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

    // B, applied while A held its files (or again now), uses files that are there.
    if b_first.is_err() {
        copy_and_apply(&mut wb_b, p.id).unwrap().unwrap();
    }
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

/// A folder where this program's gtp.cfg goes is no config: the import with the copy is refused
/// rather than naming it, and nothing is kept.
#[test]
fn a_folder_in_place_of_this_programs_gtp_cfg_is_not_taken_for_it() {
    let tmp = tempfile::tempdir().unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let mut wb = workbench(&product, Recorder::default());
    std::fs::create_dir_all(storage(&product).resources_dir.join("configs/gtp.cfg")).unwrap();
    let before = product_files(&product);
    let p = preview(&mut wb, &java);
    let applied = copy_and_apply(&mut wb, p.id);
    assert!(applied.is_err(), "{applied:?}");
    assert_eq!(product_files(&product), before);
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

/// Where hard links cannot be made (exFAT drives; here, a staging folder on another file system
/// than the weights and configs), the files are copied into place and the import completes; a
/// config of this program written meanwhile is not written over.
#[cfg(target_os = "linux")]
#[test]
fn without_hard_links_the_files_are_copied_into_place() {
    use std::os::unix::fs::MetadataExt;
    use JavaEngineFiles::*;
    let tmp = tempfile::tempdir().unwrap();
    let device = |p: &Path| std::fs::metadata(p).unwrap().dev();
    let elsewhere = [Path::new("/dev/shm"), Path::new(env!("CARGO_TARGET_TMPDIR"))]
        .into_iter()
        .find(|p| p.is_dir() && device(p) != device(tmp.path()))
        .expect("a file system other than the temporary folder's");
    let other = tempfile::tempdir_in(elsewhere).unwrap();
    let java = java_fixture(tmp.path());
    let product = tmp.path().join("product");
    let resources = storage(&product).resources_dir;
    std::fs::create_dir_all(&resources).unwrap();
    std::os::unix::fs::symlink(other.path(), resources.join("java-import")).unwrap();
    let mut wb = workbench(&product, Recorder::default());

    let p = preview(&mut wb, &java);
    let job = wb.java_engine_copy(p.id, &[]).unwrap().unwrap();
    let staged = job.run(|_, _| {});
    assert!(wb.finish_java_engine_copy(p.id, staged).unwrap());
    write(&resources.join("configs/gtp.cfg"), b"# written meanwhile\n");
    let report = wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();

    let files: Vec<_> = report.engines.iter().map(|e| e.java_files).collect();
    assert_eq!(files, [Copied, Copied, Copied, Copied, Elsewhere]);
    assert_eq!(std::fs::read(resources.join("weights/net.bin.gz")).unwrap(), b"a weight of my own");
    assert_eq!(std::fs::read(resources.join("configs/gtp.cfg")).unwrap(), b"# written meanwhile\n");
    assert_eq!(std::fs::read(resources.join("configs/analysis.cfg")).unwrap(), JAVA_ANALYSIS);
    let commands = read_back_commands(&product);
    for command in &commands[..4] {
        assert!(missing_files(command).is_empty(), "{command}");
    }
    assert_eq!(option_values(&commands[0], "-config"), [s(&resources.join("configs/gtp.cfg"))]);
    let left: Vec<_> = std::fs::read_dir(other.path()).unwrap().map(|e| e.unwrap().file_name()).filter(|n| n.to_string_lossy().starts_with(".staging")).collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Two engines on Java's unchanged gtp.cfg, imported where this program has none yet: the copy
/// creates this program's gtp.cfg once and both engines use it.
#[test]
fn two_engines_on_javas_unchanged_config_share_this_programs_new_one() {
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
    assert_eq!(std::fs::read(resources.join("configs/gtp.cfg")).unwrap(), JAVA_GTP);
    for command in read_back_commands(&product) {
        assert_eq!(option_values(&command, "-config"), [s(&resources.join("configs/gtp.cfg"))], "{command}");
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
