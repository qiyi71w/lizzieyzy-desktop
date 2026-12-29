//! Resource lifecycle through Workbench and the same off-lock runner as the shell.
use lizzie_core::{
    api::{OfficialWeightView, ResourceCommand, ResourceItem, ResourceResult},
    engine::{
        gtp::LaunchSpec,
        profile::{EngineProfile, EngineStartup},
        runtime::{EngineInput, EngineIo, InstanceId, Launcher},
    },
    resources as r,
    settings::{DownloadSettings, DownloadSource, NetworkSettings, ProxyMode, Storage},
    workbench::{fetch_remote_weights, prepare_resource_setup, run_resource_job, ResourceJob, ResourceRun, Workbench},
};
use sha2::{Digest, Sha256};
use std::{
    io::{self, Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
struct NoLaunch;
impl Launcher for NoLaunch {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> io::Result<Box<dyn EngineIo>> {
        Err(io::Error::other("not launched in this test"))
    }
}
struct Probe;
impl r::Probe for Probe {
    fn run(&self, program: &str, args: &[String], _: Duration) -> io::Result<r::ProbeOutput> {
        Ok(if args == ["version"] {
            r::ProbeOutput {
                exit_code: Some(0),
                stdout: "KataGo v1.18.2".into(),
                ..Default::default()
            }
        } else if program.contains("nvidia-smi") {
            r::ProbeOutput {
                exit_code: Some(0),
                stdout: "RTX 4070, 8.9, 580.88, 12288".into(),
                ..Default::default()
            }
        } else {
            r::ProbeOutput {
                exit_code: Some(1),
                ..Default::default()
            }
        })
    }
    fn read_file(&self, _: &Path) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::NotFound.into())
    }
    fn list_dir(&self, _: &Path) -> io::Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }
    fn env_var(&self, _: &str) -> Option<String> {
        None
    }
}
struct Fetch(Vec<u8>);
impl r::Fetch for Fetch {
    fn get(&self, _: &str, start: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        let offset = start.unwrap_or(0) as usize;
        Ok(r::FetchResponse {
            status: if offset == 0 { 200 } else { 206 },
            total_length: Some(self.0.len() as u64),
            content_type: None,
            content_range: (offset > 0).then(|| r::ContentRange {
                start: offset as u64,
                end: self.0.len() as u64 - 1,
                total: self.0.len() as u64,
            }),
            body: Box::new(Cursor::new(self.0[offset..].to_vec())),
        })
    }
}
/// Saves 下载源 as 网络设置 does, sent from the setting saved now.
fn choose(wb: &mut Workbench, source: DownloadSource, custom_prefix: &str) {
    let expected = wb.config().download.clone();
    let next = DownloadSettings { source, custom_prefix: custom_prefix.into() };
    assert_eq!(wb.set_download_source(next, &expected).unwrap(), ResourceResult::Done);
}
fn fixture() -> (tempfile::TempDir, Workbench) {
    let d = tempfile::tempdir().unwrap();
    let wb = Workbench::new(
        Storage::in_dirs(&d.path().join("config"), &d.path().join("data")),
        None,
        Box::new(NoLaunch),
        vec![d.path().into()],
    );
    (d, wb)
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn archive() -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("katago", b"fixture executable".as_slice()),
        ("default_gtp.cfg", b"numSearchThreads=4"),
        ("analysis_example.cfg", b"analysis=1"),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
fn package_job(wb: &mut Workbench, bytes: &[u8]) -> ResourceJob {
    package_job_for(wb, "linux-cpu", bytes)
}
/// The download of package `asset`, its catalog entry describing `bytes` (an [`archive`]).
fn package_job_for(wb: &mut Workbench, asset: &str, bytes: &[u8]) -> ResourceJob {
    let mut job = wb
        .begin_resource_task(ResourceCommand::Download {
            item: ResourceItem::Package {
                asset: asset.into(),
                confirmed: true,
                backend: None,
                weight: None,
            },
        })
        .unwrap();
    let a = job.catalog.assets.get_mut(asset).unwrap();
    a.size_bytes = bytes.len() as u64;
    a.sha256 = digest(bytes);
    a.executable_sha256 = digest(b"fixture executable");
    a.executable_size_bytes = b"fixture executable".len() as u64;
    job
}
fn run(wb: &mut Workbench, job: &ResourceJob, fetch: &(dyn r::Fetch + Sync)) {
    let result = run_resource_job(job, fetch, &Probe, |phase, b, t| {
        wb.resource_progress(job.id, phase, b, t);
    });
    assert!(wb.complete_resource_task(job.id, result));
}
#[test]
fn failed_runtime_repair_invalidates_every_reinstalled_program() {
    let (_dir, mut wb) = fixture();
    let machine = wb.begin_resource_task(ResourceCommand::Inspect { refresh: false }).unwrap();
    assert!(wb.complete_resource_task(machine.id, Ok(lizzie_core::workbench::ResourceCompletion {
        machine: Some(r::MachineFacts { os: "windows".into(), arch: "x86_64".into(), ..Default::default() }),
        ..Default::default()
    })));
    let bytes = archive();
    let packages = ["windows-nvidia", "windows-tensorrt"];
    for id in packages {
        let mut job = package_job_for(&mut wb, id, &bytes);
        let a = job.catalog.assets.get_mut(id).unwrap();
        a.executable = "katago".into();
        a.required_files = vec![a.executable.clone()];
        run(&mut wb, &job, &Fetch(bytes.clone()));
    }
    let paths: Vec<_> = wb.resource_snapshot().inventory.packages.iter()
        .map(|p| p.executable.to_string_lossy().into_owned()).collect();
    assert_eq!(paths.len(), 2);
    let target = lizzie_core::api::ResourceEngineChoice {
        asset_id: "local".into(), executable: "independent".into(), config: "gtp.cfg".into(),
        backend: None, update_profile_id: None,
    };
    let other = wb.begin_resource_task(ResourceCommand::Verify { target, weight: None }).unwrap();
    run(&mut wb, &other, &Fetch(Vec::new()));
    for exe in &paths { assert!(wb.resource_verified_version(exe).is_some(), "{exe}"); }
    let mut repair = wb.begin_resource_task(ResourceCommand::RepairTensorRt { confirmed: true }).unwrap();
    for id in packages {
        let a = repair.catalog.assets.get_mut(id).unwrap();
        a.executable = "katago".into();
        a.required_files = vec![a.executable.clone()];
        a.size_bytes = bytes.len() as u64;
        a.sha256 = digest(&bytes);
        a.executable_sha256 = digest(b"fixture executable");
        a.executable_size_bytes = b"fixture executable".len() as u64;
    }
    // The packages install, then the runtime manifest cannot be parsed.
    let result = run_resource_job(&repair, &Fetch(bytes), &Probe, |_, _, _| {});
    assert_eq!(result.replaced.len(), 2, "both programs installed before the runtime failure");
    assert!(wb.complete_resource_task(repair.id, result));
    assert_eq!(wb.resource_snapshot().last_outcome.unwrap().status, "failed");
    assert!(wb.resource_verified_version("independent").is_some());
    for exe in paths { assert!(wb.resource_verified_version(&exe).is_none(), "stale check: {exe}"); }
}

#[test]
fn download_install_inventory_and_one_shot_outcome() {
    let (_d, mut wb) = fixture();
    let bytes = archive();
    let job = package_job(&mut wb, &bytes);
    run(&mut wb, &job, &Fetch(bytes));
    let view = wb.view(false).resources.unwrap();
    assert_eq!(view.inventory.packages.len(), 1);
    assert!(view.inventory.packages[0].usable);
    assert!(view.inventory.gtp_config.is_some());
    // The installed engine was started for its version right after the install.
    let outcome = view.last_outcome.unwrap();
    assert_eq!((outcome.status.as_str(), outcome.message_key.as_str()), ("done", "AutoSetup.packageInstalledChecked"));
    let executable = view.inventory.packages[0].executable.to_string_lossy().into_owned();
    assert_eq!(view.verification_executable.as_deref(), Some(executable.as_str()));
    assert_eq!(view.verification.unwrap().status, r::ValidationStatus::Valid);
    assert!(wb.view(false).resources.is_none_or(|v| v.last_outcome.is_none()));
    // The address it came from, then the outcome.
    let logs: Vec<_> = wb.take_logs().into_iter().map(|l| l.text).collect();
    assert_eq!(logs.len(), 2, "{logs:?}");
    assert!(logs[0].contains("downloaded from https://github.com/"), "{logs:?}");
    assert!(wb.config().engine.engines.is_empty());
}
/// Every address answers with an error.
struct Unavailable;
impl r::Fetch for Unavailable {
    fn get(&self, _: &str, _: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        Err(r::ResourceError::Http(503))
    }
}
/// A task that failed while downloading from `url`: the classification the shell's runner reports.
fn failed_downloading(err: r::ResourceError, url: &str) -> ResourceRun {
    ResourceRun { failed_download: Some(vec![url.into()]), ..ResourceRun::from(Err(err)) }
}
/// A failed download tells the interface which way out it has: no address delivered it (retry, and
/// change the download source for a GitHub file, with why the last address failed), this computer
/// could not write it (by cause), or neither (a file that failed its check). A task that downloads
/// nothing, or that failed after its files arrived (installing them), is never blamed on download
/// addresses or on writing a download.
#[test]
fn failed_download_says_whether_addresses_or_this_computer_failed() {
    use lizzie_core::api::{LocalFailure, SourceFailure};
    const GITHUB_FILE: &str = "https://github.com/lightvector/KataGo/releases/download/v1/pkg.zip";
    let (_d, mut wb) = fixture();
    let bytes = archive();
    let job = package_job(&mut wb, &bytes);
    run(&mut wb, &job, &Unavailable);
    let outcome = wb.resource_snapshot().last_outcome.unwrap();
    assert_eq!((outcome.status.as_str(), outcome.message_key.as_str()), ("failed", "AutoSetup.downloadSourcesFailed"));
    assert_eq!((outcome.source_failure, outcome.local_failure), (Some(SourceFailure::Http { status: 503 }), None));
    assert_eq!(outcome.detail, "", "the interface says why in its own language");
    assert!(outcome.follows_download_source, "a package on GitHub follows the download source");
    let logs: Vec<_> = wb.take_logs().into_iter().map(|l| l.text).collect();
    assert!(logs.iter().any(|l| l.contains("gave up https://github.com/")), "{logs:?}");
    assert!(logs.iter().any(|l| l.contains("failed: AutoSetup.downloadSourcesFailed") && l.contains("503")), "{logs:?}");

    // Each reason the interface has words for reaches it without the core's English.
    let job = package_job(&mut wb, &bytes);
    assert!(wb.complete_resource_task(job.id, failed_downloading(r::ResourceError::Tls("certificate expired".into()), GITHUB_FILE)));
    let outcome = wb.resource_snapshot().last_outcome.unwrap();
    assert_eq!((outcome.message_key.as_str(), outcome.source_failure), ("AutoSetup.downloadSourcesFailed", Some(SourceFailure::Tls)));
    assert_eq!(outcome.detail, "");

    // A file only its own site serves (the NVIDIA runtime, a training-site weight): retry, but the
    // download source would not change where it comes from.
    let job = package_job(&mut wb, &bytes);
    let direct = failed_downloading(r::ResourceError::Http(503), "https://developer.download.nvidia.com/compute/cuda/redist/x.zip");
    assert!(wb.complete_resource_task(job.id, direct));
    let outcome = wb.resource_snapshot().last_outcome.unwrap();
    assert_eq!(outcome.message_key, "AutoSetup.downloadSourcesFailed");
    assert!(!outcome.follows_download_source, "a file not on GitHub does not follow the download source");

    for (kind, cause) in [
        (io::ErrorKind::StorageFull, LocalFailure::Space),
        (io::ErrorKind::PermissionDenied, LocalFailure::Permission),
        (io::ErrorKind::ReadOnlyFilesystem, LocalFailure::Permission),
        (io::ErrorKind::InvalidData, LocalFailure::Other),
    ] {
        let job = package_job(&mut wb, &bytes);
        assert!(wb.complete_resource_task(job.id, failed_downloading(r::ResourceError::Io(kind.into()), GITHUB_FILE)));
        let outcome = wb.resource_snapshot().last_outcome.unwrap();
        assert_eq!(outcome.message_key, "AutoSetup.downloadLocalFailed", "{kind:?}");
        assert_eq!((outcome.source_failure, outcome.local_failure), (None, Some(cause)), "{kind:?}");
    }

    // Installing what arrived could not write: not told as a download this computer could not write.
    let job = package_job(&mut wb, &bytes);
    assert!(wb.complete_resource_task(job.id, Err(r::ResourceError::Io(io::ErrorKind::StorageFull.into()))));
    let outcome = wb.resource_snapshot().last_outcome.unwrap();
    assert_eq!((outcome.message_key.as_str(), outcome.source_failure, outcome.local_failure), ("AutoSetup.failed", None, None));

    let job = package_job(&mut wb, &bytes);
    let integrity = r::ResourceError::Integrity { expected: "a".into(), actual: "b".into() };
    assert!(wb.complete_resource_task(job.id, failed_downloading(integrity, GITHUB_FILE)));
    let outcome = wb.resource_snapshot().last_outcome.unwrap();
    assert_eq!(outcome.message_key, "AutoSetup.packageChecksumFailed");
    assert_eq!((outcome.source_failure, outcome.local_failure), (None, None));

    let job = wb.begin_resource_task(ResourceCommand::Inspect { refresh: true }).unwrap();
    assert!(wb.complete_resource_task(job.id, Err(r::ResourceError::Http(503))));
    let outcome = wb.resource_snapshot().last_outcome.unwrap();
    assert_eq!((outcome.message_key.as_str(), outcome.source_failure, outcome.local_failure), ("AutoSetup.failed", None, None));
}
/// An engine that does not start: every probe fails as a missing program does.
struct NoStart;
impl r::Probe for NoStart {
    fn run(&self, _: &str, _: &[String], _: Duration) -> io::Result<r::ProbeOutput> {
        Err(io::ErrorKind::NotFound.into())
    }
    fn read_file(&self, _: &Path) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::NotFound.into())
    }
    fn list_dir(&self, _: &Path) -> io::Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }
    fn env_var(&self, _: &str) -> Option<String> {
        None
    }
}
/// An engine that does not start stays installed; the outcome says the check failed.
#[test]
fn installed_package_that_does_not_start_is_reported_installed_and_failed() {
    let (_d, mut wb) = fixture();
    let bytes = archive();
    let job = package_job(&mut wb, &bytes);
    let result = run_resource_job(&job, &Fetch(bytes), &NoStart, |_, _, _| {});
    assert!(wb.complete_resource_task(job.id, result));
    let view = wb.resource_snapshot();
    assert_eq!(view.inventory.packages.len(), 1);
    let outcome = view.last_outcome.unwrap();
    assert_eq!((outcome.status.as_str(), outcome.message_key.as_str()), ("failed", "AutoSetup.packageInstalledCheckFailed"));
    assert_ne!(view.verification.unwrap().status, r::ValidationStatus::Valid);
    assert!(wb.config().engine.engines.is_empty());
}
/// Answers the first `.1` requests as an HTTPS filter that intercepts the connection does, then
/// serves the package.
struct Intercepting(Vec<u8>, std::sync::atomic::AtomicU32);
impl r::Fetch for Intercepting {
    fn get(&self, url: &str, start: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        if self
            .1
            .fetch_update(
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
                |n| n.checked_sub(1),
            )
            .is_ok()
        {
            return Err(r::ResourceError::Intercepted(
                "client error (Connect): received corrupt message of type InvalidContentType".into(),
            ));
        }
        Fetch(self.0.clone()).get(url, start)
    }
}
/// Intercepted connections are made again; when every one is, the message explains it and the
/// log keeps the error.
#[test]
fn intercepted_download_is_tried_again_and_then_explained() {
    let (_d, mut wb) = fixture();
    let bytes = archive();
    let job = package_job(&mut wb, &bytes);
    run(&mut wb, &job, &Intercepting(bytes.clone(), 2.into()));
    let outcome = wb.resource_snapshot().last_outcome.unwrap();
    assert_eq!((outcome.status.as_str(), outcome.message_key.as_str()), ("done", "AutoSetup.packageInstalledChecked"));

    let (_d, mut wb) = fixture();
    let job = package_job(&mut wb, &bytes);
    run(&mut wb, &job, &Intercepting(bytes, u32::MAX.into()));
    let view = wb.resource_snapshot();
    assert!(view.inventory.packages.is_empty());
    let outcome = view.last_outcome.unwrap();
    assert_eq!((outcome.status.as_str(), outcome.message_key.as_str(), outcome.detail.as_str()), ("failed", "AutoSetup.httpsIntercepted", ""));
    let logs = wb.take_logs();
    assert!(logs.iter().any(|l| l.warn && l.text.contains("AutoSetup.httpsIntercepted") && l.text.contains("InvalidContentType")), "{:?}", logs.iter().map(|l| &l.text).collect::<Vec<_>>());
}
/// Serves `good` at `https://github.com/` and katagotraining addresses, and other bytes of the
/// same length everywhere else; keeps each address asked for with the offset it asked from.
struct ByAddress(Vec<u8>, Mutex<Vec<(String, Option<u64>)>>);
impl r::Fetch for ByAddress {
    fn get(&self, url: &str, start: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        self.1.lock().unwrap().push((url.into(), start));
        let genuine = url.starts_with("https://github.com/") || url.starts_with("https://media.katagotraining.org/");
        let bytes = if genuine { self.0.clone() } else { vec![b'x'; self.0.len()] };
        Fetch(bytes).get(url, start)
    }
}
/// Through a chosen accelerator, an engine package is asked for through it first; bytes from
/// there that are not the package (its SHA-256 differs) are discarded and the GitHub address
/// delivers the package, which is installed. Each address is logged.
#[test]
fn an_engine_package_goes_on_to_its_next_address_when_the_digest_differs() {
    let (_d, mut wb) = fixture();
    choose(&mut wb, DownloadSource::Custom, "https://acc.test/");
    let bytes = archive();
    let job = package_job(&mut wb, &bytes);
    let github = job.catalog.asset_url(&job.catalog.assets["linux-cpu"]).unwrap();
    let fetch = ByAddress(bytes, Mutex::default());
    run(&mut wb, &job, &fetch);
    let outcome = wb.resource_snapshot().last_outcome.unwrap();
    assert_eq!((outcome.status.as_str(), outcome.message_key.as_str()), ("done", "AutoSetup.packageInstalledChecked"));
    assert_eq!(wb.resource_snapshot().inventory.packages.len(), 1);
    let accelerated = format!("https://acc.test/{github}");
    assert_eq!(*fetch.1.lock().unwrap(), [(accelerated.clone(), None), (github.clone(), None)]);
    let logs: Vec<_> = wb.take_logs().into_iter().map(|l| (l.warn, l.text)).collect();
    assert!(logs[0].0 && logs[0].1.contains(&format!("gave up {accelerated}: Integrity failure")), "{logs:?}");
    assert!(!logs[1].0 && logs[1].1.contains(&format!("downloaded from {github}")), "{logs:?}");
}
/// An accelerator saved with a user name or password (taken before the format refused it) is not
/// put before an engine package's address, nor is any other, and the settings file keeps it as it is.
#[test]
fn an_engine_package_does_not_go_through_a_saved_accelerator_with_credentials() {
    let d = tempfile::tempdir().unwrap();
    // As an earlier version wrote it, before the format refused credentials.
    let file = d.path().join("config/config.json");
    let legacy = r#"{"download":{"githubAccelerator":"https://user:secret@acc.test/"}}"#;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, legacy).unwrap();
    let mut wb = Workbench::new(
        Storage::in_dirs(&d.path().join("config"), &d.path().join("data")),
        None,
        Box::new(NoLaunch),
        vec![d.path().into()],
    );
    let bytes = archive();
    let job = package_job(&mut wb, &bytes);
    let github = job.catalog.asset_url(&job.catalog.assets["linux-cpu"]).unwrap();
    let fetch = ByAddress(bytes, Mutex::default());
    run(&mut wb, &job, &fetch);
    assert_eq!(*fetch.1.lock().unwrap(), [(github, None)]);
    assert_eq!(wb.resource_snapshot().inventory.packages.len(), 1);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), legacy);
}
/// A folder at the engine package's config file location fails the install: the outcome names
/// the location, nothing is installed and the folder stays.
#[test]
fn a_folder_at_the_config_location_fails_the_package_install_naming_it() {
    let (_d, mut wb) = fixture();
    let bytes = archive();
    let job = package_job(&mut wb, &bytes);
    let gtp = job.store.gtp_config();
    std::fs::create_dir_all(gtp.join("mine")).unwrap();
    run(&mut wb, &job, &Fetch(bytes));
    let view = wb.resource_snapshot();
    let outcome = view.last_outcome.unwrap();
    assert_eq!(
        (outcome.status.as_str(), outcome.message_key.as_str(), outcome.detail.as_str()),
        ("failed", "AutoSetup.packageConfigBlocked", gtp.to_string_lossy().as_ref())
    );
    assert!(view.inventory.packages.is_empty());
    assert!(gtp.join("mine").is_dir());
    assert!(wb.config().engine.engines.is_empty());
}

