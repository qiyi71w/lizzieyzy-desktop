//! The analysis engine's launch command (Java `AnalysisEngineLaunchCommand`,
//! `KataGoAutoSetupHelper.experimentalBackendOverrides`): the batch size of backends that pad
//! every batch, and the backend settings a command made for the same KataGo carries. Expectations
//! follow the Java tests and KataGo's own rule, `max(2, (analysis threads × search threads + 1) / 2)`.
//! Also the command 选择引擎 makes from an engine entry, and the `analysis.cfg` it checks or creates
//! for a Windows engine run from WSL.

use std::path::{Path, PathBuf};

use lizzie_core::engine::analysis_command::{backend_overrides, size_padded_batches};
use lizzie_core::resources::{build_gtp_command, ExperimentalBackend};

/// KataGo's `analysis_example.cfg`, as bundled: 2 analysis threads × 16 search threads, 64 rows.
const SHIPPED: &str = "numAnalysisThreads = 2  # positions in parallel\n\
                       numSearchThreadsPerAnalysisThread = 16\n\
                       nnMaxBatchSize = 64\n";

struct Configs {
    dir: tempfile::TempDir,
    count: u32,
}

impl Configs {
    fn new() -> Configs {
        Configs { dir: tempfile::tempdir().unwrap(), count: 0 }
    }

    /// An analysis command for `program` reading a config of `text`, with `overrides`.
    fn command_of(&mut self, program: &str, text: &str, overrides: &str) -> String {
        self.count += 1;
        let path = self.dir.path().join(format!("analysis config {}.cfg", self.count));
        std::fs::write(&path, text).unwrap();
        let overrides = if overrides.is_empty() { String::new() } else { format!(" -override-config {overrides}") };
        format!("{program} analysis -model model.bin.gz -config \"{}\"{overrides} -quit-without-waiting", path.display())
    }

    fn command(&mut self, text: &str, overrides: &str) -> String {
        self.command_of("katago", text, overrides)
    }
}

fn sized(command: &str) -> String {
    size_padded_batches(command, &[])
}

#[test]
fn padding_backends_get_a_batch_their_threads_can_fill() {
    let mut c = Configs::new();
    // A quick request on DirectML: 2 analysis threads × 1 search thread.
    let quick = c.command(
        SHIPPED,
        "onnxProvider=directml,analysisPVLen=15,numSearchThreads=,numSearchThreadsPerAnalysisThread=1",
    );
    assert_eq!(
        sized(&quick),
        quick.replace("numSearchThreadsPerAnalysisThread=1", "numSearchThreadsPerAnalysisThread=1,nnMaxBatchSize=2")
    );
    // (padding settings, analysis config, the batch size) — threads from the overrides, else
    // from the config; `numSearchThreads` counts as the per-analysis-thread value.
    let table = [
        ("onnxProvider=directml,numAnalysisThreads=6,numSearchThreads=,numSearchThreadsPerAnalysisThread=2", SHIPPED, 6),
        ("onnxProvider=directml", SHIPPED, 16),
        ("onnxProvider=directml", "numAnalysisThreads = 4\nnumSearchThreads = 3\nnnMaxBatchSize = 64\n", 6),
        ("onnxProvider=directml,numAnalysisThreads=1", "numSearchThreadsPerAnalysisThread = 1\nnnMaxBatchSize = 64\n", 2),
        ("onnxProvider=directml,numAnalysisThreads=3", "numSearchThreadsPerAnalysisThread = 3\nnnMaxBatchSize = 64\n", 5),
        ("onnxProvider=openvino,onnxOpenVINODeviceType=NPU", SHIPPED, 16),
        ("onnxProvider=openvino,onnxOpenVINODeviceTypeThread1=BATCH:NPU", SHIPPED, 16),
        ("onnxProvider=cpu,onnxPadBatch=true", SHIPPED, 16),
        ("metalPadBatch=true", SHIPPED, 16),
    ];
    for (overrides, config, batch) in table {
        let command = c.command(config, overrides);
        assert_eq!(
            sized(&command),
            command.replace(overrides, &format!("{overrides},nnMaxBatchSize={batch}")),
            "{overrides} / {config:?}"
        );
    }
}

