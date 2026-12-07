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
    let saved = saved_commands(&product);
    for command in &saved[..3] {
        assert!(command.contains("{resources}/java-import/engines/linux-x64-"), "{command}");
        assert!(!command.contains("Lizzie Next"), "{command}");
    }
    assert!(saved[0].contains("{resources}/configs/gtp.cfg") && saved[0].contains("{resources}/weights/net.bin.gz"), "{}", saved[0]);
    assert!(saved[1].contains("{resources}/configs/analysis.cfg"), "{}", saved[1]);
    assert!(saved[2].contains("{resources}/java-import/configs/"), "{}", saved[2]);
    // Outside the Java folders: kept; the changed config inside them: copied.
    let outside = tmp.path().join("outside");
    assert!(saved[3].contains(&s(&outside.join("katago-other"))) && saved[3].contains(&s(&outside.join("far.bin.gz"))), "{}", saved[3]);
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
    assert!(saved[0].contains("{resources}/configs/gtp.cfg"), "{}", saved[0]);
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
    ] } });
    write(&java.join("config.txt"), config.to_string().as_bytes());
    let mut wb = workbench(&tmp.path().join("product"), Recorder::default());
    let p = preview(&mut wb, &java);
    assert!(p.engines[0].java_app_missing && !p.engines[0].problems.is_empty(), "{:?}", p.engines[0]);
    assert!(!p.engines[1].java_app_missing && !p.engines[1].problems.is_empty(), "{:?}", p.engines[1]);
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