#[test]
fn kept_configs_supplement_the_original_install_outcome() {
    let (_dir, mut wb) = fixture();
    for cancelled in [false, true] {
        let job = package_job(&mut wb, &archive());
        let path = job.store.analysis_config();
        let cause = if cancelled { r::ResourceError::Cancelled } else { r::ResourceError::ConfigBlocked(path.clone()) };
        let error = r::ResourceError::KeptConfigs { cause: Box::new(cause), names: vec!["gtp.cfg".into()] };
        assert!(wb.complete_resource_task(job.id, Err(error)));
        let outcome = wb.resource_snapshot().last_outcome.unwrap();
        assert_eq!(outcome.kept_configs.unwrap(), ["gtp.cfg"]);
        if cancelled {
            assert_eq!(outcome.status, "cancelled");
            assert_eq!(outcome.message_key, "AutoSetup.downloadCancelled");
            assert!(outcome.detail.is_empty());
        } else {
            assert_eq!(outcome.status, "failed");
            assert_eq!(outcome.message_key, "AutoSetup.packageConfigBlocked");
            assert_eq!(outcome.detail, path.to_string_lossy());
        }
    }
}
/// The catalog's weights on GitHub (the two b10 networks) go through a chosen accelerator and then
/// GitHub, checked against the catalog's size and SHA-256 whichever address delivers; on 仅 GitHub
/// they come from GitHub alone. Weights on katagotraining and the NVIDIA runtime keep their one
/// address whatever 下载源 says.
#[test]
fn github_weights_follow_the_download_source_and_other_downloads_keep_their_address() {
    let catalog = r::Catalog::embedded().unwrap();
    let b10 = ["b10-lightweight", "b10-balanced"];
    for model in b10 {
        assert!(catalog.model_url(&catalog.models[model]).starts_with("https://github.com/"), "{model}");
    }
    for (source, prefix) in [(DownloadSource::Custom, "https://acc.test/"), (DownloadSource::GithubOnly, "")] {
        for model in b10.into_iter().chain([catalog.default_model_id.as_str()]) {
            let (_d, mut wb) = fixture();
            choose(&mut wb, source.clone(), prefix);
            let bytes = b"fixture weight".to_vec();
            let mut job = wb
                .begin_resource_task(ResourceCommand::Download {
                    item: ResourceItem::Model { model: model.into() },
                })
                .unwrap();
            let m = job.catalog.models.get_mut(model).unwrap();
            m.size_bytes = bytes.len() as u64;
            m.sha256 = digest(&bytes);
            let url = job.catalog.model_url(&job.catalog.models[model]);
            let fetch = ByAddress(bytes, Mutex::default());
            run(&mut wb, &job, &fetch);
            let expected = if b10.contains(&model) && !prefix.is_empty() {
                // The accelerator's bytes are not the weight's: given up, then GitHub delivers.
                vec![(format!("{prefix}{url}"), None), (url, None)]
            } else {
                vec![(url, None)]
            };
            assert_eq!(*fetch.1.lock().unwrap(), expected, "{model} {source:?}");
            assert_eq!(wb.resource_snapshot().last_outcome.unwrap().status, "done", "{model} {source:?}");
        }
    }

    let (_d, mut wb) = fixture();
    choose(&mut wb, DownloadSource::Custom, "https://acc.test/");
    let source = NvidiaSource::new(b"not the NVIDIA archive".to_vec(), |_, _| {});
    install_nvidia_runtime(&mut wb, &source);
    let asked = source.asked.lock().unwrap().clone();
    assert!(asked.iter().all(|u| u.starts_with("https://developer.download.nvidia.com/")), "{asked:?}");
    assert_eq!(source.archives_asked().len(), 1, "the refused archive has no other address");
}
/// A GTP engine process this test answers: what each instance was sent, and whether it ended.
#[derive(Clone, Default)]
struct Gtp(Arc<Mutex<Vec<(InstanceId, Vec<String>, bool)>>>);
struct GtpIo(InstanceId, Gtp);
impl EngineIo for GtpIo {
    fn send(&mut self, line: &str) -> io::Result<()> {
        let mut all = self.1 .0.lock().unwrap();
        all.iter_mut().find(|p| p.0 == self.0).unwrap().1.push(line.into());
        Ok(())
    }
    fn terminate(self: Box<Self>) {
        let mut all = self.1 .0.lock().unwrap();
        all.iter_mut().find(|p| p.0 == self.0).unwrap().2 = true;
    }
}
impl Launcher for Gtp {
    fn launch(&self, id: InstanceId, _: &LaunchSpec) -> io::Result<Box<dyn EngineIo>> {
        self.0.lock().unwrap().push((id, Vec::new(), false));
        Ok(Box::new(GtpIo(id, self.clone())))
    }
}
impl Gtp {
    /// Answers what `id` was sent as KataGo 1.16.4 does, until it waits for nothing more. An
    /// analysis gets its header and goes on until the next command, which ends it with a blank line.
    fn answer(&self, wb: &mut Workbench, id: InstanceId) {
        self.answer_version(wb, id, "1.16.4");
    }
    fn answer_version(&self, wb: &mut Workbench, id: InstanceId, version: &str) {
        loop {
            let sent = std::mem::take(&mut self.0.lock().unwrap().iter_mut().find(|p| p.0 == id).unwrap().1);
            if sent.is_empty() {
                return;
            }
            for line in sent {
                wb.engine_input(id, EngineInput::Stdout(String::new()));
                let (n, command) = line.split_once(' ').unwrap();
                let reply = match command.split(' ').next().unwrap() {
                    "name" => "KataGo",
                    "version" => version,
                    "list_commands" => "name\nversion\nlist_commands\nkomi\nboardsize\nclear_board\nplay\nundo\nset_position\nkata-analyze\nkata-set-rules\nkata-get-rules\nstop",
                    "kata-get-rules" => r#"{"friendlyPassOk":true,"hasButton":false,"ko":"SIMPLE","scoring":"AREA","suicide":false,"tax":"NONE","whiteHandicapBonus":"N"}"#,
                    "kata-analyze" => {
                        wb.engine_input(id, EngineInput::Stdout(format!("={n}")));
                        continue;
                    }
                    _ => "",
                };
                wb.engine_input(id, EngineInput::Stdout(format!("={n} {reply}")));
                wb.engine_input(id, EngineInput::Stdout(String::new()));
            }
        }
    }
}

#[test]
fn a_running_relative_program_reports_its_version_for_transformers() {
    for version in ["1.16.4", "1.18.2"] {
        let d = tempfile::tempdir().unwrap();
        let gtp = Gtp::default();
        let mut wb = Workbench::new(
            Storage::in_dirs(&d.path().join("config"), &d.path().join("data")),
            None, Box::new(gtp.clone()), vec![d.path().into()],
        );
        wb.set_auto_quick_analyze(false).unwrap();
        std::fs::create_dir_all(d.path().join("local")).unwrap();
        std::fs::write(d.path().join("local/katago"), b"fixture").unwrap();
        let entry = EngineProfile {
            id: "local".into(), command: "local/katago gtp -model old.bin.gz -config gtp.cfg".into(), ..Default::default()
        };
        wb.save_engine_settings(vec![entry], EngineStartup::Default).unwrap();
        wb.start_engines();
        let id = gtp.0.lock().unwrap()[0].0;
        gtp.answer_version(&mut wb, id, version);
        let mut weight = choice_for(d.path(), "transformer.bin.gz", Some("local".into()), r::SetupScope::Weight);
        weight.model_name = Some("b11c768h12nbt3tflrs-fson-silu".into());
        if version == "1.16.4" {
            assert_eq!(refusal(wb.plan_resource_setup(weight)), "AutoSetup.transformerRequires117");
            continue;
        }
        let expected = weight.weight.to_string_lossy().into_owned();
        let id = plan(wb.plan_resource_setup(weight));
        wb.apply_resource_setup(id, false, false, None).unwrap();
        let saved = profile(&wb, "local");
        assert!(saved.command.starts_with("local/katago gtp -model "));
        assert!(saved.command.contains(&expected));
        assert!(saved.command.ends_with(" -config gtp.cfg"));
    }
}