#[test]
fn the_managed_directml_and_openvino_npu_engines_get_the_batch_size() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("analysis.cfg");
    std::fs::write(&config, SHIPPED).unwrap();
    for backend in [ExperimentalBackend::DirectMl, ExperimentalBackend::OpenVinoNpu] {
        let gtp = build_gtp_command(Path::new("/engines/katago"), Path::new("/w.bin.gz"), &config, Some(backend), Path::new("/data"))
            .unwrap();
        let analysis = gtp.replacen(" gtp ", " analysis ", 1);
        assert!(sized(&analysis).contains(",nnMaxBatchSize=16"), "{backend:?}: {}", sized(&analysis));
    }
    let gpu = build_gtp_command(
        Path::new("/engines/katago"),
        Path::new("/w.bin.gz"),
        &config,
        Some(ExperimentalBackend::OpenVinoGpu),
        Path::new("/data"),
    )
    .unwrap()
    .replacen(" gtp ", " analysis ", 1);
    assert_eq!(sized(&gpu), gpu);
}

#[test]
fn dynamic_backends_and_chosen_sizes_keep_the_command() {
    let mut c = Configs::new();
    let unchanged = [
        // CUDA, TensorRT, OpenCL, Eigen and the bundled Metal engine batch dynamically: their
        // commands carry no padding settings.
        c.command_of("/engines/cuda/katago", SHIPPED, "analysisPVLen=15,numSearchThreads=,numSearchThreadsPerAnalysisThread=1"),
        c.command_of("/engines/tensorrt/katago", SHIPPED, "analysisPVLen=15"),
        c.command_of("/engines/opencl/katago", SHIPPED, ""),
        c.command_of("/engines/eigen/katago", SHIPPED, "numAnalysisThreads=8"),
        c.command_of("/engines/metal/katago", SHIPPED, "analysisPVLen=15"),
        c.command(SHIPPED, "onnxProvider=cuda"),
        c.command(SHIPPED, "onnxProvider=openvino,onnxOpenVINODeviceType=GPU"),
        c.command(SHIPPED, "onnxProvider=directml,onnxPadBatch=false"),
        // A size the user wrote in the command is theirs.
        c.command(SHIPPED, "onnxProvider=directml,nnMaxBatchSize=8"),
        // A configured size already small enough.
        c.command("numAnalysisThreads = 2\nnumSearchThreads = 16\nnnMaxBatchSize = 4\n", "onnxProvider=directml"),
        // Threads that cannot be read.
        c.command("nnMaxBatchSize = 64\n", "onnxProvider=directml"),
        "katago analysis -config missing.cfg -override-config onnxProvider=directml".into(),
        "katago analysis -override-config".into(),
        String::new(),
    ];
    for command in unchanged {
        assert_eq!(sized(&command), command);
    }
}

#[test]
fn a_relative_config_is_read_where_the_launch_finds_it() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("analysis.cfg"), SHIPPED).unwrap();
    let command = "katago analysis -config analysis.cfg -override-config onnxProvider=directml";
    let roots: Vec<PathBuf> = vec![root.path().to_path_buf()];
    assert_eq!(
        size_padded_batches(command, &roots),
        "katago analysis -config analysis.cfg -override-config onnxProvider=directml,nnMaxBatchSize=16"
    );
}

