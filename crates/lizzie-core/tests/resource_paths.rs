//! Paths into the resources directory through the settings files: kept as `{resources}…` in
//! `config.json`, actual paths in memory and at launch, wherever the resources directory is when
//! the settings are read.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use lizzie_core::api::ResourceEngineChoice;
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::profile::{EngineProfile, EngineStartup};
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::resources as r;
use lizzie_core::settings::{self, Config, Storage};
use lizzie_core::workbench::{prepare_resource_setup, Workbench};

#[derive(Clone, Default)]
struct Launches(Arc<Mutex<Vec<LaunchSpec>>>);

struct Io;
impl EngineIo for Io {
    fn send(&mut self, _: &str) -> std::io::Result<()> {
        Ok(())
    }
    fn terminate(self: Box<Self>) {}
}

impl Launcher for Launches {
    fn launch(&self, _: InstanceId, spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        self.0.lock().unwrap().push(spec.clone());
        Ok(Box::new(Io))
    }
}

fn storage(config: &Path, data: &Path) -> Storage {
    Storage::in_dirs(config, data)
}

fn workbench(storage: Storage, launches: &Launches) -> Workbench {
    Workbench::new(storage, None, Box::new(launches.clone()), Vec::new())
}

fn stored(storage: &Storage) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(&storage.config_file).unwrap()).unwrap()
}

fn text(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

/// A file under `dir`, created with its folders.
fn file(dir: &Path, relative: &str) -> PathBuf {
    let path = dir.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"fixture").unwrap();
    path
}

/// 从已下载资源新建: the entry made from a package, a weight and the shared config in the resources
/// directory is saved with `{resources}` paths, and after the whole data folder moves it starts from
/// the new place without any change.
#[test]
fn an_engine_from_downloaded_resources_starts_after_the_data_folder_moves() {
    let d = tempfile::tempdir().unwrap();
    let config_dir = d.path().join("config");
    let before = storage(&config_dir, &d.path().join("old place").join("data"));
    let resources = before.resources_dir.clone();
    let launches = Launches::default();
    let mut wb = workbench(before.clone(), &launches);
    let engine = ResourceEngineChoice {
        asset_id: "linux-cpu".into(),
        executable: text(&file(&resources, "engines/linux-cpu/katago")),
        config: text(&file(&resources, "configs/gtp.cfg")),
        backend: None,
        update_profile_id: None,
    };
    let weight = text(&file(&resources, "weights/b18 c384.bin.gz"));
    let choice = prepare_resource_setup(engine, weight, None, r::SetupScope::Engine).unwrap();
    let draft = r::new_profile(&choice, wb.resource_store().root()).unwrap();
    wb.save_engine_settings(vec![EngineProfile { is_default: true, ..draft.clone() }], EngineStartup::Default)
        .unwrap();
    let saved = wb.config().engine.engines[0].clone();
    assert_eq!(saved.command, draft.command, "the entry in memory keeps the actual paths");

    let relative = r#""{resources}/engines/linux-cpu/katago" gtp -model "{resources}/weights/b18 c384.bin.gz" -config "{resources}/configs/gtp.cfg""#;
    let file = stored(&before);
    let entry = &file["engine"]["engines"][0];
    assert_eq!(entry["command"], relative);
    assert_eq!(entry["managed"]["command"], relative);
    assert_eq!(entry["managed"]["weightPath"], "{resources}/weights/b18 c384.bin.gz");
    assert_eq!(entry["managed"]["configPath"], "{resources}/configs/gtp.cfg");
    drop(wb);

    let after = storage(&config_dir, &d.path().join("new place").join("data"));
    std::fs::create_dir_all(after.resources_dir.parent().unwrap().parent().unwrap()).unwrap();
    std::fs::rename(before.resources_dir.parent().unwrap(), after.resources_dir.parent().unwrap()).unwrap();
    let moved = &after.resources_dir;
    let launches = Launches::default();
    let mut wb = workbench(after.clone(), &launches);
    let entry = &wb.config().engine.engines[0];
    let actual = format!(
        r#""{}" gtp -model "{}" -config "{}""#,
        moved.join("engines/linux-cpu/katago").display(),
        moved.join("weights/b18 c384.bin.gz").display(),
        moved.join("configs/gtp.cfg").display(),
    );
    assert_eq!(entry.command, actual);
    assert!(r::is_managed(entry), "still owned by the resource store");
    assert_eq!(entry.managed.as_ref().unwrap().weight_path, text(&moved.join("weights/b18 c384.bin.gz")));
    wb.start_engines();
    let launched = launches.0.lock().unwrap().first().cloned().expect("the engine starts");
    assert_eq!(launched.program, text(&moved.join("engines/linux-cpu/katago")));
    let args: Vec<&str> = launched.args.iter().map(String::as_str).collect();
    let (model, config) = (text(&moved.join("weights/b18 c384.bin.gz")), text(&moved.join("configs/gtp.cfg")));
    assert_eq!(args, ["gtp", "-model", model.as_str(), "-config", config.as_str()]);
}