/// Reinstalling the package the running engine uses checks the files just installed: the running
/// engine says nothing about them, and the check leaves it running in its seat. A passed check says
/// so without pointing to 使用此配置… (the package is the engine already); another package still does.
#[test]
fn reinstalling_the_package_in_use_checks_the_new_files() {
    let d = tempfile::tempdir().unwrap();
    let gtp = Gtp::default();
    let mut wb = Workbench::new(
        Storage::in_dirs(&d.path().join("config"), &d.path().join("data")),
        None,
        Box::new(gtp.clone()),
        vec![d.path().into()],
    );
    wb.set_auto_quick_analyze(false).unwrap();
    let bytes = archive();
    let job = package_job(&mut wb, &bytes);
    run(&mut wb, &job, &Fetch(bytes.clone()));
    let executable = wb.resource_snapshot().inventory.packages[0].executable.to_string_lossy().into_owned();
    #[cfg(unix)]
    let alias = d.path().join("alias");
    #[cfg(unix)] {
        std::os::unix::fs::symlink(&executable, &alias).unwrap();
        let weight = d.path().join("other.bin.gz");
        std::fs::write(&weight, b"fixture weight").unwrap();
        let choice = lizzie_core::api::LocalEngineChoice {
            executable: Some(alias.to_string_lossy().into_owned()), config: Some("gtp.cfg".into()),
            weight: Some(weight.to_string_lossy().into_owned()),
        };
        let job = wb.begin_resource_task(ResourceCommand::ChooseLocalEngine { choice }).unwrap();
        run(&mut wb, &job, &Fetch(Vec::new()));
        assert!(wb.resource_verified_version(alias.to_str().unwrap()).is_some());
    }
    // The foreground engine runs this package's program and is ready.
    let profile = EngineProfile {
        name: "Package".into(),
        command: format!("\"{executable}\" gtp"),
        ..EngineProfile::default()
    };
    wb.save_engine_settings(vec![profile], EngineStartup::Default).unwrap();
    wb.start_engines();
    let id = gtp.0.lock().unwrap()[0].0;
    gtp.answer(&mut wb, id);
    // Taken once the engine started: its first start writes the entry's 引擎类别.
    let engines = wb.config().engine.engines.clone();
    let seat = |wb: &mut Workbench| {
        let engine = wb.view(false).engine;
        let f = engine.foreground.expect("a foreground engine");
        (f.index, f.instance, f.ready, f.version, engine.secondary.is_some())
    };
    let before = seat(&mut wb);
    assert!(before.2, "the foreground engine is ready");
    let reinstall = |wb: &mut Workbench, probe: &dyn r::Probe| {
        let job = package_job(wb, &bytes);
        if wb.resource_snapshot().verifications[&executable].status == r::ValidationStatus::StartFailed {
            assert!(job.active_executable.is_none(), "old process cannot verify new files");
        } else {
            assert_eq!(job.active_executable, Some((executable.clone(), "1.16.4".into())));
        }
        let result = run_resource_job(&job, &Fetch(bytes.clone()), probe, |_, _, _| {});
        assert!(wb.complete_resource_task(job.id, result));
        gtp.answer(wb, id);
        wb.resource_snapshot()
    };
    let unchanged = |wb: &mut Workbench| {
        assert_eq!(seat(wb), before, "the same instance keeps the foreground seat, ready");
        let launched = gtp.0.lock().unwrap();
        assert_eq!((launched.len(), launched[0].2), (1, false), "nothing started or ended");
        assert_eq!(wb.config().engine.engines, engines);
    };
    // The new files do not start: the failure shows, though the old process runs on.
    let view = reinstall(&mut wb, &NoStart);
    let outcome = view.last_outcome.unwrap();
    assert_eq!((outcome.status.as_str(), outcome.message_key.as_str()), ("failed", "AutoSetup.packageInstalledCheckFailed"));
    assert_eq!(view.verifications[&executable].status, r::ValidationStatus::StartFailed);
    assert!(wb.resource_verified_version(&executable).is_none());
    #[cfg(unix)]
    assert!(wb.resource_verified_version(alias.to_str().unwrap()).is_none());
    unchanged(&mut wb);
    // They start: the version is theirs, not the running engine's.
    let view = reinstall(&mut wb, &Probe);
    assert_eq!(view.last_outcome.unwrap().message_key, "AutoSetup.packageInUseInstalledChecked");
    let checked = view.verifications[&executable].clone();
    assert_eq!((checked.status, checked.version.as_deref()), (r::ValidationStatus::Valid, Some("1.18.2")));
    unchanged(&mut wb);
    let other = package_job_for(&mut wb, "linux-opencl", &bytes);
    run(&mut wb, &other, &Fetch(bytes.clone()));
    gtp.answer(&mut wb, id);
    assert_eq!(wb.resource_snapshot().last_outcome.unwrap().message_key, "AutoSetup.packageInstalledChecked");
    unchanged(&mut wb);
}
/// A CUDA KataGo that starts; its benchmark (the CUDA probe) passes or not, and the arguments of
/// every benchmark it was asked to run are kept.
#[derive(Default)]
struct Cuda {
    probe_passes: bool,
    benchmarks: Mutex<Vec<Vec<String>>>,
}
impl r::Probe for Cuda {
    fn run(&self, program: &str, args: &[String], timeout: Duration) -> io::Result<r::ProbeOutput> {
        if args.first().is_some_and(|a| a == "benchmark") {
            self.benchmarks.lock().unwrap().push(args.to_vec());
            return Ok(r::ProbeOutput {
                exit_code: Some(if self.probe_passes { 0 } else { 1 }),
                stdout: if self.probe_passes {
                    "numSearchThreads = 1: 6 / 6 positions, visits/s = 74.25 nnEvals/s = 63.50 nnBatches/s = 40.00 avgBatchSize = 1.59".into()
                } else {
                    "CUDA Error: no kernel image is available for execution on the device".into()
                },
                ..Default::default()
            });
        }
        Probe.run(program, args, timeout)
    }
    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> {
        Probe.read_file(path)
    }
    fn list_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        Probe.list_dir(path)
    }
    fn env_var(&self, key: &str) -> Option<String> {
        Probe.env_var(key)
    }
}
/// The recommended weight's download, its catalog entry describing `bytes`.
fn model_job(wb: &mut Workbench, bytes: &[u8]) -> ResourceJob {
    let model = r::Catalog::embedded().unwrap().default_model_id;
    let mut job = wb
        .begin_resource_task(ResourceCommand::Download { item: ResourceItem::Model { model: model.clone() } })
        .unwrap();
    let m = job.catalog.models.get_mut(&model).unwrap();
    m.size_bytes = bytes.len() as u64;
    m.sha256 = digest(bytes);
    job
}
/// The CUDA package's download on a computer whose driver needs the CUDA probe to be trusted.
fn cuda_package_job(wb: &mut Workbench, bytes: &[u8]) -> ResourceJob {
    let mut job = package_job_for(wb, "linux-nvidia-cu128", bytes);
    job.machine = Some(r::MachineFacts {
        os: "linux".into(),
        arch: "x86_64".into(),
        cuda_compatibility: r::CudaCompatibility::ProbeRequired,
        ..Default::default()
    });
    job
}
#[test]
fn a_first_model_option_counts_for_caro_exclusion() {
    use lizzie_core::engine::dialect::{CategoryChoice, CategorySource, EngineCategory};
    let (d, mut wb) = fixture();
    let path = d.path().join("caro.bin.gz");
    weight_file(&path, B18);
    for option in ["-model ", "--weights="] {
        let caro = EngineProfile {
            id: "caro".into(), command: format!(r#"board-engine {option}"{}""#, path.display()),
            category: Some(CategoryChoice { category: EngineCategory::Caro, source: CategorySource::User }),
            ..Default::default()
        };
        wb.save_engine_settings(vec![caro], EngineStartup::Empty).unwrap();
        assert!(wb.gomoku_weight(&path), "missed {option}");
        assert!(wb.resource_snapshot().gomoku_weights.contains(&path.to_string_lossy().into_owned()));
        let mut setup = choice(d.path(), None);
        setup.weight = path.clone();
        assert_eq!(refusal(wb.plan_resource_setup(setup)), "AutoSetup.setupInvalid");
    }
}

#[test]
fn a_relative_installed_program_uses_its_receipt_for_weight_replacement() {
    check_installed_weight_receipt(None);
}

fn check_installed_weight_receipt(path_alias: Option<&Path>) {
    let (d, mut wb) = fixture();
    let bytes = archive();
    let job = package_job(&mut wb, &bytes);
    run(&mut wb, &job, &Fetch(bytes));
    let package = wb.resource_snapshot().inventory.packages.remove(0);
    assert_eq!(package.receipt.asset_id, "linux-cpu");
    #[cfg(unix)]
    if let Some(link) = path_alias {
        std::os::unix::fs::symlink(&package.executable, link).unwrap();
    }
    let program = match path_alias {
        Some(link) => Path::new(link.file_name().unwrap()),
        None => package.executable.strip_prefix(d.path()).unwrap(),
    };
    let command = format!(r#""{}" gtp -model old.bin.gz -config gtp.cfg"#, program.display());
    let entry = EngineProfile { id: "pkg".into(), command: command.clone(), ..Default::default() };
    wb.save_engine_settings(vec![entry], EngineStartup::Empty).unwrap();
    let file = d.path().join("custom.onnx");
    std::fs::write(&file, b"custom model").unwrap();
    let import = wb.begin_resource_task(ResourceCommand::ImportWeight { path: Some(file.to_string_lossy().into_owned()) }).unwrap();
    run(&mut wb, &import, &Fetch(Vec::new()));
    let view = wb.resource_snapshot();
    assert!(view.non_onnx_programs.contains(&view.setup_targets[0].executable));
    let weight = choice_for(d.path(), "go.onnx", Some("pkg".into()), r::SetupScope::Weight);
    assert_eq!(refusal(wb.plan_resource_setup(weight)), "AutoSetup.setupInvalid");
    let compatible = choice_for(d.path(), "go.bin.gz", Some("pkg".into()), r::SetupScope::Weight);
    let id = plan(wb.plan_resource_setup(compatible));
    assert_eq!(profile(&wb, "pkg").command, command);
    assert!(matches!(wb.apply_resource_setup(id, false, false, None).unwrap(), ResourceResult::Done));
    assert!(profile(&wb, "pkg").command.starts_with(&format!(r#""{}" gtp -model "#, program.display())));
}

#[test]
fn guide_checks_the_recommended_weight_instead_of_the_foreground_model() {
    let (d, mut wb) = fixture();
    let previous = d.path().join("old.bin.gz");
    let selected = d.path().join("recommended.bin.gz");
    weight_file(&previous, B18);
    weight_file(&selected, B18);
    let package = archive();
    let cuda = Cuda { probe_passes: false, ..Default::default() };
    let mut job = cuda_package_job(&mut wb, &package);
    job.current_weight = Some(previous.to_string_lossy().into_owned());
    let ResourceCommand::Download { item: ResourceItem::Package { weight, .. } } = &mut job.operation else { unreachable!() };
    *weight = Some(selected.to_string_lossy().into_owned());
    assert!(wb.complete_resource_task(job.id, run_resource_job(&job, &Fetch(package), &cuda, |_, _, _| {})));
    let probes = cuda.benchmarks.lock().unwrap();
    assert!(probes[0].windows(2).any(|a| a[0] == "-model" && a[1] == selected.to_string_lossy()));
    assert_eq!(wb.resource_snapshot().last_outcome.unwrap().status, "failed");
}

/// 引擎's 下载推荐的引擎和权重 on a computer whose driver needs the CUDA probe, with no weight yet.
/// Package first, its check as it is installed has no weight to probe with, and the install ends
/// failed: the guide's chain stopped there. Weight first (the chain's order), the same check runs
/// the probe on that weight and passes; a probe that fails on it still fails the install's check.
#[test]
fn a_cuda_package_that_needs_the_probe_is_checked_with_the_weight_downloaded_before_it() {
    let package = archive();
    let weight = b"fixture weight".to_vec();
    // Package first, no weight: no probe could run, the check failed.
    let (_d, mut wb) = fixture();
    let cuda = Cuda { probe_passes: true, ..Default::default() };
    let job = cuda_package_job(&mut wb, &package);
    assert!(wb.complete_resource_task(job.id, run_resource_job(&job, &Fetch(package.clone()), &cuda, |_, _, _| {})));
    let view = wb.resource_snapshot();
    let outcome = view.last_outcome.unwrap();
    // The message says the check failed; why (here the core's own wording) is in the log only.
    assert_eq!(
        (outcome.status.as_str(), outcome.message_key.as_str(), outcome.detail.as_str()),
        ("failed", "AutoSetup.packageInstalledCheckFailed", "")
    );
    let said = format!("resource task {} failed: AutoSetup.packageInstalledCheckFailed CUDA probe requires a weight", job.id);
    let logs = wb.take_logs();
    assert!(logs.iter().any(|l| l.warn && l.text == said), "{:?}", logs.iter().map(|l| &l.text).collect::<Vec<_>>());
    assert_eq!(view.cuda_probe.unwrap().detail, "CUDA probe requires a weight");
    assert!(cuda.benchmarks.lock().unwrap().is_empty());
    // Weight first, then the package: its check probes with that weight and passes.
    for passes in [true, false] {
        let (_d, mut wb) = fixture();
        let job = model_job(&mut wb, &weight);
        run(&mut wb, &job, &Fetch(weight.clone()));
        assert_eq!(wb.resource_snapshot().last_outcome.unwrap().status, "done", "the weight is installed");
        let weights = wb.resource_snapshot().inventory.weights;
        assert_eq!(weights.len(), 1, "the only weight is the one downloaded");
        let path = weights[0].path.to_string_lossy().into_owned();
        let gomo = EngineProfile {
            id: "gomoku".into(), command: "KataGomo gtp -model renju.onnx".into(),
            is_default: true, ..Default::default()
        };
        wb.save_engine_settings(vec![gomo], EngineStartup::Empty).unwrap();
        let before = wb.config().engine.engines.clone();
        let cuda = Cuda { probe_passes: passes, ..Default::default() };
        let job = cuda_package_job(&mut wb, &package);
        assert!(wb.complete_resource_task(job.id, run_resource_job(&job, &Fetch(package.clone()), &cuda, |_, _, _| {})));
        let probes = cuda.benchmarks.lock().unwrap().clone();
        assert_eq!(probes.len(), 1, "one CUDA probe");
        assert!(probes[0].windows(2).any(|a| a[0] == "-model" && a[1] == path), "probed with the downloaded weight: {probes:?}");
        let view = wb.resource_snapshot();
        let outcome = view.last_outcome.unwrap();
        let executable = view.inventory.packages[0].executable.to_string_lossy().into_owned();
        assert_eq!(view.verification_executable.as_deref(), Some(executable.as_str()));
        if passes {
            assert_eq!((outcome.status.as_str(), outcome.message_key.as_str()), ("done", "AutoSetup.packageInstalledChecked"));
            assert_eq!(view.verification.unwrap().status, r::ValidationStatus::Valid);
            assert!(view.cuda_probe.unwrap().passed);
        } else {
            // A real failure stays one: nothing is retried and no engine is added.
            assert_eq!(
                (outcome.status.as_str(), outcome.message_key.as_str(), outcome.detail.as_str()),
                ("failed", "AutoSetup.packageInstalledCheckFailed", "")
            );
            assert!(!view.cuda_probe.unwrap().passed);
        }
        assert_eq!(wb.config().engine.engines, before);
    }
}

#[test]
fn updating_a_preload_retires_the_previous_model_before_switching() {
    let d = tempfile::tempdir().unwrap();
    let gtp = Gtp::default();
    let mut wb = Workbench::new(
        Storage::in_dirs(&d.path().join("config"), &d.path().join("data")),
        None,
        Box::new(gtp.clone()),
        vec![d.path().into()],
    );
    wb.set_auto_quick_analyze(false).unwrap();
    let first = EngineProfile { id: "first".into(), command: "katago gtp -model first.bin.gz".into(), is_default: true, ..Default::default() };
    let other = EngineProfile { id: "other".into(), command: "katago gtp -model old.bin.gz -config gtp.cfg".into(), preload: true, ..Default::default() };
    wb.save_engine_settings(vec![first, other], EngineStartup::Default).unwrap();
    wb.start_engines();
    let old = gtp.0.lock().unwrap()[1].0;
    gtp.answer(&mut wb, old);
    let id = plan(wb.plan_resource_setup(choice(d.path(), Some("other".into()))));
    wb.apply_resource_setup(id, false, true, None).unwrap();
    let runs = gtp.0.lock().unwrap();
    assert!(runs[1].2, "old model is still running");
    assert_ne!(runs.last().unwrap().0, old);
    assert!(profile(&wb, "first").is_default);
}

#[test]
fn secondary_switch_does_not_reuse_an_updated_preload() {
    let d = tempfile::tempdir().unwrap();
    let gtp = Gtp::default();
    let mut wb = Workbench::new(
        Storage::in_dirs(&d.path().join("config"), &d.path().join("data")),
        None,
        Box::new(gtp.clone()),
        vec![d.path().into()],
    );
    wb.set_auto_quick_analyze(false).unwrap();
    let first = EngineProfile { id: "first".into(), command: "katago gtp -model first.bin.gz".into(), is_default: true, ..Default::default() };
    let other = EngineProfile { id: "other".into(), command: "katago gtp -model old.bin.gz -config gtp.cfg".into(), preload: true, ..Default::default() };
    wb.save_engine_settings(vec![first, other], EngineStartup::Default).unwrap();
    wb.start_engines();
    let old = gtp.0.lock().unwrap()[1].0;
    gtp.answer(&mut wb, old);
    let id = plan(wb.plan_resource_setup(choice(d.path(), Some("other".into()))));
    wb.apply_resource_setup(id, false, false, None).unwrap();
    use lizzie_core::layout::{Format, LayoutId};
    wb.apply_layout(LayoutId::BuiltIn(Format::DoubleEngine)).unwrap();
    assert!(wb.switch_secondary_engine(1).unwrap());
    let runs = gtp.0.lock().unwrap();
    assert!(runs[1].2, "old model is still running");
    assert_ne!(runs.last().unwrap().0, old);
    assert!(profile(&wb, "first").is_default);
}

#[test]
fn onnx_is_checked_against_the_selected_build_before_verify_and_setup() {
    let (d, mut wb) = fixture();
    let mut choice = choice_for(d.path(), "go.ONNX", None, r::SetupScope::Engine);
    for asset in ["windows-nvidia", "linux-nvidia-cu128", "windows-cpu", "windows-opencl", "windows-rocm-gfx110x", "macos-arm64"] {
        choice.asset_id = asset.into();
        let target = lizzie_core::api::ResourceEngineChoice {
            asset_id: asset.into(), executable: choice.executable.to_string_lossy().into_owned(),
            config: "gtp.cfg".into(), backend: None, update_profile_id: None,
        };
        let weight = Some(choice.weight.to_string_lossy().into_owned());
        assert!(wb.begin_resource_task(ResourceCommand::Verify { target, weight }).is_err(), "{asset}");
        assert_eq!(refusal(wb.plan_resource_setup(choice.clone())), "AutoSetup.setupInvalid", "{asset}");
    }
    for asset in ["windows-tensorrt", "windows-directml", "windows-openvino", "local"] {
        choice.asset_id = asset.into();
        plan(wb.plan_resource_setup(choice.clone()));
    }
    choice.asset_id = "windows-tensorrt".into();
    choice.engine_version = Some("1.17.1".into());
    assert_eq!(refusal(wb.plan_resource_setup(choice)), "AutoSetup.setupInvalid");
}

#[test]
fn replacing_only_the_model_keeps_the_programs_format_restrictions() {
    let (d, mut wb) = fixture();
    let mut cuda = choice_for(d.path(), "go.bin.gz", None, r::SetupScope::Engine);
    cuda.asset_id = "windows-nvidia".into();
    let id = plan(wb.plan_resource_setup(cuda));
    wb.apply_resource_setup(id, false, false, None).unwrap();
    let target = wb.resource_snapshot().setup_targets.remove(0);
    let mut change = choice_for(d.path(), "go.onnx", Some(target.profile_id), r::SetupScope::Weight);
    change.asset_id = "windows-tensorrt".into();
    change.executable = d.path().join("other/katago");
    assert_eq!(refusal(wb.plan_resource_setup(change.clone())), "AutoSetup.setupInvalid");
    let choice = lizzie_core::api::LocalEngineChoice {
        executable: Some(target.executable.clone()), config: Some("gtp.cfg".into()),
        weight: Some(change.weight.to_string_lossy().into_owned()),
    };
    assert!(wb.begin_resource_task(ResourceCommand::ChooseLocalEngine { choice }).is_err());
    let import = wb.begin_resource_task(ResourceCommand::ImportWeight {
        path: Some(change.weight.to_string_lossy().into_owned()),
    }).unwrap();
    run(&mut wb, &import, &Fetch(Vec::new()));
    let view = wb.resource_snapshot();
    assert!(view.non_onnx_programs.contains(&target.executable));
    assert_eq!(view.onnx_weights, [view.inventory.weights[0].path.to_string_lossy()]);
    change.weight = d.path().join("regular.txt.gz");
    std::fs::write(&change.weight, b"fixture").unwrap();
    plan(wb.plan_resource_setup(change));
}

#[test]
fn applying_a_plan_rechecks_the_actual_model_file() {
    let (d, mut wb) = fixture();
    let path = d.path().join("renju.bin.gz");
    weight_file(&path, B18);
    let command = format!(r#"KataGomo gtp -model "{}""#, path.display());
    wb.save_engine_settings(vec![EngineProfile { id: "gomo".into(), command, ..Default::default() }], EngineStartup::Empty).unwrap();
    let choice = choice_for(d.path(), "model.bin.gz", None, r::SetupScope::Engine);
    let selected = choice.weight.clone();
    let id = plan(wb.plan_resource_setup(choice));
    std::fs::rename(&selected, d.path().join("previous.bin.gz")).unwrap();
    std::fs::hard_link(&path, &selected).unwrap();
    assert_eq!(refusal(wb.apply_resource_setup(id, false, false, None).unwrap()), "AutoSetup.planStale");
    assert!(wb.resource_snapshot().setup_targets.is_empty());
}

#[cfg(unix)]
#[test]
fn gomoku_weight_with_nested_link() {
    let (d, mut wb) = fixture();
    let root = d.path().canonicalize().unwrap();
    let actual = root.join("other/model.bin.gz");
    let different = root.join("model.bin.gz");
    std::fs::create_dir_all(root.join("other/sub")).unwrap();
    std::os::unix::fs::symlink(root.join("other"), root.join("link")).unwrap();
    weight_file(&actual, B18);
    weight_file(&different, B18);
    let command = format!(r#"KataGomo gtp -model "{}/link/sub/../model.bin.gz""#, root.display());
    let gomo = EngineProfile { id: "gomo".into(), command: command.clone(), ..Default::default() };
    wb.save_engine_settings(vec![gomo], EngineStartup::Empty).unwrap();
    assert!(wb.gomoku_weight(&actual));
    assert!(!wb.gomoku_weight(&different));
    assert_eq!(wb.config().engine.engines[0].command, command);
}

#[cfg(unix)]
#[test]
fn gomoku_weight_follows_the_directory_link_before_its_parent() {
    let (d, mut wb) = fixture();
    let root = d.path().canonicalize().unwrap();
    let actual = root.join("other/model.bin.gz");
    let different = root.join("model.bin.gz");
    std::fs::create_dir_all(root.join("other/sub")).unwrap();
    std::os::unix::fs::symlink(root.join("other/sub"), root.join("link")).unwrap();
    weight_file(&actual, B18);
    weight_file(&different, B18);
    let command = format!(r#"KataGomo gtp -model "{}/link/../model.bin.gz""#, root.display());
    let gomo = EngineProfile { id: "gomo".into(), command: command.clone(), ..Default::default() };
    wb.save_engine_settings(vec![gomo], EngineStartup::Empty).unwrap();
    assert!(wb.gomoku_weight(&actual));
    assert!(!wb.gomoku_weight(&different));
    assert_eq!(wb.config().engine.engines[0].command, command);
}

#[test]
fn cuda_probe_uses_only_compatible_models() {
    let (d, mut wb) = fixture();
    let model = d.path().join("custom.onnx");
    std::fs::write(&model, b"custom Go model").unwrap();
    let go = EngineProfile { id: "go".into(), command: format!(r#"katago gtp -model "{}""#, model.display()), ..Default::default() };
    let gomo = EngineProfile { id: "gomoku".into(), command: "KataGomo gtp -model renju.onnx".into(), is_default: true, ..Default::default() };
    wb.save_engine_settings(vec![go, gomo], EngineStartup::Empty).unwrap();
    let package = archive();
    let cuda = Cuda { probe_passes: true, ..Default::default() };
    let job = cuda_package_job(&mut wb, &package);
    assert!(wb.complete_resource_task(job.id, run_resource_job(&job, &Fetch(package.clone()), &cuda, |_, _, _| {})));
    assert!(cuda.benchmarks.lock().unwrap().is_empty(), "ONNX passed to CUDA");
    assert_eq!(wb.resource_snapshot().cuda_probe.unwrap().detail, "CUDA probe requires a weight");
    let weight = b"fixture weight".to_vec();
    let download = model_job(&mut wb, &weight);
    run(&mut wb, &download, &Fetch(weight));
    let path = wb.resource_snapshot().inventory.weights[0].path.clone();
    let job = cuda_package_job(&mut wb, &package);
    assert!(wb.complete_resource_task(job.id, run_resource_job(&job, &Fetch(package), &cuda, |_, _, _| {})));
    let probes = cuda.benchmarks.lock().unwrap();
    assert!(probes[0].windows(2).any(|a| a[0] == "-model" && a[1] == path.to_string_lossy()));
}

#[test]
fn checking_another_model_on_active_cuda_runs_the_required_probe() {
    let (_d, mut wb) = fixture();
    let target = lizzie_core::api::ResourceEngineChoice {
        asset_id: "windows-nvidia".into(), executable: "katago.exe".into(), config: "gtp.cfg".into(),
        backend: None, update_profile_id: Some("other".into()),
    };
    let mut job = wb.begin_resource_task(ResourceCommand::Verify { target, weight: Some("other.bin.gz".into()) }).unwrap();
    job.machine = Some(r::MachineFacts { os: "windows".into(), arch: "x86_64".into(),
        cuda_compatibility: r::CudaCompatibility::ProbeRequired, ..Default::default() });
    job.active_executable = Some(("katago.exe".into(), "1.18.2".into()));
    let cuda = Cuda { probe_passes: false, ..Default::default() };
    assert!(wb.complete_resource_task(job.id, run_resource_job(&job, &Fetch(Vec::new()), &cuda, |_, _, _| {})));
    assert_eq!(wb.resource_snapshot().last_outcome.unwrap().status, "failed");
    let probes = cuda.benchmarks.lock().unwrap();
    assert!(probes[0].windows(2).any(|a| a[0] == "-model" && a[1] == "other.bin.gz"));
}

#[test]
fn local_choice_rechecks_installed_cuda_for_the_selected_weight() {
    for active in [false, true] {
        let (d, mut wb) = fixture();
        let package = archive();
        let job = cuda_package_job(&mut wb, &package);
        let cuda = Cuda::default();
        assert!(wb.complete_resource_task(job.id, run_resource_job(&job, &Fetch(package), &cuda, |_, _, _| {})));
        let executable = wb.resource_snapshot().inventory.packages[0].executable.to_string_lossy().into_owned();
        let weight = d.path().join("other.bin.gz");
        std::fs::write(&weight, b"fixture weight").unwrap();
        let choice = lizzie_core::api::LocalEngineChoice {
            executable: Some(executable.clone()), config: Some("gtp.cfg".into()), weight: Some(weight.to_string_lossy().into_owned()),
        };
        let mut check = wb.begin_resource_task(ResourceCommand::ChooseLocalEngine { choice }).unwrap();
        check.machine = job.machine;
        if active { check.active_executable = Some((executable.clone(), "1.18.2".into())); }
        let cuda = Cuda { probe_passes: false, ..Default::default() };
        assert!(wb.complete_resource_task(check.id, run_resource_job(&check, &Fetch(Vec::new()), &cuda, |_, _, _| {})));
        assert_eq!(wb.resource_snapshot().last_outcome.unwrap().status, "failed");
        assert!(cuda.benchmarks.lock().unwrap().iter().any(|args| args.windows(2).any(|w| w[0] == "-model" && w[1] == weight.to_string_lossy())));

        assert!(wb.resource_snapshot().cuda_probe.is_some_and(|probe| !probe.passed));
        let new_model = d.path().join("another.bin.gz");
        weight_file(&new_model, B18);
        let import = wb.begin_resource_task(ResourceCommand::ImportWeight {
            path: Some(new_model.to_string_lossy().into_owned()),
        }).unwrap();
        run(&mut wb, &import, &Fetch(Vec::new()));
        let view = wb.resource_snapshot();
        assert_eq!(view.last_outcome.unwrap().status, "done");
        assert_eq!(view.verification_executable.as_deref(), Some(executable.as_str()));
        assert!(view.cuda_probe.is_some_and(|probe| !probe.passed), "weight import lost retry eligibility");
        let inspect = wb.begin_resource_task(ResourceCommand::Inspect { refresh: false }).unwrap();
        run(&mut wb, &inspect, &Fetch(Vec::new()));
        assert!(wb.resource_snapshot().cuda_probe.is_some_and(|probe| !probe.passed));
        let target = lizzie_core::api::ResourceEngineChoice {
            asset_id: "local".into(), executable: "other-engine".into(), config: "gtp.cfg".into(),
            backend: None, update_profile_id: None,
        };
        let other = wb.begin_resource_task(ResourceCommand::Verify { target, weight: None }).unwrap();
        run(&mut wb, &other, &Fetch(Vec::new()));
        let view = wb.resource_snapshot();
        assert_eq!(view.verification_executable.as_deref(), Some("other-engine"));
        assert_eq!(view.retryable_cuda, [executable]);
    }
}

#[test]
fn cannot_apply_and_report_switch_to_secondary_as_done() {
    let d = tempfile::tempdir().unwrap();
    let mut wb = Workbench::new(Storage::in_dirs(&d.path().join("config"), &d.path().join("data")), None, Box::new(Gtp::default()), vec![d.path().into()]);
    let (_first, second) = targets(d.path(), &mut wb);
    wb.apply_layout(lizzie_core::layout::LayoutId::BuiltIn(lizzie_core::layout::Format::DoubleEngine)).unwrap();
    let index=wb.config().engine.index_of(&second).unwrap();
    assert!(wb.switch_secondary_engine(index as u32).unwrap());
    assert!(wb.view(false).engine.secondary.is_some());
    let before = wb.config().engine.engines.clone();
    let result=wb.plan_resource_setup(choice(d.path(),Some(second)));
    let id=plan(result);
    assert_eq!(refusal(wb.apply_resource_setup(id, false, true, None).unwrap()), "EngineManager.sameEngineHint");
    assert_eq!(wb.config().engine.engines, before);
    assert!(matches!(wb.apply_resource_setup(id, false, false, None).unwrap(), ResourceResult::Done));
}

#[test]
fn replacing_a_weight_preserves_other_launch_files() {
    for (option, file) in [("-config", "gtp.cfg"), ("-human-model", "human.bin.gz"), ("--human-model", "human.bin.gz")] {
        check_weight_root_change(option, file);
    }
}

fn check_weight_root_change(option: &str, file: &str) {
    let d = tempfile::tempdir().unwrap();
    let roots = vec![d.path().join("first"), d.path().join("second")];
    for root in &roots {
        std::fs::create_dir_all(root).unwrap();
        std::fs::write(root.join(file), root.to_string_lossy().as_bytes()).unwrap();
    }
    std::fs::write(roots[1].join("old.bin.gz"), b"original").unwrap();
    let exe = d.path().join("katago-alt");
    std::fs::write(&exe, b"engine").unwrap();
    let mut wb = Workbench::new(Storage::in_dirs(&d.path().join("config"), &d.path().join("data")), None, Box::new(NoLaunch), roots.clone());
    let entry = EngineProfile { id: "go".into(), command: format!("\"{}\" gtp -model old.bin.gz {option} {file}", exe.display()), ..Default::default() };
    wb.save_engine_settings(vec![entry], EngineStartup::Empty).unwrap();
    let original = lizzie_core::engine::gtp::prepare_launch(&wb.config().engine.engines[0].command, &roots).unwrap();
    assert_eq!(original.working_dir, Some(roots[1].clone()));
    let weight = choice_for(d.path(), "new.bin.gz", Some("go".into()), r::SetupScope::Weight);
    assert_eq!(refusal(wb.plan_resource_setup(weight)), "AutoSetup.setupInvalid");
}

#[cfg(unix)]
#[test]
fn retargeting_a_program_after_weight_preview_invalidates_the_plan() {
    let dir = tempfile::tempdir().unwrap();
    let link = dir.path().join("katago-selected");
    check_changed_program(&link, &format!("\"{}\"", link.display()));
}

#[cfg(unix)]
#[test]
fn changing_a_path_program_invalidates_the_weight_preview() {
    // Set PATH only for this test's child, never for other tests in the same process.
    const CHILD: &str = "LIZZIE_TEST_WEIGHT_PATH";
    if std::env::var_os(CHILD).is_none() {
        let bin = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "changing_a_path_program_invalidates_the_weight_preview"])
            .env(CHILD, bin.path())
            .env("PATH", bin.path())
            .status().unwrap();
        assert!(status.success());
        return;
    }
    let link = std::path::PathBuf::from(std::env::var_os(CHILD).unwrap()).join("katago-selected");
    check_changed_program(&link, "katago-selected");
    check_installed_weight_receipt(Some(&link.with_file_name("katago-installed")));
}

#[cfg(unix)]
fn check_changed_program(link: &Path, command: &str) {
    use std::os::unix::fs::PermissionsExt;
    let (d, mut wb) = fixture();
    let first = d.path().join("first");
    let second = d.path().join("second");
    std::fs::write(&first, b"first").unwrap();
    std::fs::write(&second, b"second").unwrap();
    for path in [&first, &second] {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::os::unix::fs::symlink(&first, link).unwrap();
    let entry = EngineProfile { id: "go".into(), command: format!("{command} gtp -model old.bin.gz"), ..Default::default() };
    wb.save_engine_settings(vec![entry], EngineStartup::Empty).unwrap();
    let before = wb.config().engine.engines.clone();
    let weight = choice_for(d.path(), "new.bin.gz", Some("go".into()), r::SetupScope::Weight);
    let id = plan(wb.plan_resource_setup(weight));
    std::fs::remove_file(link).unwrap();
    std::os::unix::fs::symlink(&second, link).unwrap();
    assert_eq!(refusal(wb.apply_resource_setup(id, false, false, None).unwrap()), "AutoSetup.planStale");
    assert_eq!(wb.config().engine.engines, before);
    let retry = choice_for(d.path(), "new.bin.gz", Some("go".into()), r::SetupScope::Weight);
    let id = plan(wb.plan_resource_setup(retry));
    assert!(matches!(wb.apply_resource_setup(id, false, false, None).unwrap(), ResourceResult::Done));
}

#[test]
fn replacing_a_weight_keeps_the_resolved_program() {
    let d = tempfile::tempdir().unwrap();
    let roots = vec![d.path().join("first"), d.path().join("second")];
    for root in &roots {
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/katago"), b"fixture").unwrap();
    }
    std::fs::write(roots[1].join("old.bin.gz"), b"original").unwrap();
    let mut wb = Workbench::new(Storage::in_dirs(&d.path().join("config"), &d.path().join("data")), None, Box::new(NoLaunch), roots.clone());
    let entry = EngineProfile { id: "go".into(), command: "bin/katago gtp -model old.bin.gz".into(), ..Default::default() };
    wb.save_engine_settings(vec![entry], EngineStartup::Empty).unwrap();
    let original = wb.resource_snapshot().setup_targets[0].executable.clone();
    assert_eq!(Path::new(&original), roots[1].join("bin/katago"));
    let weight = choice_for(d.path(), "new.bin.gz", Some("go".into()), r::SetupScope::Weight);
    let before = wb.config().engine.engines.clone();
    assert_eq!(refusal(wb.plan_resource_setup(weight)), "AutoSetup.setupInvalid");
    assert_eq!(wb.config().engine.engines, before);

    std::fs::remove_file(roots[0].join("bin/katago")).unwrap();
    let compatible = choice_for(d.path(), "new.bin.gz", Some("go".into()), r::SetupScope::Weight);
    let id = plan(wb.plan_resource_setup(compatible));
    assert!(matches!(wb.apply_resource_setup(id, false, false, None).unwrap(), ResourceResult::Done));
    let launch = lizzie_core::engine::gtp::prepare_launch(&profile(&wb, "go").command, &roots).unwrap();
    assert_eq!(launch.program, original);
}

#[test]
fn package_check_observes_gomoku_assignment_during_download() {
    let (d, mut wb) = fixture();
    let weight = b"fixture weight".to_vec();
    let job = model_job(&mut wb, &weight);
    run(&mut wb, &job, &Fetch(weight));
    let path = wb.resource_snapshot().inventory.weights[0].path.clone();
    let alias = d.path().join("assigned.bin.gz");
    std::fs::hard_link(&path, &alias).unwrap();
    let package = archive();
    let cuda = Cuda { probe_passes: true, ..Default::default() };
    let job = cuda_package_job(&mut wb, &package);
    let gomo = EngineProfile {
        id: "gomoku".into(), command: format!(r#"KataGomo gtp -model "{}""#, alias.display()),
        ..Default::default()
    };
    wb.save_engine_settings(vec![gomo], EngineStartup::Empty).unwrap();
    assert!(wb.gomoku_weight(&path));
    assert!(wb.resource_snapshot().gomoku_weights.contains(&path.to_string_lossy().into_owned()));
    assert!(wb.complete_resource_task(job.id, run_resource_job(&job, &Fetch(package), &cuda, |_, _, _| {})));
    assert!(cuda.benchmarks.lock().unwrap().is_empty(), "ran CUDA benchmark on excluded weight");
}

#[test]
fn package_check_skips_a_catalog_weight_used_by_gomoku() {
    let (d, mut wb) = fixture();
    let weight = b"fixture weight".to_vec();
    let job = model_job(&mut wb, &weight);
    run(&mut wb, &job, &Fetch(weight));
    let path = wb.resource_snapshot().inventory.weights[0].path.clone();
    let alias = d.path().join("assigned.bin.gz");
    std::fs::hard_link(&path, &alias).unwrap();
    let gomo = EngineProfile {
        id: "gomoku".into(), command: format!(r#"KataGomo gtp -model "{}""#, alias.display()),
        ..Default::default()
    };
    wb.save_engine_settings(vec![gomo], EngineStartup::Empty).unwrap();
    assert!(wb.gomoku_weight(&path));
    assert!(wb.resource_snapshot().gomoku_weights.contains(&path.to_string_lossy().into_owned()));
    let package = archive();
    let cuda = Cuda { probe_passes: true, ..Default::default() };
    let job = cuda_package_job(&mut wb, &package);
    assert!(wb.complete_resource_task(job.id, run_resource_job(&job, &Fetch(package), &cuda, |_, _, _| {})));
    assert!(cuda.benchmarks.lock().unwrap().is_empty(), "ran CUDA benchmark on excluded weight");
}

#[test]
fn cuda_package_check_accepts_an_imported_go_weight_without_a_catalog_id() {
    let (d, mut wb) = fixture();
    let model = d.path().join("custom.bin.gz");
    std::fs::write(&model, b"custom Go model").unwrap();
    let import = wb.begin_resource_task(ResourceCommand::ImportWeight {
        path: Some(model.to_string_lossy().into_owned()),
    }).unwrap();
    run(&mut wb, &import, &Fetch(Vec::new()));
    let weight = wb.resource_snapshot().inventory.weights.remove(0);
    assert!(weight.catalog_model_id.is_none());
    let package = archive();
    let cuda = Cuda { probe_passes: true, ..Default::default() };
    let job = cuda_package_job(&mut wb, &package);
    assert!(wb.complete_resource_task(job.id, run_resource_job(&job, &Fetch(package), &cuda, |_, _, _| {})));
    let probes = cuda.benchmarks.lock().unwrap();
    assert!(probes.iter().any(|p| p.windows(2).any(|a| a[0] == "-model" && a[1] == weight.path.to_string_lossy())), "missing custom weight probe");
}

#[test]
fn cuda_probe_with_gomoku_as_default_uses_a_local_go_weight() {
    let (d, mut wb) = fixture();
    let model = d.path().join("custom.bin.gz");
    std::fs::write(&model, b"custom Go model").unwrap();
    let go = EngineProfile { id: "go".into(), command: format!(r#"katago gtp -model "{}""#, model.display()), ..Default::default() };
    let gomo = EngineProfile { id: "gomoku".into(), command: "KataGomo gtp -model renju.onnx".into(), is_default: true, ..Default::default() };
    wb.save_engine_settings(vec![go, gomo], EngineStartup::Empty).unwrap();
    let package = archive();
    let cuda = Cuda { probe_passes: true, ..Default::default() };
    let job = cuda_package_job(&mut wb, &package);
    assert!(wb.complete_resource_task(job.id, run_resource_job(&job, &Fetch(package), &cuda, |_, _, _| {})));
    let probes = cuda.benchmarks.lock().unwrap();
    assert!(probes.iter().any(|p| p.windows(2).any(|a| a[0] == "-model" && a[1] == model.to_string_lossy())), "missing custom weight probe");
}

#[test]
fn a_relative_gomoku_weight_is_excluded_under_its_inventory_path() {
    let (d, mut wb) = fixture();
    let file = d.path().join("weights").join("strong.bin.gz");
    weight_file(&file, B18);
    let command = "KataGomo gtp -model weights/../weights/strong.bin.gz -config gtp.cfg";
    let profile = EngineProfile { id: "relative".into(), command: command.into(), ..Default::default() };
    wb.save_engine_settings(vec![profile], EngineStartup::Empty).unwrap();
    let path = file.to_string_lossy().into_owned();
    assert!(wb.gomoku_weight(&file));
    let target = lizzie_core::api::ResourceEngineChoice {
        asset_id: "local".into(), executable: "katago".into(), config: "gtp.cfg".into(),
        backend: None, update_profile_id: None,
    };
    assert!(wb.begin_resource_task(ResourceCommand::Verify { target, weight: Some(path.clone()) }).is_err());
    let mut choice = choice(d.path(), None);
    choice.weight = file;
    assert_eq!(refusal(wb.plan_resource_setup(choice)), "AutoSetup.setupInvalid");
    assert!(wb.resource_snapshot().gomoku_weights.contains(&path));
    assert_eq!(wb.config().engine.engines[0].command, command);
}

#[test]
fn local_check_rejects_gomoku_before_launch() {
    let (d, mut wb) = fixture();
    let path = d.path().join("renju.onnx");
    let gomo = EngineProfile {
        id: "gomo".into(), command: format!(r#"KataGomo gtp -model "{}""#, path.display()),
        ..Default::default()
    };
    wb.save_engine_settings(vec![gomo], EngineStartup::Empty).unwrap();
    for (exe, weight) in [("KataGo", path.to_string_lossy().into_owned()), ("KataGomo.exe", "go.bin.gz".into())] {
        let choice = lizzie_core::api::LocalEngineChoice {
            executable: Some(exe.into()), config: Some("gtp.cfg".into()), weight: Some(weight),
        };
        let denied = wb.begin_resource_task(ResourceCommand::ChooseLocalEngine { choice });
        assert!(denied.is_err(), "accepted an incompatible local check: {exe}");
    }
}
#[test]
fn integrity_failure_installs_nothing_and_stale_result_is_dropped() {
    let (_d, mut wb) = fixture();
    let bytes = archive();
    let job = package_job(&mut wb, &bytes);
    let bad = Fetch(vec![0; bytes.len()]);
    run(&mut wb, &job, &bad);
    assert!(wb.resource_snapshot().inventory.packages.is_empty());
    assert_eq!(
        wb.resource_snapshot().last_outcome.unwrap().message_key,
        "AutoSetup.packageChecksumFailed",
        "an engine package integrity failure must not be reported as a weight failure"
    );
    assert!(!wb.complete_resource_task(job.id, Ok(Default::default())));
    assert!(!wb.resource_progress(job.id, "late", 42, None));
    assert!(wb.config().engine.engines.is_empty());
}
struct CancelRead {
    bytes: Cursor<Vec<u8>>,
    cancel: Arc<AtomicBool>,
    reads: u32,
}
impl Read for CancelRead {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.reads += 1;
        if self.reads == 2 {
            self.cancel.store(true, Ordering::Release);
        }
        let n = b.len().min(32);
        self.bytes.read(&mut b[..n])
    }
}
struct CancelFetch {
    bytes: Vec<u8>,
    cancel: Arc<AtomicBool>,
}
impl r::Fetch for CancelFetch {
    fn get(&self, _: &str, _: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        Ok(r::FetchResponse {
            status: 200,
            total_length: Some(self.bytes.len() as u64),
            content_type: None,
            content_range: None,
            body: Box::new(CancelRead {
                bytes: Cursor::new(self.bytes.clone()),
                cancel: self.cancel.clone(),
                reads: 0,
            }),
        })
    }
}
/// 取消 stops the download at the address under way: the log names it, the partial file stays and
/// no profile changes.
#[test]
fn cancel_retains_partial_and_changes_no_profile() {
    let (_d, mut wb) = fixture();
    let bytes = archive();
    let job = package_job(&mut wb, &bytes);
    let github = job.catalog.asset_url(&job.catalog.assets["linux-cpu"]).unwrap();
    let fetch = CancelFetch {
        bytes,
        cancel: job.cancel.clone(),
    };
    run(&mut wb, &job, &fetch);
    let part = job
        .store
        .downloads_dir()
        .join(format!("{}.part", job.catalog.assets["linux-cpu"].asset_name));
    assert!(part.is_file());
    assert!(std::fs::metadata(part).unwrap().len() > 0);
    assert_eq!(wb.resource_snapshot().last_outcome.unwrap().status, "cancelled");
    assert!(wb.config().engine.engines.is_empty());
    assert!(job.store.inventory().unwrap().packages.is_empty());
    let logs: Vec<_> = wb.take_logs().into_iter().map(|l| l.text).collect();
    assert_eq!(logs.iter().filter(|l| l.contains(&github)).count(), 1, "{logs:?}");
    assert!(logs.iter().any(|l| l.contains(&format!("gave up {github}: Cancelled"))), "{logs:?}");
}
#[derive(Clone, Copy, PartialEq)]
enum StopAt {
    FirstVersion,
    VersionRetry,
    Cuda,
}

#[test]
fn stopping_import_during_cuda_check_does_not_offer_a_retry() {
    stop_installed_import(StopAt::Cuda);
}

#[test]
fn stopping_before_version_retry_keeps_the_first_answer() {
    stop_installed_import(StopAt::VersionRetry);
}

#[test]
fn stopping_the_first_version_check_drops_the_replaced_packages_answer() {
    stop_installed_import(StopAt::FirstVersion);
}

fn stop_installed_import(stop: StopAt) {
    struct Interrupt {
        stop: StopAt,
        first_version: AtomicBool,
        cancel: Arc<AtomicBool>,
        reached: std::sync::mpsc::Sender<()>,
        resume: Mutex<std::sync::mpsc::Receiver<()>>,
    }
    impl r::Probe for Interrupt {
        fn run(&self, program: &str, args: &[String], timeout: Duration) -> io::Result<r::ProbeOutput> {
            if args.first().is_some_and(|s| s == "version") {
                if self.first_version.swap(false, Ordering::Relaxed) {
                    match self.stop {
                        StopAt::Cuda => return Probe.run(program, args, timeout),
                        StopAt::VersionRetry => return Ok(r::ProbeOutput {
                            timed_out: true,
                            stderr: "first timeout".into(),
                            ..Default::default()
                        }),
                        StopAt::FirstVersion => {}
                    }
                }
            } else if !args.first().is_some_and(|s| s == "benchmark") {
                return Probe.run(program, args, timeout);
            }
            // Stop at the probe adapter before starting the requested process.
            self.reached.send(()).unwrap();
            self.resume.lock().unwrap().recv_timeout(Duration::from_secs(10)).unwrap();
            assert!(self.cancel.load(Ordering::Acquire));
            Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"))
        }
        fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> { Probe.read_file(path) }
        fn list_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> { Probe.list_dir(path) }
        fn env_var(&self, key: &str) -> Option<String> { Probe.env_var(key) }
    }
    let (d, mut wb) = fixture();
    let bytes = archive();
    let asset = if stop == StopAt::Cuda { "linux-nvidia-cu128" } else { "linux-cpu" };
    if stop == StopAt::FirstVersion {
        let prior = package_job_for(&mut wb, asset, &bytes);
        run(&mut wb, &prior, &Fetch(bytes.clone()));
        assert_eq!(wb.resource_snapshot().verification.unwrap().status, r::ValidationStatus::Valid);
    }
    let path = d.path().join("engine.zip");
    std::fs::write(&path, &bytes).unwrap();
    let mut job = wb.begin_resource_task(ResourceCommand::ImportPackage {
        path: Some(path.to_string_lossy().into_owned()), backend: None, confirmed: true,
    }).unwrap();
    let a = job.catalog.assets.get_mut(asset).unwrap();
    a.size_bytes = bytes.len() as u64;
    a.sha256 = digest(&bytes);
    a.executable_sha256 = digest(b"fixture executable");
    a.executable_size_bytes = b"fixture executable".len() as u64;
    job.machine = Some(r::MachineFacts {
        os: "linux".into(),
        arch: "x86_64".into(),
        cuda_compatibility: r::CudaCompatibility::ProbeRequired,
        ..Default::default()
    });
    let weight = d.path().join("model.bin.gz");
    weight_file(&weight, B18);
    job.current_weight = Some(weight.to_string_lossy().into_owned());
    let (tx, rx) = std::sync::mpsc::channel();
    let (resume, wait) = std::sync::mpsc::channel();
    let probe = Interrupt {
        stop, first_version: AtomicBool::new(true), cancel: job.cancel.clone(), reached: tx, resume: Mutex::new(wait),
    };
    let id = job.id;
    let worker = std::thread::spawn(move || {
        run_resource_job(&job, &Fetch(Vec::new()), &probe, |_, _, _| {})
    });
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(matches!(wb.cancel_resource_task(id), ResourceResult::Cancelled));
    resume.send(()).unwrap();
    assert!(wb.complete_resource_task(id, worker.join().unwrap()));
    let view = wb.resource_snapshot();
    let installed = view.inventory.packages.iter().find(|p| p.receipt.asset_id == asset).unwrap();
    let exe = installed.executable.to_string_lossy();
    let outcome = view.last_outcome.unwrap();
    assert_eq!(outcome.status, "cancelled", "{}", outcome.message_key);
    assert_eq!(outcome.message_key, "AutoSetup.downloadCancelled");
    assert!(view.cuda_probe.is_none());
    assert!(wb.resource_verified_version(&exe).is_none());
    if stop == StopAt::VersionRetry {
        let answer = view.verification.unwrap();
        assert_eq!(answer.status, r::ValidationStatus::TimedOut);
        assert_eq!(answer.detail, "first timeout");
        assert_eq!(view.verifications.get(exe.as_ref()), Some(&answer));
    } else {
        assert!(view.verification.is_none());
        assert!(!view.verifications.contains_key(exe.as_ref()));
    }
    assert!(wb.config().engine.engines.is_empty());
}

#[test]
fn mismatched_import_refuses_without_install() {
    let (d, mut wb) = fixture();
    let inspect = wb
        .begin_resource_task(ResourceCommand::Inspect { refresh: true })
        .unwrap();
    run(&mut wb, &inspect, &Fetch(Vec::new()));
    let path = d.path().join("wrong.zip");
    std::fs::write(&path, b"not a trusted package").unwrap();
    let job = wb
        .begin_resource_task(ResourceCommand::ImportPackage {
            path: Some(path.to_string_lossy().into()),
            backend: None,
            confirmed: true,
        })
        .unwrap();
    wb.take_logs();
    run(&mut wb, &job, &Fetch(Vec::new()));
    let outcome = wb.resource_snapshot().last_outcome.unwrap();
    // The message says why in the interface's language; the core's wording is in the log only.
    assert_eq!(
        (outcome.operation, outcome.message_key.as_str(), outcome.detail.as_str()),
        (lizzie_core::api::ResourceOperation::ImportPackage, "AutoSetup.importPackageMismatch", "")
    );
    assert!(wb.take_logs().iter().any(|l| l.warn && l.text.contains("does not match")));
    assert!(wb.resource_snapshot().inventory.packages.is_empty());
}
fn choice(d: &Path, update: Option<String>) -> r::SetupChoice {
    choice_for(d, "model.bin.gz", update, r::SetupScope::Engine)
}
/// A package setup's files under `d` (the program `katago`, `gtp.cfg` and `weight`).
fn choice_for(d: &Path, weight: &str, update: Option<String>, scope: r::SetupScope) -> r::SetupChoice {
    let exe = d.join("katago");
    let cfg = d.join("gtp.cfg");
    let weight = d.join(weight);
    for p in [&exe, &cfg, &weight] {
        std::fs::write(p, b"fixture").unwrap();
    }
    r::SetupChoice {
        asset_id: "linux-cpu".into(),
        executable: exe,
        config: cfg,
        weight,
        model_display_name: "test model".into(),
        model_name: Some("kata1-b18c384-test".into()),
        engine_version: Some("1.18.2".into()),
        experimental_backend: None,
        update_profile_id: update,
        scope,
        set_as_default: false,
        switch_now: false,
    }
}
fn plan(result: ResourceResult) -> u64 {
    if let ResourceResult::Plan { plan } = result {
        plan.id
    } else {
        panic!("expected profile plan: {result:?}")
    }
}
fn refusal(result: ResourceResult) -> String {
    match result {
        ResourceResult::Refused { message_key } => message_key,
        other => panic!("expected a refusal: {other:?}"),
    }
}
fn profile(wb: &Workbench, id: &str) -> EngineProfile {
    wb.config().engine.engines.iter().find(|p| p.id == id).unwrap().clone()
}
#[test]
fn an_added_profile_takes_the_given_name_or_the_default_and_other_engines_are_not_updated() {
    let (d, mut wb) = fixture();
    let original = EngineProfile {
        id: "user".into(),
        command: "custom gtp -model /w.bin.gz".into(),
        ..Default::default()
    };
    wb.save_engine_settings(vec![original.clone()], EngineStartup::Empty)
        .unwrap();
    assert_eq!(
        refusal(wb.plan_resource_setup(choice(d.path(), Some("user".into())))),
        "AutoSetup.setupTargetGone"
    );
    let id = plan(wb.plan_resource_setup(choice(d.path(), None)));
    assert_eq!(wb.config().engine.engines.len(), 1);
    wb.apply_resource_setup(id, true, false, Some("  ")).unwrap();
    assert_eq!(wb.config().engine.engines[0], original);
    let added = &wb.config().engine.engines[1];
    assert!(r::is_managed(added));
    assert!(added.is_default);
    assert!(added.thread_policy.as_ref().unwrap().initial_setup);
    assert_eq!(added.name, "KataGo (test model)");
    let named = plan(wb.plan_resource_setup(choice(d.path(), None)));
    wb.apply_resource_setup(named, false, false, Some(" My KataGo ")).unwrap();
    assert_eq!(wb.config().engine.engines[2].name, "My KataGo");
}
/// 引擎列表's 从已下载资源新建 makes, from an installed package, a downloaded weight and the shared
/// config, the entry 确认引擎配置 adds for the same files (the shell reads both choices with
/// `prepare_resource_setup`): the same command byte for byte, the experimental backends'
/// `-override-config` included, the same ownership marker, thread policy and default name.
/// Saving assigns an identity and promotes the first usable entry to default.
#[test]
fn a_new_entry_from_downloaded_files_is_the_profile_the_setup_confirmation_adds() {
    let (d, mut wb) = fixture();
    let dir = d.path().join("Kata Go");
    std::fs::create_dir(&dir).unwrap();
    let files = choice_for(&dir, "b18 c384.bin.gz", None, r::SetupScope::Engine);
    let weight = files.weight.display().to_string();
    for backend in [None, Some(r::ExperimentalBackend::DirectMl), Some(r::ExperimentalBackend::OpenVinoNpu)] {
        let engine = lizzie_core::api::ResourceEngineChoice {
            asset_id: "linux-cpu".into(),
            executable: files.executable.display().to_string(),
            config: files.config.display().to_string(),
            backend,
            update_profile_id: None,
        };
        let draft = r::new_profile(
            &prepare_resource_setup(engine.clone(), weight.clone(), None, r::SetupScope::Engine).unwrap(),
            wb.resource_store().root(),
        )
        .unwrap();
        let id = plan(wb.plan_resource_setup(
            prepare_resource_setup(engine, weight.clone(), Some("1.18.2".into()), r::SetupScope::Engine).unwrap(),
        ));
        wb.apply_resource_setup(id, false, false, None).unwrap();
        let added = wb.config().engine.engines.last().unwrap().clone();
        assert!(draft.id.is_empty() && !added.id.is_empty());
        let first = wb.config().engine.engines.len() == 1;
        assert_eq!(EngineProfile { id: added.id.clone(), is_default: first, ..draft.clone() }, added, "{backend:?}");
        assert_eq!(draft.name, "KataGo (b18 c384.bin.gz)");
        assert!(r::is_managed(&draft));
        assert_eq!(draft.command.contains(" -override-config "), backend.is_some(), "{}", draft.command);
    }
}
/// Two managed profiles (the second's weights changed outside the setup, so its command no longer
/// equals the marker's), a KataGo written by hand, and engines a setup never updates.
fn targets(d: &Path, wb: &mut Workbench) -> (String, String) {
    let first = plan(wb.plan_resource_setup(choice_for(d, "first.bin.gz", None, r::SetupScope::Engine)));
    wb.apply_resource_setup(first, false, false, None).unwrap();
    let second = plan(wb.plan_resource_setup(choice_for(d, "second.bin.gz", None, r::SetupScope::Engine)));
    wb.apply_resource_setup(second, false, false, Some("Second")).unwrap();
    let mut profiles = wb.config().engine.engines.clone();
    profiles[1].command = profiles[1].command.replace("second.bin.gz", "elsewhere.bin.gz");
    let hand = format!(
        r#""{}" gtp -model "{}" -config "{}" -override-config numSearchThreads=2"#,
        d.join("Kata Go/katago").display(),
        d.join("My Weights/old b18.bin.gz").display(),
        d.join("cfg dir/gtp old.cfg").display()
    );
    let engine = |id: &str, command: &str| EngineProfile {
        id: id.into(),
        name: id.to_uppercase(),
        command: command.into(),
        ..Default::default()
    };
    profiles.extend([
        engine("hand", &hand),
        engine("bare", "katago gtp --model=/w/bare.bin.gz"),
        engine("noModel", "katago gtp -config /c/gtp.cfg"),
        engine("ssh", "ssh user@host katago gtp -model /w.bin.gz"),
        EngineProfile {
            ssh: Some(Default::default()),
            ..engine("remote", "katago gtp -model /w.bin.gz")
        },
        engine("leela", "leelaz -w /w.bin.gz -g"),
        engine("other", "python3 engine.py -model /w.bin.gz"),
    ]);
    wb.save_engine_settings(profiles, EngineStartup::Empty).unwrap();
    let ids = wb.config().engine.engines.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
    (ids[0].clone(), ids[1].clone())
}
#[test]
fn go_resources_keep_gomoku_visible_but_never_use_its_weight_or_replace_its_entry() {
    use lizzie_core::engine::dialect::{CategoryChoice, CategorySource, EngineCategory};
    let (d, mut wb) = fixture();
    let weight = d.path().join("renju.bin.gz");
    let gomo = EngineProfile {
        id: "gomo".into(), is_default: true,
        command: format!(r#"KataGomo.exe gtp -model "{}""#, weight.display()),
        ..Default::default()
    };
    let caro = EngineProfile {
        id: "caro".into(), command: "katago gtp -model caro.onnx".into(),
        category: Some(CategoryChoice { category: EngineCategory::Caro, source: CategorySource::User }),
        ..Default::default()
    };
    let go = EngineProfile { id: "go".into(), command: "katago gtp -model go.bin.gz -config a.cfg".into(), ..Default::default() };
    wb.save_engine_settings(vec![gomo, caro, go], EngineStartup::Empty).unwrap();
    let snapshot = wb.resource_snapshot();
    assert_eq!(snapshot.current_setup.weight, None);
    assert_eq!(snapshot.weight_users[weight.to_str().unwrap()], ["gomo"]);
    assert_eq!(snapshot.setup_targets.iter().map(|t| t.profile_id.as_str()).collect::<Vec<_>>(), ["go"]);
    for target in ["gomo", "caro"] {
        let choice = choice_for(d.path(), "go.bin.gz", Some(target.into()), r::SetupScope::Weight);
        assert_eq!(refusal(wb.plan_resource_setup(choice)), "AutoSetup.setupTargetGone");
    }
    let invalid = choice_for(d.path(), "renju.bin.gz", Some("go".into()), r::SetupScope::Engine);
    assert_eq!(refusal(wb.plan_resource_setup(invalid)), "AutoSetup.setupInvalid");
    let valid = plan(wb.plan_resource_setup(choice_for(d.path(), "new.bin.gz", Some("go".into()), r::SetupScope::Engine)));
    wb.apply_resource_setup(valid, false, false, None).unwrap();
    assert!(profile(&wb, "gomo").is_default);
    assert!(profile(&wb, "go").command.contains("new.bin.gz"));
}

#[test]
fn setup_targets_are_managed_profiles_by_ownership_and_local_katago_naming_its_weights() {
    let (d, mut wb) = fixture();
    let (first, second) = targets(d.path(), &mut wb);
    assert!(!r::is_managed(&profile(&wb, &second)), "the second's command differs from its marker");
    let listed = wb
        .resource_snapshot()
        .setup_targets
        .into_iter()
        .map(|t| (t.profile_id, t.kind))
        .collect::<Vec<_>>();
    assert_eq!(
        listed,
        [
            (first, r::SetupTargetKind::Managed),
            (second, r::SetupTargetKind::Managed),
            ("hand".into(), r::SetupTargetKind::LocalKataGo),
            ("bare".into(), r::SetupTargetKind::LocalKataGo),
        ]
    );
}
/// A managed profile whose command became another program or a remote engine is no longer one a
/// setup may update, though it keeps its ownership marker; one whose files changed still is.
#[test]
fn a_managed_profile_is_a_setup_target_only_while_it_is_a_local_katago() {
    let (d, mut wb) = fixture();
    let (first, second) = targets(d.path(), &mut wb);
    let mut profiles = wb.config().engine.engines.clone();
    let managed = profiles[0].clone();
    let copy = |id: &str, command: &str| EngineProfile {
        id: id.into(),
        name: id.to_uppercase(),
        command: command.into(),
        ..managed.clone()
    };
    let moved = format!(
        r#""{}" gtp -model "{}" -config "{}""#,
        d.path().join("elsewhere/katago").display(),
        d.path().join("moved.bin.gz").display(),
        d.path().join("c.cfg").display()
    );
    profiles.extend([
        copy("python", "python3 engine.py -model /w.bin.gz -config /c.cfg"),
        copy("plink", "ssh go@host katago gtp -model /w.bin.gz -config /c.cfg"),
        EngineProfile {
            ssh: Some(Default::default()),
            ..copy("sshManaged", "katago gtp -model /w.bin.gz -config /c.cfg")
        },
        copy("moved", &moved),
    ]);
    wb.save_engine_settings(profiles, EngineStartup::Empty).unwrap();
    let listed = wb
        .resource_snapshot()
        .setup_targets
        .into_iter()
        .map(|t| t.profile_id)
        .collect::<Vec<_>>();
    assert_eq!(listed, [first.as_str(), second.as_str(), "hand", "bare", "moved"]);
    for id in ["python", "plink", "sshManaged"] {
        for scope in [r::SetupScope::Weight, r::SetupScope::Engine] {
            let c = choice_for(d.path(), "new.bin.gz", Some(id.into()), scope);
            assert_eq!(refusal(wb.plan_resource_setup(c)), "AutoSetup.setupTargetGone", "{id}");
        }
    }
    let id = plan(wb.plan_resource_setup(choice_for(d.path(), "new weight.bin.gz", Some("moved".into()), r::SetupScope::Weight)));
    wb.apply_resource_setup(id, false, false, None).unwrap();
    assert_eq!(profile(&wb, "moved").command, moved.replace("moved.bin.gz", "new weight.bin.gz"));
}
/// `version` answers per program: one whose path holds `116` is KataGo 1.16, any other 1.18.
struct Versions;
impl r::Probe for Versions {
    fn run(&self, program: &str, args: &[String], _: Duration) -> io::Result<r::ProbeOutput> {
        assert_eq!(args, ["version"]);
        let version = if program.contains("116") { "1.16.0" } else { "1.18.2" };
        Ok(r::ProbeOutput {
            exit_code: Some(0),
            stdout: format!("KataGo v{version}"),
            ..Default::default()
        })
    }
    fn read_file(&self, _: &Path) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::NotFound.into())
    }
    fn list_dir(&self, _: &Path) -> io::Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }
    fn env_var(&self, _: &str) -> Option<String> {
        None
    }
}
/// 使用此权重 asks the core with the engine in use as the page's engine; the profile chosen in the
/// confirmation decides. Its own version decides a Transformer weight, whatever the engine in use
/// is or whether it was checked; without a profile nothing is added.
#[test]
fn using_a_weight_is_judged_by_the_chosen_profile_not_the_engine_in_use() {
    let (d, mut wb) = fixture();
    let file = |path: &Path| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"fixture").unwrap();
        path.display().to_string()
    };
    let (old, new, unknown, config) = (
        file(&d.path().join("katago116/katago")),
        file(&d.path().join("katago118/katago")),
        file(&d.path().join("unchecked/katago")),
        file(&d.path().join("gtp.cfg")),
    );
    let cnn = d.path().join("w/b18.bin.gz");
    weight_file(&cnn, B18);
    let transformer = d.path().join("w").join(format!("{STRONGEST}.bin.gz"));
    weight_file(&transformer, "b11c768h12nbt3tflrs-fson-silu");
    let engine = |id: &str, program: &str, default: bool| EngineProfile {
        id: id.into(),
        name: id.into(),
        command: format!("{program} gtp -model {} -config {config}", cnn.display()),
        is_default: default,
        ..Default::default()
    };
    wb.save_engine_settings(
        vec![engine("old", &old, true), engine("new", &new, false), engine("unknown", &unknown, false)],
        EngineStartup::Empty,
    )
    .unwrap();
    let page = |executable: &str, update: Option<&str>| lizzie_core::api::ResourceEngineChoice {
        asset_id: "local".into(),
        executable: executable.into(),
        config: config.clone(),
        backend: None,
        update_profile_id: update.map(str::to_string),
    };
    // What the shell does for PlanSetup: the page engine's verified version, the files read off-lock.
    let request = |wb: &mut Workbench, executable: &str, update: Option<&str>, weight: &Path| {
        let version = wb.resource_verified_version(executable);
        match prepare_resource_setup(page(executable, update), weight.display().to_string(), version, r::SetupScope::Weight) {
            Ok(choice) => wb.plan_resource_setup(choice),
            Err(e) => panic!("{executable} {update:?}: {e}"),
        }
    };
    // The engine in use has not been checked: a profile chosen in the confirmation is still updated.
    let before = wb.config().engine.engines.clone();
    let id = plan(request(&mut wb, &old, Some("new"), &d.path().join("w/b18.bin.gz")));
    wb.apply_resource_setup(id, false, false, None).unwrap();
    assert_eq!(wb.config().engine.engines, before, "the same weight changes nothing");
    assert_eq!(refusal(request(&mut wb, &old, None, &cnn)), "AutoSetup.setupTargetGone");
    for executable in [&old, &new] {
        let job = wb
            .begin_resource_task(ResourceCommand::Verify {
                target: page(executable, None),
                weight: None,
            })
            .unwrap();
        let result = run_resource_job(&job, &Fetch(Vec::new()), &Versions, |_, _, _| {});
        assert!(wb.complete_resource_task(job.id, result));
    }
    assert_eq!(wb.resource_verified_version(&old).as_deref(), Some("1.16.0"));
    // The engine in use is KataGo 1.16: a Transformer weight goes to the 1.18 profile, only its -model.
    let id = plan(request(&mut wb, &old, Some("new"), &transformer));
    wb.apply_resource_setup(id, false, false, None).unwrap();
    let engines = wb.config().engine.engines.clone();
    assert_eq!(engines[1].command, format!("{new} gtp -model {} -config {config}", transformer.display()));
    assert_eq!((&engines[0], &engines[2]), (&before[0], &before[2]));
    // The 1.16 profile and the never-checked one are refused, each with its reason.
    assert_eq!(refusal(request(&mut wb, &new, Some("old"), &transformer)), "AutoSetup.transformerRequires117");
    assert_eq!(refusal(request(&mut wb, &new, Some("unknown"), &transformer)), "AutoSetup.setupVersionUnknown");
    assert_eq!(wb.config().engine.engines, engines);
}
/// 使用此权重 on a profile running an installed package, after a restart (its install check is
/// gone) and with no engine started: the package's receipt tells its version, so a Transformer
/// weight goes in. The page names only the profile, as 权重管理 sends it.
#[test]
fn using_a_weight_on_a_package_profile_not_checked_since_start_takes_the_receipt_version() {
    let (d, mut wb) = fixture();
    let bytes = archive();
    let job = package_job(&mut wb, &bytes);
    run(&mut wb, &job, &Fetch(bytes));
    let executable = wb.resource_snapshot().inventory.packages[0].executable.display().to_string();
    let cnn = d.path().join("w/b18.bin.gz");
    weight_file(&cnn, B18);
    let transformer = d.path().join("w").join(format!("{STRONGEST}.bin.gz"));
    weight_file(&transformer, "b11c768h12nbt3tflrs-fson-silu");
    let entry = EngineProfile {
        id: "pkg".into(),
        name: "pkg".into(),
        command: format!("{executable} gtp -model {} -config /c/gtp.cfg", cnn.display()),
        is_default: true,
        ..Default::default()
    };
    wb.save_engine_settings(vec![entry], EngineStartup::Empty).unwrap();
    drop(wb);
    let mut wb = Workbench::new(
        Storage::in_dirs(&d.path().join("config"), &d.path().join("data")),
        None,
        Box::new(NoLaunch),
        vec![d.path().into()],
    );
    let inspect = wb.begin_resource_task(ResourceCommand::Inspect { refresh: false }).unwrap();
    run(&mut wb, &inspect, &Fetch(Vec::new()));
    assert_eq!(wb.resource_verified_version(&executable), None, "not checked since the start");
    let page = lizzie_core::api::ResourceEngineChoice {
        asset_id: "local".into(),
        executable: String::new(),
        config: String::new(),
        backend: None,
        update_profile_id: Some("pkg".into()),
    };
    let choice = prepare_resource_setup(page, transformer.display().to_string(), None, r::SetupScope::Weight).unwrap();
    let id = plan(wb.plan_resource_setup(choice));
    wb.apply_resource_setup(id, false, false, None).unwrap();
    assert_eq!(
        profile(&wb, "pkg").command,
        format!("{executable} gtp -model {} -config /c/gtp.cfg", transformer.display())
    );
}
#[test]
fn using_a_weight_replaces_only_the_model_value_of_the_chosen_profile() {
    let (d, mut wb) = fixture();
    let (first, second) = targets(d.path(), &mut wb);
    // The generated commands quote every path; a path without spaces is written bare.
    let new = d.path().join("new.bin.gz").display().to_string();
    let swapped = |command: &str, old: &str| command.replace(&format!("\"{}\"", d.path().join(old).display()), &new);
    // The second managed profile: only its -model changes; the first is left alone.
    let before = wb.config().engine.engines.clone();
    let old = profile(&wb, &second);
    let result = wb.plan_resource_setup(choice_for(d.path(), "new.bin.gz", Some(second.clone()), r::SetupScope::Weight));
    let ResourceResult::Plan { plan: view } = result else { panic!("{result:?}") };
    assert_eq!(view.previous_command.as_deref(), Some(old.command.as_str()));
    assert_eq!(view.name, "Second");
    wb.apply_resource_setup(view.id, false, false, Some("ignored for an update")).unwrap();
    let updated = profile(&wb, &second);
    assert_eq!(updated.command, swapped(&old.command, "elsewhere.bin.gz"));
    assert_eq!(updated.name, "Second");
    assert_eq!(updated.managed.as_ref().unwrap().weight_path, new);
    assert!(!r::is_managed(&updated), "an edited command does not regain ownership");
    assert_eq!(profile(&wb, &first), before[0]);
    // The first (still owned): its marker follows the new command.
    let id = plan(wb.plan_resource_setup(choice_for(d.path(), "new.bin.gz", Some(first.clone()), r::SetupScope::Weight)));
    wb.apply_resource_setup(id, false, false, None).unwrap();
    let updated = profile(&wb, &first);
    assert_eq!(updated.command, swapped(&before[0].command, "first.bin.gz"));
    assert!(r::is_managed(&updated));
    // A hand-written KataGo: only -model's value, quoted as the shared syntax quotes it.
    let spaced = d.path().join("New Weights/new b28.bin.gz");
    std::fs::create_dir_all(spaced.parent().unwrap()).unwrap();
    let old = profile(&wb, "hand");
    let mut c = choice_for(d.path(), "new.bin.gz", Some("hand".into()), r::SetupScope::Weight);
    c.weight = spaced.clone();
    let id = plan(wb.plan_resource_setup(c));
    wb.apply_resource_setup(id, false, false, None).unwrap();
    let updated = profile(&wb, "hand");
    assert_eq!(
        updated.command,
        old.command.replace(&d.path().join("My Weights/old b18.bin.gz").display().to_string(), &spaced.display().to_string())
    );
    assert_eq!(EngineProfile { command: old.command.clone(), ..updated }, old, "nothing but the command changes");
}
#[test]
fn using_a_package_replaces_program_model_and_config_of_a_hand_written_katago() {
    let (d, mut wb) = fixture();
    targets(d.path(), &mut wb);
    let c = choice_for(d.path(), "new.bin.gz", Some("hand".into()), r::SetupScope::Engine);
    let expected = format!(
        "{} gtp -model {} -config {} -override-config numSearchThreads=2",
        c.executable.display(),
        c.weight.display(),
        c.config.display()
    );
    let id = plan(wb.plan_resource_setup(c));
    wb.apply_resource_setup(id, false, false, None).unwrap();
    let updated = profile(&wb, "hand");
    assert_eq!(updated.command, expected);
    assert_eq!((updated.name.as_str(), updated.managed.is_none()), ("HAND", true));
    // A value the line does not name once, or cannot hold, refuses the whole change.
    let before = wb.config().engine.engines.clone();
    let missing = choice_for(d.path(), "new.bin.gz", Some("bare".into()), r::SetupScope::Engine);
    assert_eq!(refusal(wb.plan_resource_setup(missing)), "AutoSetup.setupCommandFileMissing");
    let mut quotes = choice_for(d.path(), "new.bin.gz", Some("hand".into()), r::SetupScope::Weight);
    quotes.weight = d.path().join("it's \"q\".bin.gz");
    assert_eq!(refusal(wb.plan_resource_setup(quotes)), "AutoSetup.setupCommandUnquotable");
    let mut transformer = choice_for(d.path(), "new.bin.gz", Some("hand".into()), r::SetupScope::Weight);
    transformer.model_name = Some("kata1-tf3-b11c768-s12002M-d6304M".into());
    assert_eq!(refusal(wb.plan_resource_setup(transformer)), "AutoSetup.setupVersionUnknown");
    assert_eq!(wb.config().engine.engines, before);
}
#[test]
fn a_stale_plan_is_refused_and_an_edited_managed_profile_is_regenerated() {
    let (d, mut wb) = fixture();
    let first = plan(wb.plan_resource_setup(choice(d.path(), None)));
    wb.apply_resource_setup(first, false, false, None).unwrap();
    let generated = wb.config().engine.engines[0].command.clone();
    let target = wb.config().engine.engines[0].id.clone();
    let stale = plan(wb.plan_resource_setup(choice(d.path(), Some(target.clone()))));
    let mut profiles = wb.config().engine.engines.clone();
    profiles[0].command = "katago gtp -model /user/edited.bin.gz".into();
    wb.save_engine_settings(profiles, EngineStartup::Empty).unwrap();
    assert_eq!(
        refusal(wb.apply_resource_setup(stale, false, false, None).unwrap()),
        "AutoSetup.planStale"
    );
    let fresh = plan(wb.plan_resource_setup(choice(d.path(), Some(target))));
    wb.apply_resource_setup(fresh, false, false, None).unwrap();
    assert_eq!(wb.config().engine.engines.len(), 1);
    assert_eq!(wb.config().engine.engines[0].command, generated);
    assert!(r::is_managed(&wb.config().engine.engines[0]));
}
#[test]
fn mutual_busy_and_proxy_validation() {
    let (d, mut wb) = fixture();
    let c = choice(d.path(), None);
    let command = r::build_gtp_command(&c.executable, &c.weight, &c.config, None, d.path()).unwrap();
    wb.save_engine_settings(
        vec![EngineProfile {
            id: "engine".into(),
            command,
            ..Default::default()
        }],
        EngineStartup::Empty,
    )
    .unwrap();
    let benchmark = wb.begin_benchmark("engine", false).unwrap();
    assert!(wb
        .begin_resource_task(ResourceCommand::Inspect { refresh: false })
        .is_err());
    wb.stop_benchmark();
    wb.complete_benchmark(benchmark.id, Err("cancelled".into()));
    let resource = wb
        .begin_resource_task(ResourceCommand::Inspect { refresh: false })
        .unwrap();
    assert!(wb.begin_benchmark("engine", false).is_err());
    wb.cancel_resource_task(resource.id);
    wb.complete_resource_task(resource.id, Err(r::ResourceError::Cancelled));
    for (settings, key) in [
        (
            NetworkSettings {
                proxy_mode: ProxyMode::Manual,
                proxy_host: String::new(),
                proxy_port: 80,
            },
            "ConfigDialog2.modern.proxy.hostRequired",
        ),
        (
            NetworkSettings {
                proxy_mode: ProxyMode::Manual,
                proxy_host: "localhost".into(),
                proxy_port: 0,
            },
            "ConfigDialog2.modern.proxy.invalidPort",
        ),
    ] {
        assert!(
            matches!(wb.set_resource_proxy(settings).unwrap(),ResourceResult::Refused{message_key} if message_key==key)
        );
        assert_eq!(wb.config().network.proxy_mode, ProxyMode::Direct);
    }
    let manual = NetworkSettings {
        proxy_mode: ProxyMode::Manual,
        proxy_host: "localhost".into(),
        proxy_port: 8080,
    };
    wb.set_resource_proxy(manual.clone()).unwrap();
    assert_eq!(wb.config().network, manual);
}
#[test]
fn failed_settings_save_does_not_apply_plan() {
    let (d, mut wb) = fixture();
    let id = plan(wb.plan_resource_setup(choice(d.path(), None)));
    let path = wb.storage().config_file.clone();
    std::fs::create_dir_all(&path).unwrap();
    assert!(wb.apply_resource_setup(id, true, false, None).is_err());
    assert!(wb.config().engine.engines.is_empty());
}

#[test]
fn explicit_verification_and_startup_repair_are_projected() {
    let (d, mut wb) = fixture();
    assert!(wb.resource_snapshot().startup_needs_repair);
    wb.save_engine_settings(Vec::new(), EngineStartup::Empty).unwrap();
    assert!(!wb.resource_snapshot().startup_needs_repair);
    let c = choice(d.path(), None);
    let target = lizzie_core::api::ResourceEngineChoice {
        asset_id: c.asset_id,
        executable: c.executable.to_string_lossy().into_owned(),
        config: c.config.to_string_lossy().into_owned(),
        backend: None,
        update_profile_id: None,
    };
    let job = wb
        .begin_resource_task(ResourceCommand::Verify {
            target: target.clone(),
            weight: Some(c.weight.to_string_lossy().into_owned()),
        })
        .unwrap();
    run(&mut wb, &job, &Fetch(Vec::new()));
    assert_eq!(
        wb.resource_snapshot().verification.unwrap().status,
        r::ValidationStatus::Valid
    );
    assert_eq!(
        wb.resource_snapshot().verification_executable.as_deref(),
        Some(target.executable.as_str())
    );
    assert_eq!(
        wb.resource_verified_version(&target.executable).as_deref(),
        Some("1.18.2")
    );
}

#[test]
fn current_setup_reads_java_option_spellings() {
    // Java inspectSavedEngine: `-opt=value` splits; --config/--model/-weights/--weights are aliases;
    // the first config and the last model win.
    let (_d, mut wb) = fixture();
    for (command, weight, config) in [
        (
            "katago gtp --model=/w/a.bin.gz --config /c/a.cfg",
            "/w/a.bin.gz",
            "/c/a.cfg",
        ),
        (
            "katago gtp -weights /w/b.bin.gz -config=/c/b.cfg --config /c/x.cfg",
            "/w/b.bin.gz",
            "/c/b.cfg",
        ),
        (
            "katago gtp -model /w/old.bin.gz --weights=/w/c.bin.gz -config /c/c.cfg",
            "/w/c.bin.gz",
            "/c/c.cfg",
        ),
    ] {
        let profile = EngineProfile {
            id: "java".into(),
            command: command.into(),
            is_default: true,
            ..Default::default()
        };
        wb.save_engine_settings(vec![profile], EngineStartup::Empty).unwrap();
        let setup = wb.resource_snapshot().current_setup;
        assert_eq!(setup.weight.as_deref(), Some(weight), "{command}");
        assert_eq!(setup.config.as_deref(), Some(config), "{command}");
    }
}

const MODELS: &str = "https://media.katagotraining.org/uploaded/networks/models/kata1/";
// The page's latest and strongest networks carry a `-fixture` suffix katagotraining never gives a
// network, so neither is the catalog's recommended weight, whatever network the weekly update
// makes that; the other rows are older networks.
const LATEST: &str = "kata1-tf3-b11c768-s12502M-d6619M-fixture";
const STRONGEST: &str = "kata1-tf3-b11c768-s12382M-d6533M-fixture";
/// The catalog's recommended weight (`defaultModelId`, `b11-flagship`), offered by a
/// recommendation card.
fn card() -> String {
    let catalog = r::Catalog::embedded().unwrap();
    catalog.model(&catalog.default_model_id).unwrap().model_name().to_string()
}
/// A B11 network whose model header names only the architecture, as the feedback's weight.
const FEEDBACK: &str = "kata1-tf3-b11c768-s11001M-d5973M";
const B18: &str = "kata1-b18c384nbt-s9996604416-d4316597426";
const B6: &str = "kata1-b6c96-s1248000-d550347";
/// katagotraining as the app reads it: the networks page (badges, then the table in upload order,
/// the strongest row with its Elo) and the strongest-network API.
struct Katago {
    networks: String,
    strongest: String,
}
impl Katago {
    fn new() -> Self {
        Self::marking(STRONGEST, LATEST)
    }
    /// The page and API naming `strongest` the strongest and the page `latest` the latest network
    /// (each one of the table's rows).
    fn marking(strongest: &str, latest: &str) -> Self {
        let row = |name: &str, date: &str, elo: &str, ext: &str| {
            format!(r#"<tr><td> {name} <i title="note"></i></td><td>{date} UTC</td><td>{elo}</td><td><a href="{MODELS}{name}.{ext}">[Download]</a></td><td></td></tr>"#)
        };
        let networks = format!(
            r#"<span>Strongest confidently-rated network:</span> <a href="{MODELS}{strongest}.bin.gz">{strongest}</a>
            <span>Latest network:</span> <a href="{MODELS}{latest}.bin.gz">{latest}</a>
            <table class="table mt-3"><tr><th>Name</th></tr>{}{}{}{}{}{}<tr><td>kata1-random</td><td>2020-11-28</td><td>0.0</td><td></td></tr></table>"#,
            row(LATEST, "2026-11-19 05:39:56", "14635.9 &plusmn; 18.0 - (3,536 games)", "bin.gz"),
            row(STRONGEST, "2026-11-01 05:49:19", "14637.9 &plusmn; 16.2 - (4,277 games)", "bin.gz"),
            row(&card(), "2026-09-25 00:00:00", "14597.5 &plusmn; 14.3 - (5,434 games)", "bin.gz"),
            row(FEEDBACK, "2026-06-01 00:00:00", "14400.0 &plusmn; 15.0 - (5,000 games)", "bin.gz"),
            row(B18, "2024-05-01 00:00:00", "13600.0 &plusmn; 15.0 - (9,000 games)", "bin.gz"),
            row(B6, "2020-11-28 20:29:21", "482.2 &plusmn; 16.4 - (7,855 games)", "txt.gz"),
        );
        let strongest = serde_json::json!({"name": strongest, "model_file": format!("{MODELS}{strongest}.bin.gz"),
            "model_file_sha256": "a".repeat(64), "model_file_bytes": 262041254, "created_at": "2026-11-01T05:49:19.204587Z"})
        .to_string();
        Self { networks, strongest }
    }
}
impl r::Fetch for Katago {
    fn get(&self, url: &str, _: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        let body = match url {
            r::NETWORKS_URL => &self.networks,
            r::STRONGEST_URL => &self.strongest,
            _ => return Err(r::ResourceError::Http(404)),
        };
        Ok(r::FetchResponse {
            status: 200,
            total_length: Some(body.len() as u64),
            content_type: None,
            content_range: None,
            body: Box::new(Cursor::new(body.clone().into_bytes())),
        })
    }
}
/// Every request fails as without a network: the connection is refused.
struct Offline;
impl r::Fetch for Offline {
    fn get(&self, _: &str, _: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        Err(r::ResourceError::Unreachable("error sending request: client error (Connect): tcp connect error: Connection refused".into()))
    }
}
fn load_list(wb: &mut Workbench, fetch: &dyn r::Fetch) {
    let id = wb.begin_remote_weights().expect("no load running");
    assert!(wb.complete_remote_weights(id, fetch_remote_weights(fetch)));
}
/// A gzip weight file whose model header is `header`.
fn weight_file(path: &Path, header: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(path).unwrap(), flate2::Compression::fast());
    gz.write_all(format!("{header}\n17\n22\n19\n20.0\ntrunk\n").as_bytes()).unwrap();
    gz.finish().unwrap();
}
/// The default profile uses `weight`; detection (as opening 引擎设置 runs) reads its header.
fn use_weight(wb: &mut Workbench, weight: &Path) {
    let profile = EngineProfile {
        id: "katago".into(),
        command: format!("katago gtp -model \"{}\" -config /c/gtp.cfg", weight.display()),
        is_default: true,
        ..Default::default()
    };
    wb.save_engine_settings(vec![profile], EngineStartup::Empty).unwrap();
    let inspect = wb.begin_resource_task(ResourceCommand::Inspect { refresh: false }).unwrap();
    run(wb, &inspect, &Fetch(Vec::new()));
}
/// The official table as a full view carries it.
fn table(wb: &mut Workbench) -> Vec<OfficialWeightView> {
    wb.view(true).official_weights.expect("full views carry the table")
}
fn row<'a>(rows: &'a [OfficialWeightView], name: &str) -> Option<&'a OfficialWeightView> {
    rows.iter().find(|w| w.weight.name == name)
}

#[test]
fn the_official_list_loads_once_at_a_time_beside_tasks_with_katagotraining_markers() {
    let (_d, mut wb) = fixture();
    assert!(table(&mut wb).is_empty(), "no list before it loads");
    let id = wb.begin_remote_weights().unwrap();
    assert_eq!(wb.begin_remote_weights(), None, "a second open or refresh while loading starts nothing");
    assert_eq!(wb.resource_snapshot().remote_status, "refreshing");
    let inspect = wb.begin_resource_task(ResourceCommand::Inspect { refresh: false });
    assert!(inspect.is_ok(), "the list load holds no resource task");
    run(&mut wb, &inspect.unwrap(), &Fetch(Vec::new()));
    assert!(wb.complete_remote_weights(id, fetch_remote_weights(&Katago::new())));
    assert!(!wb.complete_remote_weights(id, fetch_remote_weights(&Katago::new())), "a load is admitted once");
    assert_eq!(wb.resource_snapshot().remote_status, "done");
    let rows = table(&mut wb);
    let names: Vec<&str> = rows.iter().map(|w| w.weight.name.as_str()).collect();
    // katagotraining's order; the card's 11B is not repeated and kata1-random has no file.
    assert_eq!(names, [LATEST, STRONGEST, FEEDBACK, B18, B6]);
    let strongest = &row(&rows, STRONGEST).unwrap().weight;
    assert!(strongest.recommended && !strongest.latest);
    assert_eq!(strongest.elo, "14637.9 ± 16.2 - (4,277 games)", "the strongest row keeps its Elo");
    assert_eq!((strongest.size_bytes, strongest.sha256.as_deref()), (Some(262041254), Some("a".repeat(64).as_str())));
    assert_eq!(strongest.published_at, "2026-11-01 05:49:19 UTC");
    let latest = &row(&rows, LATEST).unwrap().weight;
    assert!(latest.latest && !latest.recommended);
    assert_eq!(rows.iter().filter(|w| w.weight.recommended || w.weight.latest).count(), 2);
    assert_eq!(row(&rows, B6).unwrap().weight.file_name(), format!("{B6}.txt.gz"));
}

#[test]
fn the_strongest_and_latest_networks_stay_in_the_official_table_when_a_recommendation_card_offers_them() {
    let (_d, mut wb) = fixture();
    load_list(&mut wb, &Katago::marking(&card(), LATEST));
    let rows = table(&mut wb);
    let names: Vec<&str> = rows.iter().map(|w| w.weight.name.as_str()).collect();
    assert_eq!(names, [LATEST, STRONGEST, card().as_str(), FEEDBACK, B18, B6]);
    assert!(row(&rows, &card()).unwrap().weight.recommended, "the card's network carries 官网最强 in the table");
    assert_eq!(rows.iter().filter(|w| w.weight.recommended).count(), 1);

    load_list(&mut wb, &Katago::marking(STRONGEST, &card()));
    let rows = table(&mut wb);
    let names: Vec<&str> = rows.iter().map(|w| w.weight.name.as_str()).collect();
    assert_eq!(names, [LATEST, STRONGEST, card().as_str(), FEEDBACK, B18, B6]);
    let latest = &row(&rows, &card()).unwrap().weight;
    assert!(latest.latest && !latest.recommended, "the card's network carries 最新 in the table");
    assert_eq!(rows.iter().filter(|w| w.weight.latest).count(), 1);
}

#[test]
fn a_weight_source_opens_only_a_listed_network_at_its_own_official_address() {
    let (_d, mut wb) = fixture();
    assert_eq!(wb.official_weight_source(STRONGEST), None, "nothing before the list loads");
    load_list(&mut wb, &Katago::new());
    assert_eq!(wb.official_weight_source(STRONGEST).as_deref(), Some(format!("{MODELS}{STRONGEST}.bin.gz").as_str()));
    assert_eq!(wb.official_weight_source(B6).as_deref(), Some(format!("{MODELS}{B6}.txt.gz").as_str()), "the oldest networks are .txt.gz");
    assert_eq!(wb.official_weight_source("kata1-b40c256-not-listed"), None, "a network not in the list");
    // Rows the HTML parser would not give, as the list could hold them: each is refused.
    let listed = |name: &str, url: &str| r::RemoteWeight {
        name: name.into(),
        download_url: url.into(),
        published_at: "2026-01-01".into(),
        elo: String::new(),
        sha256: None,
        size_bytes: None,
        transformer: false,
        recommended: false,
        latest: false,
    };
    let id = wb.begin_remote_weights().unwrap();
    assert!(wb.complete_remote_weights(id, Ok(vec![
        listed("bad name", &format!("{MODELS}bad name.bin.gz")),
        listed("kata1-elsewhere", "https://katagotraining.org/networks/kata1-elsewhere.bin.gz"),
        listed("kata1-other", &format!("{MODELS}kata1-different.bin.gz")),
    ])));
    assert_eq!(wb.official_weight_source("bad name"), None, "a name that is no catalog file name");
    assert_eq!(wb.official_weight_source("kata1-elsewhere"), None, "an address outside the model folder");
    assert_eq!(wb.official_weight_source("kata1-other"), None, "an address of another file");
    assert_eq!(wb.official_weight_source(STRONGEST), None, "the list now loaded no longer has it");
}

#[test]
fn a_failed_list_load_says_why_and_keeps_the_last_list() {
    let (_d, mut wb) = fixture();
    load_list(&mut wb, &Offline);
    let view = wb.resource_snapshot();
    assert_eq!(view.remote_status, "AutoSetup.remoteUnavailable");
    assert!(view.remote_detail.contains("Connection refused"), "{}", view.remote_detail);
    assert!(table(&mut wb).is_empty());
    assert!(view.last_outcome.is_none(), "a list failure is shown on the page, not as a message box");
    load_list(&mut wb, &Katago::new());
    assert_eq!(wb.resource_snapshot().remote_detail, "");
    let loaded = table(&mut wb);
    load_list(&mut wb, &Fetch(b"maintenance page".to_vec()));
    let view = wb.resource_snapshot();
    assert_eq!(view.remote_status, "AutoSetup.remoteRefreshFailedCached");
    assert!(!view.remote_detail.is_empty());
    assert_eq!(table(&mut wb), loaded);
}

#[test]
fn a_listed_weight_is_installed_or_in_use_by_model_identity_wherever_the_weight_in_use_is() {
    let (d, mut wb) = fixture();
    let weights = wb.resource_store().weights_dir();
    // A renamed CNN network in the weights folder: its header names it.
    weight_file(&weights.join("my-b18.bin.gz"), B18);
    // Named after the latest network but its header names another one: not the latest.
    weight_file(&weights.join(format!("{LATEST}.bin.gz")), B6);
    // The weight in use, outside the weights folder; its header names only the architecture.
    let elsewhere = d.path().join("elsewhere").join(format!("{FEEDBACK}.bin.gz"));
    weight_file(&elsewhere, "b11c768h12nbt3tflrs-fson-silu");
    use_weight(&mut wb, &elsewhere);
    load_list(&mut wb, &Katago::new());
    let view = wb.resource_snapshot();
    let rows = table(&mut wb);
    assert!(view.recommendation.as_ref().unwrap().models.iter().any(|m| m.id == "b11-flagship"));
    let feedback = &row(&rows, FEEDBACK).unwrap().presence;
    assert_eq!(feedback.used_by, ["katago"]);
    assert_eq!(feedback.path.as_deref(), Some(elsewhere.to_str().unwrap()));
    let b18 = &row(&rows, B18).unwrap().presence;
    assert!(b18.used_by.is_empty());
    assert_eq!(b18.path.as_deref(), Some(weights.join("my-b18.bin.gz").to_str().unwrap()));
    assert_eq!(row(&rows, LATEST).unwrap().presence, Default::default());
    assert!(row(&rows, &card()).is_none(), "the card's weight is not a table row");
    assert_eq!(view.model_presence["b11-flagship"], Default::default());
    // An external copy of the card's 11B in use: the card's model is in use there.
    let copy = d.path().join("copy").join(format!("{}.bin.gz", card()));
    weight_file(&copy, "b11c768h12nbt3tflrs-fson-silu");
    use_weight(&mut wb, &copy);
    let view = wb.resource_snapshot();
    let card = &view.model_presence["b11-flagship"];
    assert_eq!(card.used_by, ["katago"]);
    assert_eq!(card.path.as_deref(), Some(copy.to_str().unwrap()));
    assert!(row(&table(&mut wb), FEEDBACK).unwrap().presence.used_by.is_empty());
}
/// A weight is in use when any local engine profile uses it, not only the default or running one;
/// a remote engine's files are on its host and do not count: an SSH engine, or a command starting
/// `ssh` or `plink`.
#[test]
fn a_weight_is_in_use_by_every_local_profile_whose_weight_it_is() {
    let (d, mut wb) = fixture();
    let b18 = wb.resource_store().weights_dir().join("my-b18.bin.gz");
    weight_file(&b18, B18);
    let elsewhere = d.path().join("elsewhere").join(format!("{FEEDBACK}.bin.gz"));
    weight_file(&elsewhere, "b11c768h12nbt3tflrs-fson-silu");
    let entry = |id: &str, weight: &Path, default: bool| EngineProfile {
        id: id.into(),
        name: id.into(),
        command: format!("katago gtp -model \"{}\" -config /c/gtp.cfg", weight.display()),
        is_default: default,
        ..Default::default()
    };
    let remote = EngineProfile {
        ssh: Some(Default::default()),
        ..entry("remote", &b18, false)
    };
    let external = |id: &str, launcher: &str| EngineProfile {
        id: id.into(),
        name: id.into(),
        command: format!("{launcher} go@host katago gtp -model /remote/{LATEST}.bin.gz -config /c/gtp.cfg"),
        ..Default::default()
    };
    wb.save_engine_settings(
        vec![
            entry("default", &elsewhere, true),
            entry("second", &b18, false),
            entry("third", &b18, false),
            remote,
            external("ssh", "ssh"),
            external("plink", "plink.exe -batch"),
        ],
        EngineStartup::Empty,
    )
    .unwrap();
    let inspect = wb.begin_resource_task(ResourceCommand::Inspect { refresh: false }).unwrap();
    run(&mut wb, &inspect, &Fetch(Vec::new()));
    load_list(&mut wb, &Katago::new());
    let rows = table(&mut wb);
    assert_eq!(row(&rows, B18).unwrap().presence.used_by, ["second", "third"]);
    assert_eq!(row(&rows, FEEDBACK).unwrap().presence.used_by, ["default"]);
    assert_eq!(row(&rows, LATEST).unwrap().presence, Default::default(), "a remote file is no file here");
    let users = wb.resource_snapshot().weight_users;
    assert_eq!(users[b18.to_str().unwrap()], ["second", "third"]);
    assert_eq!(users.len(), 2, "{users:?}");
}
/// The header of every local profile's weight is read on request, also one of a profile naming no
/// `-config` (which the performance list leaves out): a renamed network outside the weights folder
/// is then known as that network.
#[test]
fn every_profile_weight_header_is_read_so_a_renamed_network_is_in_use() {
    let (d, mut wb) = fixture();
    let first = d.path().join("first.bin.gz");
    weight_file(&first, B6);
    let renamed = d.path().join("elsewhere").join("favourite.bin.gz");
    weight_file(&renamed, B18);
    let entry = |id: &str, command: String, default: bool| EngineProfile {
        id: id.into(),
        name: id.into(),
        command,
        is_default: default,
        ..Default::default()
    };
    wb.save_engine_settings(
        vec![
            entry("default", format!("katago gtp -model {} -config /c/gtp.cfg", first.display()), true),
            entry("noConfig", format!("katago gtp -model {}", renamed.display()), false),
        ],
        EngineStartup::Empty,
    )
    .unwrap();
    let inspect = wb.begin_resource_task(ResourceCommand::Inspect { refresh: false }).unwrap();
    run(&mut wb, &inspect, &Fetch(Vec::new()));
    load_list(&mut wb, &Katago::new());
    // What the shell's off-lock refresh does: read each unread header, then record them.
    let unread = wb.unread_weight_headers();
    assert!(unread.contains(&renamed.display().to_string()), "{unread:?}");
    let headers = unread
        .iter()
        .filter_map(|p| Some((p.clone(), r::read_weight_model_name(Path::new(p))?)))
        .collect();
    wb.record_weight_headers(headers);
    assert!(!wb.unread_weight_headers().contains(&renamed.display().to_string()));
    assert_eq!(row(&table(&mut wb), B18).unwrap().presence.used_by, ["noConfig"]);
}
/// A profile naming a weight file that is gone still uses that network, but its path is never the
/// weight's file: the weights folder's copy is, while it is there (also once it was moved away
/// since the folder was last scanned), else a profile's copy that is there, and with none the
/// weight is not here (so the first-start guide downloads it).
#[test]
fn a_profile_weight_that_is_gone_is_in_use_but_never_the_weight_file() {
    let (d, mut wb) = fixture();
    let b18 = wb.resource_store().weights_dir().join("my-b18.bin.gz");
    weight_file(&b18, B18);
    let gone = |name: &str| d.path().join("moved").join(format!("{name}.bin.gz")).display().to_string();
    let entry = |id: &str, weight: String, default: bool| EngineProfile {
        id: id.into(),
        name: id.into(),
        command: format!("katago gtp -model {weight} -config /c/gtp.cfg"),
        is_default: default,
        ..Default::default()
    };
    wb.save_engine_settings(vec![entry("default", gone(B18), true), entry("card", gone(&card()), false)], EngineStartup::Empty)
        .unwrap();
    let inspect = wb.begin_resource_task(ResourceCommand::Inspect { refresh: false }).unwrap();
    run(&mut wb, &inspect, &Fetch(Vec::new()));
    load_list(&mut wb, &Katago::new());
    let listed = row(&table(&mut wb), B18).unwrap().presence.clone();
    assert_eq!(listed.used_by, ["default"]);
    assert_eq!(listed.path.as_deref(), Some(b18.to_str().unwrap()));
    let card = wb.resource_snapshot().model_presence["b11-flagship"].clone();
    assert_eq!(card.used_by, ["card"]);
    assert_eq!(card.path, None);

    let kept = d.path().join("kept").join(format!("{B18}.bin.gz"));
    weight_file(&kept, B18);
    wb.save_engine_settings(
        vec![entry("default", gone(B18), true), entry("kept", kept.display().to_string(), false)],
        EngineStartup::Empty,
    )
    .unwrap();
    assert_eq!(row(&table(&mut wb), B18).unwrap().presence.path.as_deref(), Some(b18.to_str().unwrap()));
    // Moved out of the weights folder; only the online list is loaded again, not the folder.
    std::fs::remove_file(&b18).unwrap();
    load_list(&mut wb, &Katago::new());
    let listed = row(&table(&mut wb), B18).unwrap().presence.clone();
    assert_eq!(listed.used_by, ["default", "kept"]);
    assert_eq!(listed.path.as_deref(), Some(kept.to_str().unwrap()));
}
/// 使用此权重 writes `-model` only: a managed profile whose command names none, or more than one,
/// stays a target of 使用此配置… but not of 使用此权重.
#[test]
fn a_setup_target_replaces_weights_only_when_its_command_names_one_model() {
    let (d, mut wb) = fixture();
    let (first, _) = targets(d.path(), &mut wb);
    let mut profiles = wb.config().engine.engines.clone();
    let managed = profiles[0].clone();
    let copy = |id: &str, command: &str| EngineProfile {
        id: id.into(),
        name: id.to_uppercase(),
        command: command.into(),
        is_default: false,
        ..managed.clone()
    };
    profiles.extend([
        copy("managedNoModel", "katago gtp -config /c.cfg"),
        copy("managedTwoModels", "katago gtp -model /a.bin.gz -model /b.bin.gz -config /c.cfg"),
    ]);
    wb.save_engine_settings(profiles, EngineStartup::Empty).unwrap();
    let listed: Vec<(String, bool)> = wb
        .resource_snapshot()
        .setup_targets
        .into_iter()
        .map(|t| (t.profile_id, t.replaces_weight))
        .collect();
    for (id, replaces) in [(first.as_str(), true), ("hand", true), ("bare", true), ("managedNoModel", false), ("managedTwoModels", false)] {
        assert!(listed.contains(&(id.to_string(), replaces)), "{id}: {listed:?}");
    }
}

/// A relative `-model` names the file the engine opens: resolved against the roots it starts from
/// (here the application's folder, not the current directory), the line left as written.
#[test]
fn a_relative_weight_in_use_is_the_file_the_engine_opens() {
    let (d, mut wb) = fixture();
    // A renamed CNN network: only its header names it.
    let file = d.path().join("weights").join("strong.bin.gz");
    weight_file(&file, B18);
    let command = "katago gtp -model weights/strong.bin.gz -config gtp.cfg";
    let profile = EngineProfile {
        id: "relative".into(),
        command: command.into(),
        is_default: true,
        ..Default::default()
    };
    wb.save_engine_settings(vec![profile], EngineStartup::Empty).unwrap();
    let inspect = wb.begin_resource_task(ResourceCommand::Inspect { refresh: false }).unwrap();
    run(&mut wb, &inspect, &Fetch(Vec::new()));
    load_list(&mut wb, &Katago::new());
    let setup = wb.resource_snapshot().current_setup;
    assert_eq!(setup.weight.as_deref(), Some(file.to_str().unwrap()));
    assert_eq!(setup.model_name.as_deref(), Some(B18));
    let b18 = row(&table(&mut wb), B18).unwrap().presence.clone();
    assert_eq!(b18.used_by, ["relative"], "{b18:?}");
    assert_eq!(b18.path.as_deref(), Some(file.to_str().unwrap()));
    assert_eq!(wb.config().engine.engines[0].command, command);
    // A file the engine would not find there stays as written.
    let missing = "katago gtp -model weights/absent.bin.gz -config gtp.cfg";
    let profile = EngineProfile {
        command: missing.into(),
        ..wb.config().engine.engines[0].clone()
    };
    wb.save_engine_settings(vec![profile], EngineStartup::Empty).unwrap();
    assert_eq!(wb.resource_snapshot().current_setup.weight.as_deref(), Some("weights/absent.bin.gz"));
}
#[cfg(unix)]
#[test]
fn an_unopenable_profile_path_does_not_hide_the_installed_file() {
    let (d, mut wb) = fixture();
    let installed = wb.resource_store().weights_dir().join(format!("{B18}.bin.gz"));
    let external = d.path().join("external copy").join(format!("{B18}.bin.gz"));
    weight_file(&installed, B18);
    weight_file(&external, B18);
    use_weight(&mut wb, &external);
    load_list(&mut wb, &Katago::new());
    let fallback = wb.config().engine.engines[0].clone();
    for suffix in ["/", "/."] {
        let invalid = EngineProfile {
            id: "invalid".into(),
            command: format!("katago gtp -model \"{}{suffix}\" -config /c/gtp.cfg", installed.display()),
            ..Default::default()
        };
        wb.save_engine_settings(vec![invalid, fallback.clone()], EngineStartup::Empty).unwrap();
        for rows in [wb.inspect().official_weights.unwrap(), table(&mut wb)] {
            let presence = &row(&rows, B18).unwrap().presence;
            assert_eq!(presence.used_by, ["invalid", "katago"]);
            assert_eq!(presence.path.as_deref(), installed.to_str(), "{suffix}");
        }
    }
    std::fs::remove_file(&installed).unwrap();
    assert_eq!(row(&table(&mut wb), B18).unwrap().presence.path.as_deref(), external.to_str());
}
#[test]
fn losing_an_unused_fallback_keeps_the_official_table_until_the_selected_file_changes() {
    let (d, mut wb) = fixture();
    let installed = wb.resource_store().weights_dir().join("local.bin.gz");
    let external = d.path().join("external copy").join(format!("{B18}.bin.gz"));
    weight_file(&installed, B18);
    weight_file(&external, B18);
    use_weight(&mut wb, &external);
    load_list(&mut wb, &Katago::new());
    let initial = table(&mut wb);
    assert_eq!(row(&initial, B18).unwrap().presence.path.as_deref(), installed.to_str());
    let job = model_job(&mut wb, b"model");
    std::fs::remove_file(&external).unwrap();
    assert!(wb.resource_progress(job.id, "downloading", 1, Some(10)));
    let progress = wb.view(false);
    assert_eq!(progress.resources.unwrap().task.unwrap().bytes, 1);
    assert_eq!(wb.inspect().official_weights.unwrap(), initial);
    assert!(progress.official_weights.is_none());
    std::fs::remove_file(&installed).unwrap();
    assert!(wb.resource_progress(job.id, "downloading", 2, Some(10)));
    let changed = wb.view(false).official_weights.unwrap();
    let presence = &row(&changed, B18).unwrap().presence;
    assert_eq!(presence.used_by, ["katago"]);
    assert_eq!(presence.path, None);
}
#[test]
fn inspecting_weight_copies_leaves_the_card_and_official_row_for_the_next_update() {
    let (d, mut wb) = fixture();
    let name = card();
    let installed = wb.resource_store().weights_dir().join("local.bin.gz");
    let external = d.path().join("external copy").join(format!("{name}.bin.gz"));
    weight_file(&installed, &name);
    weight_file(&external, &name);
    use_weight(&mut wb, &external);
    load_list(&mut wb, &Katago::marking(&name, LATEST));
    let card_id = r::Catalog::embedded().unwrap().default_model_id;
    let check = |view: lizzie_core::api::WorkbenchView, path: Option<&Path>| {
        let resources = view.resources.unwrap();
        let presence = &resources.model_presence[&card_id];
        assert_eq!(presence.used_by, ["katago"]);
        assert_eq!(presence.path.as_deref().map(Path::new), path);
        assert_eq!(&row(&view.official_weights.unwrap(), &name).unwrap().presence, presence);
    };
    check(wb.inspect(), Some(&installed));
    check(wb.view(false), Some(&installed));

    // Progress alone keeps the table. Losing either copy changes it even without a list reload.
    let job = model_job(&mut wb, b"model");
    assert!(wb.resource_progress(job.id, "downloading", 1, Some(10)));
    let progress = wb.view(false);
    assert_eq!(progress.resources.unwrap().task.unwrap().bytes, 1);
    assert!(progress.official_weights.is_none());
    std::fs::remove_file(&installed).unwrap();
    assert!(wb.resource_progress(job.id, "downloading", 2, Some(10)));
    check(wb.view(false), Some(&external));
    std::fs::remove_file(&external).unwrap();
    assert!(wb.resource_progress(job.id, "downloading", 3, Some(10)));
    check(wb.inspect(), None);
    check(wb.view(false), None);
}
/// The card knows the renamed copy by digest. The latest row has no digest and can only
/// identify the copy with the official filename: the Transformer header names a family.
#[test]
fn the_official_row_tracks_its_copy_even_when_the_card_switches_to_another() {
    let (d, mut wb) = fixture();
    let name = card();
    let catalog = r::Catalog::embedded().unwrap();
    let card_id = &catalog.default_model_id;
    let store = wb.resource_store();
    let renamed = store.weights_dir().join("a-renamed.bin.gz");
    let original = store.weights_dir().join(format!("{name}.bin.gz"));
    let away = d.path().join("away.bin.gz");
    weight_file(&renamed, "b11c768h12nbt3tflrs-fson-silu");
    std::fs::copy(&renamed, &original).unwrap();
    // Supply the receipt identity that a verified download gives the first copy.
    store.register_weight(&catalog, &r::Downloaded {
        path: renamed.clone(),
        size: std::fs::metadata(&renamed).unwrap().len(),
        reused: false,
        sha256: catalog.model(card_id).unwrap().sha256.clone(),
    }).unwrap();
    let inspect = wb.begin_resource_task(ResourceCommand::Inspect { refresh: false }).unwrap();
    run(&mut wb, &inspect, &Fetch(Vec::new()));
    load_list(&mut wb, &Katago::marking(STRONGEST, &name));
    std::fs::rename(&renamed, &away).unwrap();
    let first = wb.view(true);
    assert_eq!(first.resources.unwrap().model_presence[card_id].path.as_deref(), original.to_str());
    let rows = first.official_weights.unwrap();
    assert_eq!(row(&rows, &name).unwrap().presence.path.as_deref(), original.to_str());

    let job = model_job(&mut wb, b"model");
    std::fs::rename(&away, &renamed).unwrap();
    assert!(wb.resource_progress(job.id, "downloading", 1, Some(10)));
    assert_eq!(wb.inspect().official_weights.unwrap(), rows);
    let progress = wb.view(false);
    let resources = progress.resources.unwrap();
    assert_eq!(resources.task.unwrap().bytes, 1);
    assert_eq!(resources.model_presence[card_id].path.as_deref(), renamed.to_str());
    assert!(progress.official_weights.is_none());

    std::fs::remove_file(&original).unwrap();
    assert!(wb.resource_progress(job.id, "downloading", 2, Some(10)));
    let changed = wb.view(false);
    assert_eq!(changed.resources.unwrap().model_presence[card_id].path.as_deref(), renamed.to_str());
    assert_eq!(row(&changed.official_weights.unwrap(), &name).unwrap().presence.path, None);
}
#[test]
fn losing_a_card_only_copy_does_not_resend_the_official_table() {
    let (d, mut wb) = fixture();
    let name = card();
    let installed = wb.resource_store().weights_dir().join("local.bin.gz");
    let external = d.path().join("external copy").join(format!("{name}.bin.gz"));
    weight_file(&installed, &name);
    weight_file(&external, &name);
    use_weight(&mut wb, &external);
    load_list(&mut wb, &Katago::new());
    let card_id = r::Catalog::embedded().unwrap().default_model_id;
    let first = wb.view(false);
    assert!(row(&first.official_weights.unwrap(), &name).is_none());
    assert_eq!(first.resources.unwrap().model_presence[&card_id].path.as_deref(), installed.to_str());

    let job = model_job(&mut wb, b"model");
    std::fs::remove_file(&installed).unwrap();
    assert!(wb.resource_progress(job.id, "downloading", 1, Some(10)));
    let progress = wb.view(false);
    let resources = progress.resources.unwrap();
    assert_eq!(resources.task.unwrap().bytes, 1);
    assert_eq!(resources.model_presence[&card_id].path.as_deref(), external.to_str());
    assert!(progress.official_weights.is_none());
}
#[test]
fn task_progress_does_not_resend_the_official_table() {
    let (_d, mut wb) = fixture();
    load_list(&mut wb, &Katago::new());
    let first = wb.view(false);
    assert!(first.resources.is_some());
    assert_eq!(first.official_weights.map(|t| t.len()), Some(6), "a loaded list is sent once");
    let job = package_job(&mut wb, b"archive");
    for bytes in [1, 2, 3] {
        assert!(wb.resource_progress(job.id, "downloading", bytes, Some(10)));
        let view = wb.view(false);
        assert!(view.resources.is_some_and(|r| r.task.is_some_and(|t| t.bytes == bytes)), "progress is sent");
        assert!(view.official_weights.is_none(), "an unchanged table is not sent with progress");
    }
    assert!(wb.view(true).official_weights.is_some(), "a full view carries the table");
    // A changed list goes again.
    load_list(&mut wb, &Katago::new());
    assert!(wb.view(false).official_weights.is_some());
}

/// A failed task says which operation it was. A failure with a message of its own shows no
/// second line: the core's wording of it is in the log only.
#[test]
fn a_failed_import_names_its_operation_and_keeps_the_core_wording_in_the_log() {
    use lizzie_core::api::ResourceOperation;
    let (directory, mut wb) = fixture();
    let file = |name: &str| {
        let path = directory.path().join(name);
        std::fs::write(&path, b"not a model").unwrap();
        Some(path.to_string_lossy().into_owned())
    };
    let cases = [
        (
            ResourceCommand::ImportWeight { path: file("weights.zip") },
            ResourceOperation::ImportWeight,
            "AutoSetup.weightUnsupported",
        ),
        (
            ResourceCommand::ImportHumanSlModel { path: file("human.zip") },
            ResourceOperation::ImportHumanSlModel,
            "AutoSetup.importHumanSlModelInvalid",
        ),
    ];
    for (command, operation, key) in cases {
        wb.take_logs();
        let job = wb.begin_resource_task(command).unwrap();
        run(&mut wb, &job, &Fetch(Vec::new()));
        let outcome = wb.resource_snapshot().last_outcome.unwrap();
        assert_eq!(
            (outcome.status.as_str(), outcome.operation, outcome.message_key.as_str(), outcome.detail.as_str()),
            ("failed", operation, key, "")
        );
        let said = format!("resource task {} failed: {key} ", job.id);
        let logs = wb.take_logs();
        assert!(logs.iter().any(|l| l.warn && l.text.len() > said.len() && l.text.starts_with(&said)), "{key}");
    }
}

/// An engine whose `version` run ends with this exit status (none when it timed out) and this
/// error output.
struct Fails(Option<i32>, String);
impl r::Probe for Fails {
    fn run(&self, _: &str, _: &[String], _: Duration) -> io::Result<r::ProbeOutput> {
        Ok(r::ProbeOutput {
            exit_code: self.0,
            stderr: self.1.clone(),
            timed_out: self.0.is_none(),
            ..Default::default()
        })
    }
    fn read_file(&self, _: &Path) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::NotFound.into())
    }
    fn list_dir(&self, _: &Path) -> io::Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }
    fn env_var(&self, _: &str) -> Option<String> {
        None
    }
}

/// An engine check that fails says why with a message of its own, so the outcome shows no second
/// line: what the engine printed is in the warning log, without personal paths, and stays on the
/// check.
#[test]
fn a_failed_engine_check_keeps_what_the_engine_printed_in_the_log() {
    use lizzie_core::api::ResourceOperation;
    let (d, mut wb) = fixture();
    let c = choice(d.path(), None);
    let target = lizzie_core::api::ResourceEngineChoice {
        asset_id: c.asset_id,
        executable: c.executable.to_string_lossy().into_owned(),
        config: c.config.to_string_lossy().into_owned(),
        backend: None,
        update_profile_id: None,
    };
    let cases = [
        (Some(139), "Segmentation fault", "AutoSetup.validationStartFailed"),
        (None, "still loading the model", "AutoSetup.validationTimedOut"),
        (Some(126), "cannot execute binary file: Exec format error", "AutoSetup.validationWrongArchitecture"),
        (Some(127), "error while loading shared libraries: libzip.so.5", "AutoSetup.validationMissingDependency"),
    ];
    for (exit, printed, key) in cases {
        wb.take_logs();
        let job = wb
            .begin_resource_task(ResourceCommand::Verify { target: target.clone(), weight: None })
            .unwrap();
        let engine = Fails(exit, format!("{printed} /home/someone/katago/default_gtp.cfg"));
        let result = run_resource_job(&job, &Fetch(Vec::new()), &engine, |_, _, _| {});
        assert!(wb.complete_resource_task(job.id, result));
        let view = wb.resource_snapshot();
        let outcome = view.last_outcome.unwrap();
        assert_eq!(
            (outcome.status.as_str(), outcome.operation, outcome.message_key.as_str(), outcome.detail.as_str()),
            ("failed", ResourceOperation::Verify, key, "")
        );
        let said = format!("resource task {} failed: {key} {printed} [path-or-url]", job.id);
        let logs = wb.take_logs();
        assert!(logs.iter().any(|l| l.warn && l.text == said), "{key}: {:?}", logs.iter().map(|l| &l.text).collect::<Vec<_>>());
        assert_eq!(view.verification.unwrap().detail, format!("{printed} [path-or-url]"), "{key}");
    }
}

/// 导入自定义权重 refuses a file that is no weight by its name (an archive, no extension, an unknown
/// extension) with a key the interface words in its own language and no English detail; the three
/// weight formats are still taken.
#[test]
fn weight_import_refuses_unsupported_files_with_a_stable_key() {
    let (directory, mut wb) = fixture();
    let import = |wb: &mut Workbench, name: &str| {
        let file = directory.path().join(name);
        std::fs::write(&file, b"weight bytes").unwrap();
        let job = wb
            .begin_resource_task(ResourceCommand::ImportWeight {
                path: Some(file.to_string_lossy().into_owned()),
            })
            .unwrap();
        run(wb, &job, &Fetch(Vec::new()));
        wb.resource_snapshot().last_outcome.unwrap()
    };
    for name in ["weights.zip", "weights", "weights.pt"] {
        let outcome = import(&mut wb, name);
        assert_eq!(
            (outcome.status.as_str(), outcome.message_key.as_str(), outcome.detail.as_str()),
            ("failed", "AutoSetup.weightUnsupported", ""),
            "{name}"
        );
    }
    for name in ["custom.bin.gz", "custom.txt.gz", "custom.onnx"] {
        assert_eq!(import(&mut wb, name).message_key, "AutoSetup.importWeightDone", "{name}");
    }
    let imported = wb.resource_store().inventory().unwrap().weights;
    assert_eq!(imported.len(), 3, "only the three weights were copied: {imported:?}");
}

#[test]
fn import_and_cache_cleanup_have_specific_completion_messages() {
    let (directory, mut wb) = fixture();
    let weight = directory.path().join("custom.bin.gz");
    std::fs::write(&weight, b"user supplied model").unwrap();
    let import = wb
        .begin_resource_task(ResourceCommand::ImportWeight {
            path: Some(weight.to_string_lossy().into_owned()),
        })
        .unwrap();
    run(&mut wb, &import, &Fetch(Vec::new()));
    assert_eq!(
        wb.resource_snapshot().last_outcome.unwrap().message_key,
        "AutoSetup.importWeightDone"
    );
    let cache = wb.resource_store().runtime_downloads_dir();
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join("installer.zip"), b"cached").unwrap();
    let clean = wb
        .begin_resource_task(ResourceCommand::CleanNvidiaCache { confirmed: true })
        .unwrap();
    assert_eq!(wb.resource_snapshot().task.unwrap().phase, "cleaning", "a cleanup is not named an install");
    run(&mut wb, &clean, &Fetch(Vec::new()));
    let outcome = wb.resource_snapshot().last_outcome.unwrap();
    assert_eq!(outcome.message_key, "AutoSetup.cleanTensorRtCacheDone");
    assert_eq!(outcome.detail, "6 bytes");
}

/// A local stand-in for NVIDIA's download server: the two redistrib manifests, and `archive` for
/// any package. It records what was asked for; the next request for a URL in `intercepted` is
/// intercepted.
struct NvidiaSource {
    cuda: String,
    cudnn: String,
    archive: Vec<u8>,
    asked: std::sync::Mutex<Vec<String>>,
    intercepted: std::sync::Mutex<Vec<&'static str>>,
}
impl r::Fetch for NvidiaSource {
    fn get(&self, url: &str, start: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        self.asked.lock().unwrap().push(url.into());
        let mut intercepted = self.intercepted.lock().unwrap();
        if let Some(i) = intercepted.iter().position(|u| *u == url) {
            intercepted.remove(i);
            return Err(r::ResourceError::Intercepted("received corrupt message of type InvalidContentType".into()));
        }
        let body = match url {
            r::CUDA_MANIFEST_URL => self.cuda.as_bytes(),
            r::CUDNN_MANIFEST_URL => self.cudnn.as_bytes(),
            _ => &self.archive,
        };
        let offset = start.unwrap_or(0) as usize;
        Ok(r::FetchResponse {
            status: if offset == 0 { 200 } else { 206 },
            total_length: Some(body.len() as u64),
            content_type: None,
            content_range: (offset > 0).then(|| r::ContentRange {
                start: offset as u64,
                end: body.len() as u64 - 1,
                total: body.len() as u64,
            }),
            body: Box::new(Cursor::new(body[offset..].to_vec())),
        })
    }
}
impl NvidiaSource {
    /// Manifests naming the versions and digests of Java's `NvidiaRuntimePins`, with `change`
    /// applied to the entry of one package.
    fn new(archive: Vec<u8>, change: impl Fn(&str, &mut serde_json::Value)) -> NvidiaSource {
        let entry = |key: &str, version: &str, sha256: &str| {
            let file = serde_json::json!({"relative_path": format!("{key}/windows-x86_64/{key}-archive.zip"), "sha256": sha256, "size": archive.len()});
            let platform = if key == "cudnn" {
                serde_json::json!({ "cuda12": file })
            } else {
                file
            };
            let mut entry = serde_json::json!({ "version": version, "windows-x86_64": platform });
            change(key, &mut entry);
            entry
        };
        let cuda = serde_json::json!({
            "cuda_cudart": entry("cuda_cudart", "12.8.57", "2c7aa62a195d79229d4381c8bd0174a30502cf3d8124c6e94ee50a7fc8a1e9f4"),
            "libcublas": entry("libcublas", "12.8.3.14", "a2f990cf61f0086d942632f2455727240baa9378c2e9fa2bdda56ef81f6cf8ad"),
            "libnvjitlink": entry("libnvjitlink", "12.8.61", "8258afaadbd9744d87070525067c497041dd52c6b22d11ba7297421fc8f6f39d"),
            "cuda_nvrtc": entry("cuda_nvrtc", "12.8.61", "e43603b09f8a52d681ceb814c00b655af19da53692ab91671dabbf8071c8f93d"),
        });
        let cudnn = serde_json::json!({
            "cudnn": entry("cudnn", "9.8.0.87", "d8a23705e3884b137b7e05449fb2b61bfa524e7cfc3fda80743d633f423c6ce4"),
        });
        NvidiaSource {
            cuda: cuda.to_string(),
            cudnn: cudnn.to_string(),
            archive,
            asked: Default::default(),
            intercepted: Default::default(),
        }
    }
    fn archives_asked(&self) -> Vec<String> {
        let manifests = [r::CUDA_MANIFEST_URL, r::CUDNN_MANIFEST_URL];
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|u| !manifests.contains(&u.as_str()))
            .cloned()
            .collect()
    }
}
/// Detects the machine as Windows, where the NVIDIA runtime applies.
fn detect_windows(wb: &mut Workbench) {
    let inspect = wb
        .begin_resource_task(ResourceCommand::Inspect { refresh: false })
        .unwrap();
    let machine = r::MachineFacts {
        os: "windows".into(),
        arch: "x86_64".into(),
        ..Default::default()
    };
    assert!(wb.complete_resource_task(
        inspect.id,
        Ok(lizzie_core::workbench::ResourceCompletion {
            machine: Some(machine),
            ..Default::default()
        })
    ));
}

#[test]
fn windows_recommendations_follow_runtime_changes_without_redetecting_hardware() {
    use lizzie_core::engine::diagnosis::HostSystem;
    use r::MissingDependency::{NvidiaGpu, TensorRtRuntime, WindowsNvidiaRuntime};

    let (dir, mut wb) = fixture();
    detect_windows(&mut wb);
    let host = || HostSystem {
        os: "windows".into(),
        loader_dirs: vec![dir.path().into()],
        ..Default::default()
    };
    let check = |wb: &Workbench, shared: bool, trt: bool| {
        let snapshot = wb.resource_snapshot();
        let options = snapshot.recommendation.unwrap().packages;
        for (id, needs_trt) in [("windows-nvidia", false), ("windows-tensorrt", true)] {
            let missing = &options.iter().find(|p| p.asset_id == id).unwrap().missing_dependencies;
            assert_eq!(missing.contains(&WindowsNvidiaRuntime), shared, "{id}");
            assert_eq!(missing.contains(&TensorRtRuntime), needs_trt && trt, "{id}");
            assert!(missing.contains(&NvidiaGpu), "keep missing hardware visible");
        }
    };
    wb.set_host_system(host());
    check(&wb, true, true);
    for file in r::windows_nvidia_runtime_files("cuda") {
        std::fs::write(dir.path().join(file), []).unwrap();
    }
    wb.set_host_system(host());
    check(&wb, false, true);
    let managed = wb.resource_store().runtime_dir();
    std::fs::create_dir_all(&managed).unwrap();
    for file in ["nvinfer_10.dll", "nvinfer_plugin_10.dll", "nvonnxparser_10.dll"] {
        std::fs::write(managed.join(file), []).unwrap();
    }
    wb.set_host_system(host());
    check(&wb, false, false);
    std::fs::remove_file(dir.path().join("cudart64_12.dll")).unwrap();
    wb.set_host_system(host());
    check(&wb, true, false);
}

fn nvidia_runtime_job(wb: &mut Workbench) -> ResourceJob {
    wb.begin_resource_task(ResourceCommand::Download {
        item: ResourceItem::NvidiaRuntime {
            backend: "cuda".into(),
            confirmed: true,
        },
    })
    .unwrap()
}
/// Installs the CUDA runtime on a machine detected as Windows, from `source`.
fn install_nvidia_runtime(wb: &mut Workbench, source: &NvidiaSource) -> lizzie_core::api::ResourceOutcome {
    detect_windows(wb);
    let job = nvidia_runtime_job(wb);
    run(wb, &job, source);
    wb.resource_snapshot().last_outcome.unwrap()
}
/// Every file under the NVIDIA runtime directory, downloads included.
fn runtime_files(wb: &Workbench) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(&wb.resource_store().runtime_dir(), &mut files);
    files
}
/// `source`'s archives arrive through a [`CancelRead`]: the user stops during the first one.
struct StoppedInArchive {
    source: NvidiaSource,
    cancel: Arc<AtomicBool>,
}
impl r::Fetch for StoppedInArchive {
    fn get(&self, url: &str, start: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        let mut response = self.source.get(url, start)?;
        if url != r::CUDA_MANIFEST_URL && url != r::CUDNN_MANIFEST_URL {
            let mut bytes = Vec::new();
            response.body.read_to_end(&mut bytes)?;
            response.body = Box::new(CancelRead {
                bytes: Cursor::new(bytes),
                cancel: self.cancel.clone(),
                reads: 0,
            });
        }
        Ok(response)
    }
}

#[test]
fn a_stopped_nvidia_download_counts_what_it_kept_as_cache_at_once() {
    let (_d, mut wb) = fixture();
    detect_windows(&mut wb);
    let job = nvidia_runtime_job(&mut wb);
    let fetch = StoppedInArchive {
        source: NvidiaSource::new(vec![7; 4096], |_, _| {}),
        cancel: job.cancel.clone(),
    };
    run(&mut wb, &job, &fetch);
    assert_eq!(wb.resource_snapshot().last_outcome.unwrap().status, "cancelled");
    let kept = wb.resource_store().runtime_cache_size().unwrap();
    assert!(kept > 0, "the part of the archive is kept to resume");
    // 清理 TensorRT 缓存 is usable without checking the machine again.
    let cache: Vec<u64> = wb
        .resource_snapshot()
        .acceleration
        .iter()
        .filter(|row| matches!(row.backend.as_str(), "cuda" | "tensorrt"))
        .map(|row| row.cache_bytes)
        .collect();
    assert_eq!(cache, [kept, kept]);
}

#[test]
fn nvidia_runtime_trusts_only_the_built_in_versions_and_digests() {
    // Manifests that name another digest for a package (NVIDIA's metadata changed or was tampered
    // with): refused with the expected values before any archive is downloaded.
    let (_d, mut wb) = fixture();
    let source = NvidiaSource::new(b"archive".to_vec(), |key, entry| {
        if key == "libcublas" {
            entry["windows-x86_64"]["sha256"] = "0".repeat(64).into();
        }
    });
    let outcome = install_nvidia_runtime(&mut wb, &source);
    // The general failure keeps the core's (sanitized) wording as its second line.
    assert_eq!(
        (outcome.status.as_str(), outcome.operation, outcome.message_key.as_str()),
        ("failed", lizzie_core::api::ResourceOperation::Download, "AutoSetup.failed")
    );
    assert!(
        outcome.detail.contains(
            "Unexpected NVIDIA libcublas metadata; expected version 12.8.3.14 and SHA-256 a2f990cf61f0086d942632f2455727240baa9378c2e9fa2bdda56ef81f6cf8ad"
        ),
        "{}",
        outcome.detail
    );
    assert!(source.archives_asked().is_empty());
    assert_eq!(runtime_files(&wb), Vec::<PathBuf>::new());

    // Manifests naming the built-in values: each archive is downloaded against them, so one whose
    // content is not the pinned package is refused as a checksum failure and nothing is installed.
    let (_d, mut wb) = fixture();
    let source = NvidiaSource::new(b"not the NVIDIA archive".to_vec(), |_, _| {});
    wb.take_logs();
    let outcome = install_nvidia_runtime(&mut wb, &source);
    assert_eq!(
        (outcome.status.as_str(), outcome.message_key.as_str(), outcome.detail.as_str()),
        ("failed", "AutoSetup.packageChecksumFailed", "")
    );
    assert!(wb
        .take_logs()
        .iter()
        .any(|l| l.warn && l.text.contains("2c7aa62a195d79229d4381c8bd0174a30502cf3d8124c6e94ee50a7fc8a1e9f4")));
    assert_eq!(
        source.archives_asked(),
        ["https://developer.download.nvidia.com/compute/cuda/redist/cuda_cudart/windows-x86_64/cuda_cudart-archive.zip"]
    );
    assert_eq!(
        runtime_files(&wb),
        Vec::<PathBuf>::new(),
        "nothing installed and no refused archive kept"
    );
}
/// The manifests are requests of the download too: an intercepted one is made again, and the
/// runtime goes on to its archives.
#[test]
fn nvidia_runtime_manifests_are_requested_again_when_intercepted() {
    let (_d, mut wb) = fixture();
    let source = NvidiaSource::new(b"not the NVIDIA archive".to_vec(), |_, _| {});
    *source.intercepted.lock().unwrap() = vec![r::CUDA_MANIFEST_URL, r::CUDNN_MANIFEST_URL];
    let outcome = install_nvidia_runtime(&mut wb, &source);
    // Past the manifests: the first archive is downloaded and refused for its content.
    assert_eq!((outcome.status.as_str(), outcome.message_key.as_str()), ("failed", "AutoSetup.packageChecksumFailed"));
    let asked = source.asked.lock().unwrap().clone();
    for manifest in [r::CUDA_MANIFEST_URL, r::CUDNN_MANIFEST_URL] {
        assert_eq!(asked.iter().filter(|u| *u == manifest).count(), 2, "{asked:?}");
    }
}

struct NoFetch;
impl r::Fetch for NoFetch {
    fn get(&self, _: &str, _: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        panic!("an installed valid HumanSL model must not contact the network")
    }
}

#[test]
fn humansl_official_digest_failure_is_missing_and_import_leaves_nothing_installed() {
    use lizzie_core::api::HumanSlModelStatus;
    let (dir, mut wb) = fixture();
    let official = r::Catalog::embedded().unwrap().model("humansl-b18c384nbt-v0").unwrap().clone();
    let source = dir.path().join(&official.file_name);
    std::fs::File::create(&source).unwrap().set_len(official.size_bytes).unwrap();
    let destination = wb.resource_store().human_sl_models_dir();
    std::fs::create_dir_all(&destination).unwrap();
    let broken = destination.join(&official.file_name);
    std::fs::File::create(&broken).unwrap().set_len(official.size_bytes).unwrap();
    assert_eq!(wb.view(false).settings.human_sl.model.status, HumanSlModelStatus::Missing);
    std::fs::remove_file(&broken).unwrap();
    let job = wb.begin_resource_task(ResourceCommand::ImportHumanSlModel {
        path: Some(source.to_string_lossy().into_owned()),
    }).unwrap();
    run(&mut wb, &job, &NoFetch);
    assert_eq!(wb.resource_snapshot().last_outcome.unwrap().message_key, "AutoSetup.humanSlModelChecksumFailed");
    assert!(wb.config().human_sl.model_path.is_none());
    assert_eq!(std::fs::read_dir(destination).unwrap().count(), 0);
}

#[test]
fn humansl_custom_model_import_is_unique_persisted_and_not_an_analysis_weight() {
    use lizzie_core::api::HumanSlModelStatus;
    let (dir, mut wb) = fixture();
    let source = dir.path().join("custom.txt.gz");
    std::fs::File::create(&source).unwrap().set_len(1024 * 1024 + 1).unwrap();
    for name in ["custom.txt.gz", "custom_1.txt.gz"] {
        let job = wb.begin_resource_task(ResourceCommand::ImportHumanSlModel {
            path: Some(source.to_string_lossy().into_owned()),
        }).unwrap();
        run(&mut wb, &job, &NoFetch);
        let path = wb.resource_store().human_sl_models_dir().join(name);
        assert_eq!(wb.config().human_sl.model_path.as_deref().map(Path::new), Some(path.as_path()));
        assert_eq!(wb.view(false).settings.human_sl.model.status, HumanSlModelStatus::Installed);
    }
    let snapshot = wb.resource_snapshot();
    assert!(snapshot.models.iter().all(|m| m.analysis && m.id != "humansl-b18c384nbt-v0"));
    assert!(!snapshot.model_presence.contains_key("humansl-b18c384nbt-v0"));
    assert!(snapshot.inventory.weights.is_empty());
    let expected = wb.config().human_sl.clone();
    drop(wb);
    let reopened = Workbench::new(
        Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data")),
        None, Box::new(NoLaunch), vec![dir.path().into()],
    );
    assert_eq!(reopened.config().human_sl, expected);
}

#[test]
fn humansl_valid_installed_download_reuses_without_network_and_integrity_failures_clean_parts() {
    let (_dir, mut wb) = fixture();
    let bytes = b"fixture HumanSL model".to_vec();
    let mut job = wb.begin_resource_task(ResourceCommand::Download { item: ResourceItem::HumanSlModel }).unwrap();
    let model = job.catalog.models.get_mut("humansl-b18c384nbt-v0").unwrap();
    model.size_bytes = bytes.len() as u64;
    model.sha256 = digest(&bytes);
    let name = model.file_name.clone();
    let folder = job.store.human_sl_models_dir();
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(&name), &bytes).unwrap();
    run(&mut wb, &job, &NoFetch);
    assert_eq!(wb.config().human_sl.model_path.as_deref().map(Path::new), Some(folder.join(&name).as_path()));
    for (bad_bytes, key) in [
        (vec![0; bytes.len()], "AutoSetup.humanSlModelChecksumFailed"),
        (vec![0; bytes.len() - 1], "AutoSetup.humanSlModelIncomplete"),
    ] {
        std::fs::remove_file(folder.join(&name)).unwrap();
        let mut next = wb.begin_resource_task(ResourceCommand::Download { item: ResourceItem::HumanSlModel }).unwrap();
        next.catalog = job.catalog.clone();
        run(&mut wb, &next, &Fetch(bad_bytes));
        assert_eq!(wb.resource_snapshot().last_outcome.unwrap().message_key, key);
        assert!(!folder.join(format!("{name}.part")).exists());
        assert!(!folder.join(&name).exists());
        // The committed reference is not silently replaced on a failed acquisition.
        assert!(wb.config().human_sl.model_path.is_some());
        std::fs::write(folder.join(&name), &bytes).unwrap();
    }
}