#[test]
fn backend_settings_follow_the_engine_command() {
    let data = Path::new("/data");
    let command = |backend| {
        build_gtp_command(Path::new("/engines/katago"), Path::new("/w.bin.gz"), Path::new("/c.cfg"), backend, data).unwrap()
    };
    let cache = data.join("runtime").join("katago-openvino-cache");
    assert_eq!(backend_overrides(&command(Some(ExperimentalBackend::DirectMl))).as_deref(), Some("onnxProvider=directml"));
    assert_eq!(
        backend_overrides(&command(Some(ExperimentalBackend::OpenVinoGpu))),
        Some(format!("onnxProvider=openvino,onnxOpenVINOCacheDir={}", cache.display()))
    );
    assert_eq!(
        backend_overrides(&command(Some(ExperimentalBackend::OpenVinoNpu))),
        Some(format!("onnxProvider=openvino,onnxOpenVINOCacheDir={},onnxOpenVINODeviceType=NPU", cache.display()))
    );
    assert_eq!(backend_overrides(&command(None)), None);
    assert_eq!(backend_overrides(&command(Some(ExperimentalBackend::RocmGfx110x))), None);
    // Other settings of the engine are its own.
    assert_eq!(
        backend_overrides("katago gtp -override-config numSearchThreads=4,onnxProvider=directml,maxVisits=9"),
        Some("onnxProvider=directml".into())
    );
}

/// 选择引擎 on a host that is not Windows, where an engine entry may run a Windows KataGo (WSL).
#[cfg(not(windows))]
mod windows_engine_from_wsl {
    use std::path::{Path, PathBuf};

    use lizzie_core::engine::analysis_command::MadeCommand;
    use lizzie_core::engine::gtp::LaunchSpec;
    use lizzie_core::engine::profile::{EngineProfile, EngineStartup};
    use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
    use lizzie_core::resources::ANALYSIS_EXAMPLE;
    use lizzie_core::settings::Storage;
    use lizzie_core::workbench::Workbench;