/// The lightweight model and the HumanSL model, and every form a command names a file in, round
/// trip through the settings file; paths outside the resources directory, and commands that run
/// on another host, stay as they are.
#[test]
fn paths_inside_the_resources_directory_round_trip_and_others_stay() {
    let d = tempfile::tempdir().unwrap();
    let (old, new) = (d.path().join("old/resources"), d.path().join("new data/resources"));
    let (o, n) = (text(&old), text(&new));
    let mut config = Config::default();
    config.quick_model.path = Some(format!("{o}/quick-analysis-models/light.bin.gz"));
    config.human_sl.model_path = Some(format!("{o}/humansl/b18c384nbt-humanv0.bin.gz"));
    let command = format!(
        "{o}/engines/katago gtp -model={o}/weights/a.bin.gz \"--config={o}/my configs/g.cfg\" \
         -human-model '{o}/humansl/h.bin.gz' -config {o}-copy/other.cfg \
         -override-config \"onnxProvider=openvino,onnxOpenVINOCacheDir={o}/runtime/cache\""
    );
    let ssh = EngineProfile {
        command: format!("{o}/engines/katago gtp"),
        ssh: Some(Default::default()),
        ..Default::default()
    };
    config.engine.engines = vec![EngineProfile { command: command.clone(), ..Default::default() }, ssh.clone()];
    config.analysis_engine.command = format!("ssh host {o}/engines/katago analysis");
    let file = d.path().join("config.json");
    settings::save_config(&file, &config, &old).unwrap();

    let on_disk: Config = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(
        on_disk.engine.engines[0].command,
        format!(
            "{{resources}}/engines/katago gtp -model={{resources}}/weights/a.bin.gz \"--config={{resources}}/my configs/g.cfg\" \
             -human-model '{{resources}}/humansl/h.bin.gz' -config {o}-copy/other.cfg \
             -override-config \"onnxProvider=openvino,onnxOpenVINOCacheDir={{resources}}/runtime/cache\""
        )
    );
    assert_eq!(on_disk.quick_model.path.as_deref(), Some("{resources}/quick-analysis-models/light.bin.gz"));
    assert_eq!(on_disk.human_sl.model_path.as_deref(), Some("{resources}/humansl/b18c384nbt-humanv0.bin.gz"));
    assert_eq!(on_disk.engine.engines[1], ssh, "a remote engine's command is left alone");
    assert_eq!(on_disk.analysis_engine.command, config.analysis_engine.command);

    let same = settings::load_config(&file, &old).config;
    assert_eq!(same, config, "read back with the same resources directory, nothing changed");

    let moved = settings::load_config(&file, &new).config;
    // The new directory holds a space: tokens that were not quoted are quoted now.
    let split = lizzie_core::engine::gtp::split_command;
    let expected: Vec<String> = split(&command).iter().map(|t| t.replace(&format!("{o}/"), &format!("{n}/"))).collect();
    let launch = split(&moved.engine.engines[0].command);
    assert_eq!(launch, expected);
    assert_eq!(launch[0], format!("{n}/engines/katago"));
    assert_eq!(launch[3], format!("--config={n}/my configs/g.cfg"));
    assert!(launch.contains(&format!("{o}-copy/other.cfg")));
    assert_eq!(moved.quick_model.path, Some(format!("{n}/quick-analysis-models/light.bin.gz")));
    assert_eq!(moved.human_sl.model_path, Some(format!("{n}/humansl/b18c384nbt-humanv0.bin.gz")));
    assert_eq!(moved.engine.engines[1], ssh);
    assert_eq!(moved.analysis_engine.command, config.analysis_engine.command);
}