#[test]
fn humansl_download_uses_resource_busy_and_cancellation_contract() {
    let (_dir, mut wb) = fixture();
    let mut job = wb.begin_resource_task(ResourceCommand::Download { item: ResourceItem::HumanSlModel }).unwrap();
    assert!(wb.begin_resource_task(ResourceCommand::Inspect { refresh: false }).is_err());
    let model = job.catalog.models.get_mut("humansl-b18c384nbt-v0").unwrap();
    let bytes = vec![0; 1024];
    model.size_bytes = bytes.len() as u64;
    model.sha256 = digest(&bytes);
    run(&mut wb, &job, &CancelFetch { bytes, cancel: job.cancel.clone() });
    assert_eq!(wb.resource_snapshot().last_outcome.unwrap().status, "cancelled");
    assert!(wb.config().human_sl.model_path.is_none());
}
/// Serves HumanSL at its KataGo address and on the website mirror stand-in, each with the bytes
/// given (`None`: not found), and keeps every address asked for.
struct HumanSlHomes {
    katago: Option<Vec<u8>>,
    mirror: Option<Vec<u8>>,
    asked: Mutex<Vec<String>>,
}
impl r::Fetch for HumanSlHomes {
    fn get(&self, url: &str, start: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        self.asked.lock().unwrap().push(url.into());
        let bytes = if url.starts_with("https://r2.test/") {
            &self.mirror
        } else if url.starts_with("https://media.katagotraining.org/") {
            &self.katago
        } else {
            panic!("HumanSL asked for at {url}");
        };
        match bytes {
            Some(bytes) => Fetch(bytes.clone()).get(url, start),
            None => Err(r::ResourceError::Http(404)),
        }
    }
}
/// HumanSL comes from its KataGo address alone until the website mirror's copy is approved; from
/// then on the copy is a second official address whatever 下载源 says (HumanSL is not on GitHub,
/// so no accelerator is put before it): it delivers the model when KataGo cannot, and a copy that
/// is not the model gives way to KataGo, each checked against the same size and SHA-256. Other
/// weights never go to the mirror.
#[test]
fn humansl_takes_the_website_mirror_copy_once_approved_and_keeps_its_katago_address() {
    let (_dir, mut wb) = fixture();
    let bytes = b"fixture HumanSL model".to_vec();
    let mirrored = "https://r2.test/models/humansl/b18c384nbt-humanv0.bin.gz";
    let download = |wb: &mut Workbench, katago: Option<&[u8]>, mirror: Option<&[u8]>| {
        let mut job = wb.begin_resource_task(ResourceCommand::Download { item: ResourceItem::HumanSlModel }).unwrap();
        let model = job.catalog.models.get_mut("humansl-b18c384nbt-v0").unwrap();
        model.size_bytes = bytes.len() as u64;
        model.sha256 = digest(&bytes);
        let file = job.store.human_sl_models_dir().join(&model.file_name);
        let _ = std::fs::remove_file(&file);
        let fetch = HumanSlHomes { katago: katago.map(<[u8]>::to_vec), mirror: mirror.map(<[u8]>::to_vec), asked: Mutex::default() };
        run(wb, &job, &fetch);
        assert_eq!(std::fs::read(&file).unwrap(), bytes, "{:?}", wb.resource_snapshot().last_outcome);
        assert_eq!(wb.config().human_sl.model_path.as_deref().map(Path::new), Some(file.as_path()));
        fetch.asked.into_inner().unwrap()
    };
    let asked = download(&mut wb, Some(&bytes), Some(&bytes));
    assert!(asked.iter().all(|url| !url.starts_with("https://r2.test/")), "not approved: {asked:?}");

    wb.set_project_mirror(r::ProjectMirror { root: "https://r2.test/".into(), releases: false, human_sl: true });
    let bad = vec![b'x'; bytes.len()];
    for (source, prefix) in [
        (DownloadSource::Auto, ""),
        (DownloadSource::GithubOnly, ""),
        (DownloadSource::Custom, "https://acc.test/"),
    ] {
        choose(&mut wb, source.clone(), prefix);
        let asked = download(&mut wb, None, Some(&bytes));
        assert!(asked.iter().any(|url| url == mirrored), "{source:?}: {asked:?}");
        let asked = download(&mut wb, Some(&bytes), Some(&bad));
        assert!(asked.iter().any(|url| url == mirrored), "{source:?}: {asked:?}");
    }

    choose(&mut wb, DownloadSource::Auto, "");
    wb.set_project_mirror(r::ProjectMirror { root: "https://r2.test/".into(), releases: true, human_sl: true });
    let weight = archive();
    let job = model_job(&mut wb, &weight);
    let fetch = ByAddress(weight, Mutex::default());
    run(&mut wb, &job, &fetch);
    let asked = fetch.1.into_inner().unwrap();
    assert!(!asked.is_empty() && asked.iter().all(|(url, _)| !url.starts_with("https://r2.test/")), "{asked:?}");
}