    struct NoEngine;
    impl Launcher for NoEngine {
        fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
            Err(std::io::Error::other("not started"))
        }
    }

    /// 选择引擎 on the only engine entry, which runs `command`, with `convert` as the conversion of
    /// Windows paths to paths here.
    fn chosen(dir: &Path, command: &str, convert: impl Fn(&str) -> Option<PathBuf> + Send + 'static) -> MadeCommand {
        let mut wb = Workbench::new(Storage::in_dirs(&dir.join("config"), &dir.join("data")), None, Box::new(NoEngine), Vec::new());
        wb.set_windows_path_converter(Box::new(convert));
        let entry = EngineProfile { id: "win".into(), name: "KataGo".into(), command: command.into(), ..EngineProfile::default() };
        wb.save_engine_settings(vec![entry], EngineStartup::Empty).unwrap();
        wb.generate_analysis_command(Some("win")).unwrap()
    }

    /// What `wslpath -u` does with the drives mounted under `drives` and the distribution `Ubuntu`
    /// being this one.
    fn mounted(drives: &Path) -> impl Fn(&str) -> Option<PathBuf> + Send + 'static {
        let drives = drives.to_path_buf();
        move |windows: &str| {
            let unix = windows.replace('\\', "/");
            match unix.strip_prefix("//wsl.localhost/Ubuntu") {
                Some(rest) => Some(PathBuf::from(rest)),
                None => Some(drives.join(unix[..1].to_lowercase()).join(&unix[3..])),
            }
        }
    }

    const ENGINE: &str = r"/mnt/d/k/katago.exe gtp -model D:\k\m.bin.gz -config D:\k\gtp.cfg";
    const ANALYSIS: &str = r"/mnt/d/k/katago.exe analysis -model D:\k\m.bin.gz -config D:\k\analysis.cfg -quit-without-waiting";

    /// The config's folder, reached through the conversion, gets the missing `analysis.cfg`, which
    /// is reported created; the command still names it as Windows does, for the engine reads it. A
    /// `\\wsl.localhost\…` config is reached the same way.
    #[test]
    fn a_missing_analysis_config_is_created_where_the_conversion_finds_it() {
        let dir = tempfile::tempdir().unwrap();
        let drives = dir.path().join("mnt");
        let made = chosen(dir.path(), ENGINE, mounted(&drives));
        let file = drives.join("d/k/analysis.cfg");
        assert_eq!(
            made,
            MadeCommand {
                command: ANALYSIS.into(),
                created_config: Some(file.to_string_lossy().into_owned()),
                unchecked_config: None,
            }
        );
        assert_eq!(std::fs::read(&file).unwrap(), ANALYSIS_EXAMPLE);

        let share = format!(r"\\wsl.localhost\Ubuntu{}", dir.path().join("share").display()).replace('/', "\\");
        let made = chosen(dir.path(), &format!(r"/mnt/d/k/katago.exe gtp -config {share}\gtp.cfg"), mounted(&drives));
        let file = dir.path().join("share/analysis.cfg");
        assert_eq!(made.command, format!(r"/mnt/d/k/katago.exe analysis -config {share}\analysis.cfg -quit-without-waiting"));
        assert_eq!((made.created_config, made.unchecked_config), (Some(file.to_string_lossy().into_owned()), None));
        assert!(file.is_file());
    }

    /// An `analysis.cfg` already there, reached through the conversion, is the user's: left as it is.
    #[test]
    fn an_analysis_config_already_there_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let drives = dir.path().join("mnt");
        let file = drives.join("d/k/analysis.cfg");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "numAnalysisThreads = 3\n").unwrap();
        let made = chosen(dir.path(), ENGINE, mounted(&drives));
        assert_eq!(made, MadeCommand { command: ANALYSIS.into(), created_config: None, unchecked_config: None });
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "numAnalysisThreads = 3\n");
    }

    /// A path the conversion refuses (a drive not mounted, no `wslpath`): the same command, nothing
    /// created, and its `analysis.cfg` reported unchecked as the command names it.
    #[test]
    fn an_analysis_config_the_conversion_refuses_is_reported_unchecked() {
        /// Every file under `dir` with its bytes.
        fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
            let mut out = Vec::new();
            let mut stack = vec![dir.to_path_buf()];
            while let Some(at) = stack.pop() {
                for entry in std::fs::read_dir(&at).unwrap().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else {
                        out.push((path.clone(), std::fs::read(&path).unwrap()));
                    }
                }
            }
            out.sort();
            out
        }
        let dir = tempfile::tempdir().unwrap();
        let mut wb = Workbench::new(Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data")), None, Box::new(NoEngine), Vec::new());
        wb.set_windows_path_converter(Box::new(|_| None));
        let entry = EngineProfile { id: "win".into(), name: "KataGo".into(), command: ENGINE.into(), ..EngineProfile::default() };
        wb.save_engine_settings(vec![entry], EngineStartup::Empty).unwrap();
        let before = files(dir.path());
        let made = wb.generate_analysis_command(Some("win")).unwrap();
        assert_eq!(
            made,
            MadeCommand { command: ANALYSIS.into(), created_config: None, unchecked_config: Some(r"D:\k\analysis.cfg".into()) }
        );
        // The call wrote nothing: the test's folder holds what it held before.
        assert_eq!(files(dir.path()), before);
    }

    /// A `.exe` engine's config named from the root of the drive it runs on (`\tmp\gtp.cfg`): only
    /// Windows knows that drive, so its `analysis.cfg` is reported unchecked and nothing is written
    /// here, not even where the Linux path of the same name would be. Drive and UNC configs are
    /// as before.
    #[test]
    fn a_config_named_from_the_drive_root_is_reported_unchecked() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("k");
        let linux_twin = dir.path().join("cfg");
        std::fs::create_dir_all(&program).unwrap();
        std::fs::create_dir_all(&linux_twin).unwrap();
        let root_relative = format!("{}\\gtp.cfg", linux_twin.display()).replace('/', "\\");
        let written = root_relative.replace("gtp.cfg", "analysis.cfg");
        let made = chosen(dir.path(), &format!("{}/katago.exe gtp -config {root_relative}", program.display()), |_| None);
        assert_eq!(
            made,
            MadeCommand {
                command: format!("{}/katago.exe analysis -config {written} -quit-without-waiting", program.display()),
                created_config: None,
                unchecked_config: Some(written.clone()),
            }
        );
        assert!(!linux_twin.join("analysis.cfg").exists());
        assert!(!program.join("analysis.cfg").exists());

        for config in [r"D:\k\gtp.cfg", r"\\srv\k\gtp.cfg"] {
            let dir = tempfile::tempdir().unwrap();
            let made = chosen(dir.path(), &format!(r"/mnt/d/k/katago.exe gtp -config {config}"), |_| None);
            let analysis = config.replace("gtp.cfg", "analysis.cfg");
            assert_eq!(
                made,
                MadeCommand {
                    command: format!(r"/mnt/d/k/katago.exe analysis -config {analysis} -quit-without-waiting"),
                    created_config: None,
                    unchecked_config: Some(analysis.clone()),
                },
                "{config}"
            );
        }
    }

    /// A `.exe` engine's config named relative to the folder it starts in (`cfg\gtp.cfg`, or just
    /// `default_gtp.cfg`): the missing `analysis.cfg` is created in that folder of the launch (here
    /// the program's), the command naming it as before.
    #[test]
    fn a_relative_config_gets_its_analysis_config_in_the_folder_the_engine_starts_in() {
        for (config, written, beside) in [(r"cfg\gtp.cfg", r"cfg\analysis.cfg", "cfg/analysis.cfg"), ("default_gtp.cfg", "analysis.cfg", "analysis.cfg")] {
            let dir = tempfile::tempdir().unwrap();
            let program = dir.path().join("k");
            std::fs::create_dir_all(&program).unwrap();
            let made = chosen(dir.path(), &format!("{}/katago.exe gtp -config {config}", program.display()), |_| None);
            let file = program.join(beside);
            assert_eq!(
                made,
                MadeCommand {
                    command: format!("{}/katago.exe analysis -config {written} -quit-without-waiting", program.display()),
                    created_config: Some(file.to_string_lossy().into_owned()),
                    unchecked_config: None,
                },
                "{config}"
            );
            assert_eq!(std::fs::read(&file).unwrap(), ANALYSIS_EXAMPLE, "{config}");
        }
    }

    /// A `.exe` engine whose starting folder is not known (a program found on `PATH`) with a
    /// relative config: its `analysis.cfg` is reported unchecked, nothing created.
    #[test]
    fn a_relative_config_of_an_engine_starting_nowhere_known_is_reported_unchecked() {
        let dir = tempfile::tempdir().unwrap();
        let made = chosen(dir.path(), r"katago.exe gtp -config cfg\gtp.cfg", |_| None);
        assert_eq!(
            made,
            MadeCommand {
                command: r"katago.exe analysis -config cfg\analysis.cfg -quit-without-waiting".into(),
                created_config: None,
                unchecked_config: Some(r"cfg\analysis.cfg".into()),
            }
        );
    }

    /// An engine of this computer is made as before: its `analysis.cfg` is created beside its
    /// config, whatever the conversion would say.
    #[test]
    fn an_engine_of_this_computer_does_not_go_through_the_conversion() {
        let dir = tempfile::tempdir().unwrap();
        let configs = dir.path().join("k");
        std::fs::create_dir_all(&configs).unwrap();
        let made = chosen(dir.path(), &format!("katago gtp -config {}", configs.join("gtp.cfg").display()), |_| None);
        let file = configs.join("analysis.cfg");
        assert_eq!(
            made,
            MadeCommand {
                command: format!("katago analysis -config {} -quit-without-waiting", file.display()),
                created_config: Some(file.to_string_lossy().into_owned()),
                unchecked_config: None,
            }
        );
        assert!(file.is_file());
    }
}
