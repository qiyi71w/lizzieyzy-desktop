//! Paths into the resources directory through the settings files: kept as `{resources}…` in
//! `config.json`, actual paths in memory and at launch, wherever the resources directory is when
//! the settings are read.

#[path = "support/seal.rs"]
mod seal;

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

    // The paths were joined onto the resources directory, so the system's separator follows it.
    let res = format!("{{resources}}{}", std::path::MAIN_SEPARATOR);
    let relative = format!(r#""{res}engines/linux-cpu/katago" gtp -model "{res}weights/b18 c384.bin.gz" -config "{res}configs/gtp.cfg""#);
    let file = stored(&before);
    let entry = &file["engine"]["engines"][0];
    assert_eq!(entry["command"], relative);
    assert_eq!(entry["managed"]["command"], relative);
    assert_eq!(entry["managed"]["weightPath"], format!("{res}weights/b18 c384.bin.gz"));
    assert_eq!(entry["managed"]["configPath"], format!("{res}configs/gtp.cfg"));
    // The writer holds a handle inside the data folder until sealing completes.
    seal::journal(wb.diagnostics());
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

/// A `{resources}` written by hand names the file inside the resources directory, with each
/// separator the documentation names after it (`/`; on Windows also `\`).
#[test]
fn a_hand_written_resources_path_names_the_file_inside() {
    let separators: &[&str] = if cfg!(windows) { &["/", "\\"] } else { &["/"] };
    for sep in separators {
        let d = tempfile::tempdir().unwrap();
        let st = storage(&d.path().join("config"), &d.path().join("data"));
        let res = &st.resources_dir;
        for f in ["engines/katago", "weights/w.bin.gz", "my cfg.cfg", "quick-analysis-models/light.bin.gz"] {
            file(res, f);
        }
        std::fs::create_dir_all(st.config_file.parent().unwrap()).unwrap();
        let command = format!(
            "{{resources}}{sep}engines{sep}katago gtp -model {{resources}}{sep}weights{sep}w.bin.gz -config \"{{resources}}{sep}my cfg.cfg\""
        );
        let quick = format!("{{resources}}{sep}quick-analysis-models{sep}light.bin.gz");
        let written = serde_json::json!({
            "engine": { "engines": [{ "id": "a", "command": command }] },
            "quickModel": { "path": quick },
        });
        std::fs::write(&st.config_file, written.to_string()).unwrap();
        let wb = workbench(st.clone(), &Launches::default());
        let tokens = lizzie_core::engine::gtp::split_command(&wb.config().engine.engines[0].command);
        for at in [0, 3, 5] {
            assert!(Path::new(&tokens[at]).is_file(), "{sep}: {} is not the file inside", tokens[at]);
        }
        let quick = wb.config().quick_model.path.clone().unwrap();
        assert!(Path::new(&quick).is_file(), "{sep}: {quick} is not the file inside");
    }
}

/// 跑谱贡献's engine and config, as its choosers write them (quoted) or typed (unquoted), follow the
/// resources directory; moved under a folder with a space, each is still one argument of the
/// contribution command.
#[test]
fn contribution_engine_and_config_follow_the_resources_directory() {
    let d = tempfile::tempdir().unwrap();
    let (old, new) = (d.path().join("old").join("resources"), d.path().join("new data").join("resources"));
    let in_dir = |root: &Path, dir: &str, name: &str| text(&root.join(dir).join(name));
    let mut config = Config::default();
    config.contribution.engine_path = format!("\"{}\"", in_dir(&old, "engines", "katago"));
    config.contribution.config_path = in_dir(&old, "configs", "contribute.cfg");
    let f = d.path().join("config.json");
    settings::save_config(&f, &config, &old).unwrap();
    let on_disk: Config = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    assert!(on_disk.contribution.engine_path.starts_with("\"{resources}"), "{}", on_disk.contribution.engine_path);
    assert!(on_disk.contribution.config_path.starts_with("{resources}"), "{}", on_disk.contribution.config_path);
    assert_eq!(settings::load_config(&f, &old).config.contribution, config.contribution);

    let moved = settings::load_config(&f, &new).config;
    let line = lizzie_core::contribution::command::build(&moved.contribution, None);
    let tokens = lizzie_core::engine::gtp::split_command(&line);
    assert_eq!(tokens[0], in_dir(&new, "engines", "katago"), "{line}");
    let config_at = tokens.iter().position(|t| t == "-config").unwrap();
    assert_eq!(tokens[config_at + 1], in_dir(&new, "configs", "contribute.cfg"), "{line}");
}

/// A settings change that writes `{resources}` for the files the settings already name is no
/// change: the running engine keeps running; a change of the files still restarts it.
#[test]
fn a_hand_written_resources_path_naming_the_same_files_is_no_change() {
    let d = tempfile::tempdir().unwrap();
    let st = storage(&d.path().join("config"), &d.path().join("data"));
    let res = text(&st.resources_dir);
    let exe = text(&st.resources_dir.join("engines").join("katago"));
    file(&st.resources_dir, "engines/katago");
    let hand_written = format!("{{resources}}{}", &exe[res.len()..]);
    let launches = Launches::default();
    let mut wb = workbench(st.clone(), &launches);
    let profile = EngineProfile { command: format!("{exe} gtp"), is_default: true, ..Default::default() };
    wb.save_engine_settings(vec![profile], EngineStartup::Default).unwrap();
    wb.start_engines();
    let launched = || launches.0.lock().unwrap().len();
    assert_eq!(launched(), 1);

    let mut same = wb.config().engine.engines[0].clone();
    same.command = format!("{hand_written} gtp");
    assert!(!wb.save_engine_settings(vec![same.clone()], EngineStartup::Default).unwrap(), "reported as a change");
    assert_eq!(wb.config().engine.engines[0].command, format!("{exe} gtp"));
    assert_eq!(launched(), 1, "the running engine was restarted");
    same.command = format!("{hand_written} gtp -override-config numSearchThreads=2");
    assert!(wb.save_engine_settings(vec![same], EngineStartup::Default).unwrap());
    assert_eq!(launched(), 2, "a changed command restarts the engine");

    let analysis = settings::AnalysisEngineSettings { command: format!("{exe} analysis"), ..Default::default() };
    assert_eq!(wb.save_analysis_engine_settings(analysis.clone(), "", true).unwrap(), Ok(true));
    let same = settings::AnalysisEngineSettings { command: format!("{hand_written} analysis"), ..analysis };
    assert_eq!(wb.save_analysis_engine_settings(same, "", true).unwrap(), Ok(false));

    let program = |command: String| lizzie_core::quick_links::QuickLinkSettings {
        show: true,
        programs: vec![lizzie_core::quick_links::QuickLinkProgram { name: "K".into(), command }],
    };
    assert!(wb.set_quick_links(program(exe.clone())).unwrap());
    assert!(!wb.set_quick_links(program(hand_written.clone())).unwrap());

    use lizzie_core::api::{CommandResult, ContributionCommand};
    let contribution = settings::ContributionSettings { engine_path: format!("\"{exe}\""), ..Default::default() };
    let save = |settings| ContributionCommand::SaveSettings { settings };
    assert!(matches!(wb.contribution(save(contribution.clone())).unwrap(), CommandResult::Done));
    let same = settings::ContributionSettings { engine_path: format!("\"{hand_written}\""), ..contribution };
    assert!(matches!(wb.contribution(save(same)).unwrap(), CommandResult::Unchanged));
}

/// A benchmark's GPU settings (`nnMaxBatchSize`, `numNNServerThreadsPerModel`) keep applying when the
/// files it measured inside the resources directory move with it, unchanged; a record of files
/// elsewhere is kept as it was.
#[test]
fn benchmark_settings_still_apply_after_the_resources_directory_moves() {
    use lizzie_core::engine::benchmark::Target;
    use lizzie_core::engine::tuning::{self, ThreadPolicy, ThreadSource};
    let d = tempfile::tempdir().unwrap();
    // The benchmark records the files it measured by their canonical paths; the resources
    // directory is named the same way here, as the program names its own (a temporary folder
    // may be named through a link, `/var` on macOS, or by a short name, `RUNNER~1` on Windows).
    let base = PathBuf::from(tuning::display_path(&d.path().canonicalize().unwrap().to_string_lossy()));
    let (old, new) = (base.join("old").join("resources"), base.join("new").join("resources"));
    let outside = base.join("outside");
    let exe_name = if cfg!(windows) { "katago.exe" } else { "katago" };
    let entry = |root: &Path| {
        let [exe, model, cfg] = [["engines", exe_name], ["weights", "w.bin.gz"], ["configs", "gtp.cfg"]].map(|[dir, name]| {
            let path = root.join(dir).join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"fixture").unwrap();
            text(&path)
        });
        let command = format!("\"{exe}\" gtp -model \"{model}\" -config \"{cfg}\"");
        let environment = Target::capture(&command, &[]).expect("capture").environment;
        let policy = ThreadPolicy {
            source: ThreadSource::BENCHMARK,
            threads: 8,
            nn_server_threads: 2,
            batch_size: 16,
            environment: Some(environment),
            ..ThreadPolicy::default()
        };
        EngineProfile { command, thread_policy: Some(policy), ..Default::default() }
    };
    let mut config = Config::default();
    config.engine.engines = vec![entry(&old), entry(&outside)];
    let f = base.join("config.json");
    settings::save_config(&f, &config, &old).unwrap();
    let applied = |entry: &EngineProfile| {
        let mut spec = Target::capture(&entry.command, &[]).expect("capture").launch;
        tuning::apply_launch_policy(&entry.command, entry.thread_policy.as_ref(), &mut spec);
        let overrides = tuning::overrides(&spec.args);
        ["nnmaxbatchsize", "numnnserverthreadspermodel"].map(|key| overrides.get(key).cloned())
    };
    // Apple Silicon leaves these to its hardware profile (`apply_apple_launch_policy`).
    let want = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        [None, None]
    } else {
        [Some("16".to_string()), Some("2".to_string())]
    };
    let in_place = settings::load_config(&f, &old).config;
    assert_eq!(applied(&in_place.engine.engines[0]), want, "in place");

    std::fs::create_dir_all(new.parent().unwrap()).unwrap();
    std::fs::rename(old.parent().unwrap(), new.parent().unwrap()).unwrap();
    let moved = settings::load_config(&f, &new).config;
    assert_eq!(applied(&moved.engine.engines[0]), want, "after the move");
    assert_eq!(moved.engine.engines[1], config.engine.engines[1], "a record of files elsewhere is kept");
    assert_eq!(applied(&moved.engine.engines[1]), want);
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