#[test]
fn humansl_settings_normalize_and_corrupt_fields_do_not_drop_the_config() {
    use lizzie_core::humansl::{CoachLevel, Pace};
    use lizzie_core::settings::{Config, HumanSlTrainingSettings, PlayerColor, TrainingMode};
    let config: Config = serde_json::from_value(serde_json::json!({
        "humanSl": { "modelPath": 4, "advancedVisible": "broken", "training": {
            "mode": "FUTURE", "opponent": "UNKNOWN", "danRank": false, "rank": 99,
            "playerColor": "PURPLE", "moveTimeSeconds": 17, "handicap": 99, "komi": "not-a-number"
        } }, "record": {"readKomi": false}
    })).unwrap();
    let settings = config.human_sl;
    let s = settings.training;
    // Nine handicap stones: the player takes Black whatever the saved colour; an unreadable mode is
    // the default, 边下边提醒.
    assert_eq!((s.mode, s.level, s.player_color), (TrainingMode::LiveFeedback, CoachLevel::Kyu10, PlayerColor::Black));
    assert_eq!((s.pace, s.handicap), (Pace::Natural, 9));
    assert!(!settings.advanced_visible && settings.model_path.is_none() && !config.record.read_komi);
    let s = HumanSlTrainingSettings { handicap: 255, player_color: PlayerColor::White, ..Default::default() }.normalized();
    assert_eq!((s.handicap, s.player_color), (9, PlayerColor::Black));
    let config: Config = serde_json::from_value(serde_json::json!({"humanSl": "broken"})).unwrap();
    assert_eq!(config.human_sl, Default::default());
}
/// Each package keeps its own check: one that did not start still says so after another package
/// was installed and checked.
#[test]
fn each_installed_package_keeps_its_own_check() {
    let (_d, mut wb) = fixture();
    let bytes = archive();
    let a = package_job_for(&mut wb, "linux-cpu", &bytes);
    let result = run_resource_job(&a, &Fetch(bytes.clone()), &NoStart, |_, _, _| {});
    assert!(wb.complete_resource_task(a.id, result));
    let b = package_job_for(&mut wb, "linux-opencl", &bytes);
    run(&mut wb, &b, &Fetch(bytes));
    let view = wb.resource_snapshot();
    let executable = |asset: &str| {
        let package = view.inventory.packages.iter().find(|p| p.receipt.asset_id == asset).unwrap();
        package.executable.to_string_lossy().into_owned()
    };
    let (a, b) = (executable("linux-cpu"), executable("linux-opencl"));
    assert_ne!(a, b);
    assert_eq!(view.verifications[&a].status, r::ValidationStatus::StartFailed);
    assert!(!view.verifications[&a].detail.is_empty(), "the failure keeps its reason");
    assert_eq!(view.verifications[&b].status, r::ValidationStatus::Valid);
    assert_eq!(view.verification_executable.as_deref(), Some(b.as_str()), "the last check is still the last");
}