/// A `{resources}` written by hand reads as the resources directory, with either separator after
/// it.
#[test]
fn a_hand_written_resources_path_is_expanded() {
    let d = tempfile::tempdir().unwrap();
    let st = storage(&d.path().join("config"), &d.path().join("data"));
    std::fs::create_dir_all(st.config_file.parent().unwrap()).unwrap();
    let written = serde_json::json!({
        "engine": { "engines": [{ "id": "a", "command": "{resources}/engines/katago gtp -model {resources}\\weights\\w.bin.gz -config \"{resources}/my cfg.cfg\"" }] },
        "quickModel": { "path": "{resources}/quick-analysis-models/light.bin.gz" },
    });
    std::fs::write(&st.config_file, written.to_string()).unwrap();
    let wb = workbench(st.clone(), &Launches::default());
    let res = text(&st.resources_dir);
    assert_eq!(
        wb.config().engine.engines[0].command,
        format!("{res}/engines/katago gtp -model {res}\\weights\\w.bin.gz -config \"{res}/my cfg.cfg\"")
    );
    assert_eq!(wb.config().quick_model.path, Some(format!("{res}/quick-analysis-models/light.bin.gz")));
}

/// Settings of `0.1.0`, which kept absolute paths, read unchanged; the next save keeps them relative.
#[test]
fn absolute_paths_of_earlier_settings_read_unchanged_and_save_relative() {
    let d = tempfile::tempdir().unwrap();
    let st = storage(&d.path().join("config"), &d.path().join("data"));
    let res = text(&st.resources_dir);
    let command = format!("\"{res}/engines/linux-cpu/katago\" gtp -model \"{res}/weights/w.bin.gz\"");
    std::fs::create_dir_all(st.config_file.parent().unwrap()).unwrap();
    let written = serde_json::json!({
        "engine": { "engines": [{ "id": "a", "command": command, "managed": { "command": command, "assetId": "linux-cpu" } }] },
        "humanSl": { "modelPath": format!("{res}/humansl/h.bin.gz") },
    });
    std::fs::write(&st.config_file, written.to_string()).unwrap();
    let mut wb = workbench(st.clone(), &Launches::default());
    assert_eq!(wb.config().engine.engines[0].command, command);
    assert!(r::is_managed(&wb.config().engine.engines[0]));
    assert_eq!(wb.config().human_sl.model_path, Some(format!("{res}/humansl/h.bin.gz")));
    assert_eq!(stored(&st)["engine"]["engines"][0]["command"], command.as_str(), "reading writes nothing");

    wb.set_auto_quick_analyze(false).unwrap();
    let relative = "\"{resources}/engines/linux-cpu/katago\" gtp -model \"{resources}/weights/w.bin.gz\"";
    let file = stored(&st);
    assert_eq!(file["engine"]["engines"][0]["command"], relative);
    assert_eq!(file["engine"]["engines"][0]["managed"]["command"], relative);
    assert_eq!(file["humanSl"]["modelPath"], "{resources}/humansl/h.bin.gz");
}