/// Importing a catalog experimental-backend package through the default entry without confirmation
/// fails with its own localized reason key, leaves the UI detail empty, and writes the sanitized
/// core reason only to the warning log.
#[test]
fn experimental_package_default_import_uses_localized_key_and_keeps_detail_in_log() {
    use lizzie_core::api::ResourceOperation;
    let (d, mut wb) = fixture();
    let inspect = wb
        .begin_resource_task(ResourceCommand::Inspect { refresh: true })
        .unwrap();
    run(&mut wb, &inspect, &Fetch(Vec::new()));
    let bytes = archive();
    let path = d.path().join("experimental-pkg.zip");
    std::fs::write(&path, &bytes).unwrap();
    let mut job = wb
        .begin_resource_task(ResourceCommand::ImportPackage {
            path: Some(path.to_string_lossy().into()),
            backend: None,
            confirmed: false,
        })
        .unwrap();
    let platform = job.machine.as_ref().and_then(|m| m.platform()).unwrap().to_string();
    let asset = job
        .catalog
        .assets
        .values_mut()
        .find(|a| a.platform == platform)
        .expect("platform asset in catalog");
    asset.release_tier = r::SupportTier::Experimental;
    asset.size_bytes = bytes.len() as u64;
    asset.sha256 = digest(&bytes);

    wb.take_logs();
    run(&mut wb, &job, &Fetch(Vec::new()));
    let outcome = wb.resource_snapshot().last_outcome.unwrap();
    assert_eq!(
        (
            outcome.status.as_str(),
            outcome.operation,
            outcome.message_key.as_str(),
            outcome.detail.as_str(),
        ),
        (
            "failed",
            ResourceOperation::ImportPackage,
            "AutoSetup.importPackageExperimental",
            "",
        )
    );
    let prefix = format!("resource task {} failed: AutoSetup.importPackageExperimental ", job.id);
    let logs = wb.take_logs();
    let summary: Vec<_> = logs.iter().map(|l| (l.warn, l.text.as_str())).collect();
    assert!(
        logs.iter()
            .any(|l| l.warn && l.text.starts_with(&prefix) && l.text.len() > prefix.len() && !l.text.contains(&d.path().to_string_lossy().to_string())),
        "expected sanitized warning log with core detail: {summary:?}"
    );
    assert!(wb.resource_snapshot().inventory.packages.is_empty());
}
