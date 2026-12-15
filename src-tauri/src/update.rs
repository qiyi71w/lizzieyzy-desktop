//! 检查更新's platform side: which installation this is, reading manifests and packages off the
//! state lock, checking package signatures with the Tauri updater, and handing a verified package
//! over for this installation form.
//!
//! Windows (NSIS): the program first goes through its normal exit (saves, window state, engines),
//! then the installer starts and reopens the program. macOS (app bundle) and Linux (AppImage):
//! the bundle is replaced in place (the previous one is restored if that fails), then the
//! program restarts through its normal exit. Windows portable zip: the package is unpacked into
//! the program folder, the program goes through its normal exit, and a copy of the program
//! started as the helper ([`helper`]) replaces the files and reopens it. Ubuntu deb: the system
//! package manager installs the package after the system's own authorization prompt, while the
//! program keeps running; it restarts through its normal exit once the new version is installed.
use crate::resources::{adaptive_policy, CancelHttpFetch, HttpFetch};
use crate::{publish, State};
use lizzie_core::api::{ApiError, CommandResult, LocalFailure, SourceFailure, UpdateCommand, UpdateError};
use lizzie_core::resources as r;
use lizzie_core::settings::NetworkSettings;
use lizzie_core::update::deb::{self, Handover, Package};
use lizzie_core::update::portable::{self, PortableFailure, Recovery};
use lizzie_core::update::{self as u, InstallForm, InstalledApp, Offer};
use lizzie_core::workbench::{
    DownloadFailure, UpdateCheckJob, UpdateDownloadJob, UpdateInstallJob, UpdateNote, UpdateStep, UpdateTask,
};
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::UpdaterExt;

/// The project's update public key built into this program (`plugins.updater.pubkey`).
static PUBKEY: OnceLock<String> = OnceLock::new();
/// A Windows installation waiting for the program's exit.
static PENDING: Mutex<Option<(tauri_plugin_updater::Update, Vec<u8>)>> = Mutex::new(None);
/// Left in the update staging folder when the installer did not start after the program's exit;
/// the reopened program reports it.
static HANDOVER_FAILED: OnceLock<PathBuf> = OnceLock::new();

fn pubkey() -> &'static str {
    PUBKEY.get().map(String::as_str).unwrap_or("")
}

/// The update key: the configured one, or in an acceptance build the test key given by
/// `LIZZIEYZY_TAURI_UPDATE_PUBKEY`.
fn configured_pubkey(app: &AppHandle) -> String {
    #[cfg(feature = "acceptance")]
    if let Ok(key) = std::env::var("LIZZIEYZY_TAURI_UPDATE_PUBKEY") {
        return key.trim().to_string();
    }
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|c| c.get("pubkey"))
        .and_then(|k| k.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// How this program was installed. Windows: an NSIS installation has the installer's
/// `uninstall.exe` beside the program; a release program without it is the portable zip.
/// macOS: the program runs inside an `.app` bundle. Linux: the Tauri bundler's marker, with the
/// AppImage runtime's `APPIMAGE` for an AppImage.
fn install_form() -> InstallForm {
    #[cfg(feature = "acceptance")]
    if let Ok(form) = std::env::var("LIZZIEYZY_TAURI_UPDATE_FORM") {
        return match form.as_str() {
            "nsis" => InstallForm::Nsis,
            "app" => InstallForm::App,
            "appimage" => InstallForm::AppImage,
            "zip" => InstallForm::PortableZip,
            "deb" => InstallForm::Deb,
            "other" => InstallForm::Other,
            _ => InstallForm::Unpackaged,
        };
    }
    #[allow(unused_imports)]
    use tauri::utils::{config::BundleType, platform::bundle_type};
    let exe = std::env::current_exe().ok();
    #[cfg(windows)]
    {
        let uninstaller = exe
            .as_deref()
            .and_then(Path::parent)
            .is_some_and(|d| d.join("uninstall.exe").is_file());
        match bundle_type() {
            Some(BundleType::Nsis) if uninstaller => InstallForm::Nsis,
            Some(BundleType::Msi) => InstallForm::Other,
            _ if cfg!(debug_assertions) => InstallForm::Unpackaged,
            _ => InstallForm::PortableZip,
        }
    }
    #[cfg(target_os = "macos")]
    {
        let in_bundle = exe.as_deref().and_then(Path::parent).is_some_and(|macos| {
            macos.ends_with("Contents/MacOS")
                && macos
                    .parent()
                    .and_then(Path::parent)
                    .is_some_and(|app| app.extension().is_some_and(|e| e == "app"))
        });
        if in_bundle {
            InstallForm::App
        } else {
            InstallForm::Unpackaged
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = exe;
        match bundle_type() {
            Some(BundleType::AppImage) if std::env::var_os("APPIMAGE").is_some() => InstallForm::AppImage,
            Some(BundleType::Deb) => InstallForm::Deb,
            Some(BundleType::Rpm) => InstallForm::Other,
            _ => InstallForm::Unpackaged,
        }
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = exe;
        InstallForm::Unpackaged
    }
}

fn installation(app: &AppHandle) -> InstalledApp {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        os => os,
    };
    InstalledApp {
        version: app.package_info().version.clone(),
        os: os.into(),
        arch: std::env::consts::ARCH.into(),
        form: install_form(),
        signing_configured: !pubkey().is_empty(),
    }
}

/// Start-up: records the installation and this run's automatic policy.
pub fn setup(app: &AppHandle, shared: &State) {
    let _ = PUBKEY.set(configured_pubkey(app));
    let installed = installation(app);
    let staging = app.state::<lizzie_core::storage::StorageRoots>().update_cache.clone();
    shared.log.info(&format!(
        "update: version {} {}-{} {:?}, signing {}",
        installed.version,
        installed.os,
        installed.arch,
        installed.form,
        if installed.signing_configured {
            "configured"
        } else {
            "not configured"
        }
    ));
    let marker = HANDOVER_FAILED.get_or_init(|| staging.join("handover-failed"));
    // A deb handover the previous run left with the system package manager, still under way:
    // its result is read at a later start.
    let mut pending = false;
    let mut failure = std::fs::read_to_string(marker).ok().and_then(|reason| {
        let Some(handover) = reason.trim().strip_prefix(DEB_MARKER) else {
            return Some(marker_error(&reason));
        };
        let (version, pid) = handover.split_once(' ').unwrap_or((handover, ""));
        pending = pid
            .parse()
            .is_ok_and(|pid| !wait_for_exit(pid, Duration::ZERO));
        if pending {
            return None;
        }
        deb_left_unobserved(&installed, version).map(|error| (error, None))
    });
    if !pending {
        let _ = std::fs::remove_file(marker);
        // What the package manager printed for a handover the previous run did not see end.
        log_package_manager(shared, &staging.join(PACKAGE_MANAGER_LOG));
    }
    if let Ok(notes) = std::fs::read_to_string(staging.join(HELPER_LOG)) {
        for line in notes.lines() {
            shared.log.info(&format!("update helper: {line}"));
        }
        let _ = std::fs::remove_file(staging.join(HELPER_LOG));
    }
    let portable_folder = || std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    if let Some(folder) = (installed.form == InstallForm::PortableZip).then(portable_folder).flatten() {
        match portable::recover(&folder) {
            Recovery::Completed => shared.log.info("update: finished an interrupted portable update"),
            Recovery::RolledBack => {
                shared.log.warn("update: undid an interrupted portable update; the program is unchanged");
                failure = failure.or(Some((UpdateError::Interrupted, None)));
            }
            Recovery::Failed { detail, link } => {
                shared.log.warn(&format!("update: an interrupted portable update could not be undone: {detail}"));
                let error = unrecovered_error(&folder, link.as_deref());
                failure = Some((error, link.map(|l| l.display().to_string())));
            }
            Recovery::None => {}
        }
    }
    remove_installed(&staging, &installed.version);
    let mut wb = shared.workbench.lock().unwrap();
    wb.set_update_installation(installed, staging);
    if let Some((error, location)) = failure {
        shared
            .log
            .warn(&format!("update: the previous run's update did not happen ({error:?})"));
        wb.update_handover_failed_last_run(error, location);
    }
}

/// The failure to show for an interrupted portable update in `folder` that could not be undone
/// at the link `link`: the update's work folder itself as the link holds what undoing needs, which
/// a folder put in its place does not bring back.
fn unrecovered_error(folder: &Path, link: Option<&Path>) -> UpdateError {
    if link == Some(folder.join(portable::WORK_DIR_NAME).as_path()) {
        UpdateError::UnrecoveredWorkFolder
    } else {
        UpdateError::Unrecovered
    }
}

/// Removes the staging folders of releases not newer than this program: they are installed.
fn remove_installed(staging: &Path, version: &semver::Version) {
    let Ok(entries) = std::fs::read_dir(staging) else {
        return;
    };
    for entry in entries.flatten() {
        let installed = entry
            .file_name()
            .to_str()
            .and_then(|n| semver::Version::parse(n).ok())
            .is_some_and(|v| v <= *version);
        if installed && entry.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// The main window is ready: 启动时自动检查更新.
pub fn application_ready(app: &AppHandle, shared: &State) {
    let step = shared.workbench.lock().unwrap().update_application_ready();
    run(app, shared, step);
}

pub fn dispatch(app: &AppHandle, shared: &State, op: UpdateCommand) -> Result<CommandResult, ApiError> {
    let step = shared.workbench.lock().unwrap().update(op)?;
    let changed = step.changed;
    run(app, shared, step);
    Ok(if changed {
        CommandResult::Done
    } else {
        CommandResult::Unchanged
    })
}

fn run(app: &AppHandle, shared: &State, step: UpdateStep) {
    for note in &step.notes {
        match note {
            UpdateNote::Info(line) => shared.log.info(line),
            UpdateNote::Warning(line) => shared.log.warn(line),
        }
    }
    if step.changed {
        publish(app, shared);
    }
    let Some(task) = step.task else { return };
    let (app, worker) = (app.clone(), shared.clone());
    let spawned = thread::Builder::new()
        .name("lizzie-update".into())
        .spawn(move || match task {
            UpdateTask::Check(job) => check(&app, &worker, job),
            UpdateTask::Download(job) => download(&app, &worker, job),
            UpdateTask::Install(job) => install(&app, &worker, job),
        });
    if let Err(e) = spawned {
        shared.log.warn(&format!("update: the worker could not start: {e}"));
    }
}

/// Manifests and packages through the user's network settings. In an acceptance build,
/// `LIZZIEYZY_TAURI_UPDATE_BASE` stands in for the update sources: a comma-separated list of
/// base addresses, the n-th for the n-th of [`u::MANIFEST_SOURCES`], each serving the two
/// manifests at `<base>/stable/` and `<base>/beta/`. A source without a base (an empty item, or
/// one past the list) is unreachable, so such a build never reads the published manifests.
/// Accelerated manifest addresses and package addresses are requested as they are.
struct UpdateFetch(HttpFetch);

impl r::Fetch for UpdateFetch {
    fn get(&self, url: &str, start: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        match manifest_url(url) {
            Some(url) => self.0.get(&url, start),
            None => Err(r::ResourceError::Invalid(format!("{url} has no local base"))),
        }
    }
}

#[cfg(feature = "acceptance")]
fn manifest_url(url: &str) -> Option<String> {
    let Ok(bases) = std::env::var("LIZZIEYZY_TAURI_UPDATE_BASE") else {
        return Some(url.into());
    };
    let mut bases = bases.split(',').map(|b| b.trim().trim_end_matches('/'));
    for source in u::MANIFEST_SOURCES {
        let base = bases.next().filter(|b| !b.is_empty());
        let channel = if url == source.stable {
            "stable"
        } else if url == source.beta {
            "beta"
        } else {
            continue;
        };
        return base.map(|base| format!("{base}/{channel}/{}", u::MANIFEST_NAME));
    }
    Some(url.into())
}
#[cfg(not(feature = "acceptance"))]
fn manifest_url(url: &str) -> Option<String> {
    Some(url.into())
}

fn check(app: &AppHandle, shared: &State, job: UpdateCheckJob) {
    let network = shared.workbench.lock().unwrap().resource_network();
    let (found, client_failure) = discover(&job.check, pubkey(), &network);
    if let Some(e) = client_failure {
        shared.log.warn(&format!("update check: {e}"));
    }
    for read in &found.reads {
        let line = format!("update check: {read}");
        if read.result.is_ok() {
            shared.log.info(&line);
        } else {
            shared.log.warn(&line);
        }
    }
    let step = shared.workbench.lock().unwrap().complete_update_check(job.id, found);
    run(app, shared, step);
}

/// [`u::discover`] with the HTTP client built at its first request, so what needs no network
/// (an unpackaged build, a build without the update key, an unsupported form) is reported even
/// when the saved proxy cannot make a client. Such a client failure is the check's `Fetch`
/// failure, returned with its message; no request was sent, and each manifest address the check
/// would have read is noted as not read because of the proxy.
fn discover(check: &u::ManifestCheck, pubkey: &str, network: &NetworkSettings) -> (u::Discovery, Option<String>) {
    struct Lazy<'a> {
        network: &'a NetworkSettings,
        client: OnceLock<Result<UpdateFetch, String>>,
    }
    impl r::Fetch for Lazy<'_> {
        fn get(&self, url: &str, start: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
            let client = self
                .client
                .get_or_init(|| HttpFetch::new(self.network).map(UpdateFetch).map_err(|e| e.to_string()));
            match client {
                Ok(fetch) => fetch.get(url, start),
                Err(e) => Err(r::ResourceError::Invalid(e.clone())),
            }
        }
    }
    let fetch = Lazy {
        network,
        client: OnceLock::new(),
    };
    let found = u::discover(check, pubkey, u::OFFICIAL_WAIT, &fetch);
    match fetch.client.into_inner() {
        Some(Err(e)) => {
            let reads = found
                .reads
                .into_iter()
                .map(|read| u::ManifestRead {
                    result: Err(format!("not read: no connection can be made through the saved proxy ({e})")),
                    ..read
                })
                .collect();
            (u::Discovery::failed(u::FailureKind::Fetch, reads), Some(e))
        }
        _ => (found, None),
    }
}

/// The Tauri updater's view of `offer`, with this build's key and the offer's own platform
/// entry. Restoring always requires the signature to carry the announced version.
fn tauri_update<R: tauri::Runtime>(app: &AppHandle<R>, offer: &Offer) -> Result<tauri_plugin_updater::Update, String> {
    let endpoint = tauri::Url::parse(u::MANIFEST_SOURCES[0].stable).map_err(|e| e.to_string())?;
    let updater = app
        .updater_builder()
        .pubkey(pubkey())
        .target(offer.key.clone())
        .endpoints(vec![endpoint])
        .and_then(|b| b.build())
        .map_err(|e| e.to_string())?;
    updater
        .restore_update(serde_json::json!({
            "version": offer.release.version.to_string(),
            "url": offer.asset.url,
            "signature": offer.asset.signature,
        }))
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "the release is not newer than this program".to_string())
}

/// Checks a downloaded package's signature with the Tauri updater; a package that fails is
/// deleted.
fn verify<R: tauri::Runtime>(app: &AppHandle<R>, offer: &Offer, path: &Path) -> Result<(), UpdateError> {
    let update = tauri_update(app, offer).map_err(|_| UpdateError::Generic)?;
    let bytes = std::fs::read(path).map_err(|_| UpdateError::Generic)?;
    if update.verify(&bytes).is_err() {
        let _ = std::fs::remove_file(path);
        return Err(UpdateError::Integrity);
    }
    Ok(())
}

/// Removes the staging folders of other releases; only the update staging folder is touched.
fn remove_stale(dir: &Path) {
    let (Some(staging), Some(keep)) = (dir.parent(), dir.file_name()) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(staging) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name() != keep && entry.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn download(app: &AppHandle, shared: &State, job: UpdateDownloadJob) {
    remove_stale(&job.dir);
    let initial_network = shared.workbench.lock().unwrap().resource_network();
    let initial_env = crate::network_env::capture(&initial_network);
    let (effective_plan, hints, started_epoch, started_env, clock, download_network) = {
        let mut wb = shared.workbench.lock().unwrap();
        if wb.resource_network() == initial_network {
            wb.sync_network_environment(initial_env);
        }
        let (plan, hints, epoch, env) = wb.prepare_update_download_route(&job);
        let clock = wb.route_clock();
        let net = wb.resource_network();
        (plan, hints, epoch, env, clock, net)
    };
    let policy = adaptive_policy();
    let mut route_obs: Option<r::RouteObservation> = None;
    let result = CancelHttpFetch::for_download(&download_network, job.cancel.clone())
        .map_err(|e| {
            shared.log.warn(&format!(
                "update download client setup failed: {}",
                lizzie_core::sanitize::sanitize(&e.to_string())
            ));
            UpdateError::Sources.into()
        })
        .and_then(|fetch| {
            let progress = |p: r::DownloadProgress| {
                if shared
                    .workbench
                    .lock()
                    .unwrap()
                    .update_download_transfer_progress(job.id, &p)
                {
                    publish(app, shared);
                }
            };
            let on_event = |ev: r::DownloadEvent| match &ev {
                r::DownloadEvent::CacheReused { source, age_secs, .. } => shared.log.info(&format!(
                    "update download route cache reused {} (age {}s)",
                    source.destination, age_secs
                )),
                r::DownloadEvent::SourceSkippedCooldown { source, .. } => shared.log.info(&format!(
                    "update download skipped cooled-down source {}",
                    source.destination
                )),
                r::DownloadEvent::ProbeSucceeded { source, sample, .. } => shared.log.info(&format!(
                    "update download probe ok {} ({} B/s, ttfb {} ms, {} B)",
                    source.destination, sample.bytes_per_sec, sample.ttfb_ms, sample.bytes_read
                )),
                r::DownloadEvent::ProbeFailed {
                    source,
                    failure,
                    detail,
                    ..
                } => shared.log.warn(&format!(
                    "update download probe failed {} ({failure:?}: {})",
                    source.destination,
                    lizzie_core::sanitize::sanitize(detail)
                )),
                r::DownloadEvent::Switched {
                    notice,
                    from_bps,
                    to_bps,
                } => {
                    let from = notice.from.as_ref().map_or("initial", |s| s.destination.as_str());
                    shared.log.info(&format!(
                        "update download switch #{} {} -> {} (reason={:?}, from_bps={:?}, to_bps={:?})",
                        notice.seq, from, notice.to.destination, notice.reason, from_bps, to_bps
                    ));
                }
                r::DownloadEvent::SourceAttemptEnded { url, error, .. } => {
                    let safe = r::safe_log_url(url);
                    match error {
                        None => shared.log.info(&format!("update download from {safe}")),
                        Some(why) => shared.log.warn(&format!("update download gave up {safe}: {why}")),
                    }
                }
            };
            let (res, obs) = prepare_adaptive_with_route(
                &fetch,
                clock.as_ref(),
                &policy,
                &job,
                &effective_plan,
                &hints,
                progress,
                on_event,
                |path| {
                    if shared.workbench.lock().unwrap().update_download_verifying(job.id) {
                        publish(app, shared);
                    }
                    verify(app, &job.offer, path)
                },
            );
            route_obs = Some(obs);
            res
        });
    let result = match result {
        Err(_) if job.cancel.load(Ordering::Acquire) => Err(None),
        other => other.map_err(Some),
    };
    if let Err(Some(error)) = &result {
        shared.log.warn(&format!("update download failed: {error:?}"));
    }
    let final_network = shared.workbench.lock().unwrap().resource_network();
    let final_env = crate::network_env::capture(&final_network);
    let step = {
        let mut wb = shared.workbench.lock().unwrap();
        if wb.resource_network() == final_network {
            wb.sync_network_environment(final_env);
        }
        if let Some(obs) = &route_obs {
            wb.record_update_download_route(job.id, obs, started_epoch, &started_env);
        }
        wb.complete_update_download(job.id, result)
    };
    run(app, shared, step);
}

/// Adaptive package download, then independent signature verification: a package whose signature
/// fails is deleted and refused as [`UpdateError::Integrity`] — never retried as a network error,
/// and never cached as a preferred route. A package of the wrong size from the last address is
/// refused the same way: the file was bad, not the network.
#[allow(clippy::too_many_arguments)]
fn prepare_adaptive_with_route(
    fetch: &(dyn r::Fetch + Sync),
    clock: &(dyn r::ProbeClock + Sync),
    policy: &r::AdaptivePolicy,
    job: &UpdateDownloadJob,
    plan: &r::DownloadPlan,
    hints: &r::RoutePlanHints,
    progress: impl FnMut(r::DownloadProgress),
    on_event: impl FnMut(r::DownloadEvent),
    verify: impl FnOnce(&Path) -> Result<(), UpdateError>,
) -> (Result<PathBuf, DownloadFailure>, r::RouteObservation) {
    let (res, mut obs) = r::download_adaptive_with_route(
        fetch,
        clock,
        &job.dir,
        &job.spec,
        plan,
        hints,
        policy,
        &job.cancel,
        progress,
        on_event,
    );
    match res {
        Ok(done) => match verify(&done.path) {
            Ok(()) => (Ok(done.path), obs),
            Err(err) => {
                // Signature verification failed: never cache the source that delivered a bad
                // package as preferred; evict it and count it as a source failure if Integrity.
                if let Some(bad_source) = obs.winner.take() {
                    obs.winner_selected = false;
                    obs.evicted.push(bad_source.clone());
                    if err == UpdateError::Integrity {
                        obs.failed.push(bad_source);
                    }
                }
                (Err(err.into()), obs)
            }
        },
        Err(r::ResourceError::Cancelled) => (Err(UpdateError::Generic.into()), obs),
        Err(r::ResourceError::Integrity { .. }) => (Err(UpdateError::Integrity.into()), obs),
        // This computer could not write the package: said as such, never blamed on an address.
        Err(r::ResourceError::Io(e)) => (
            Err(DownloadFailure {
                error: UpdateError::Local,
                last: None,
                local: Some(LocalFailure::of(&e)),
            }),
            obs,
        ),
        Err(e) => (
            Err(DownloadFailure {
                error: UpdateError::Sources,
                last: Some(SourceFailure::of(&e)),
                local: None,
            }),
            obs,
        ),
    }
}

#[cfg(test)]
fn prepare_adaptive(
    fetch: &(dyn r::Fetch + Sync),
    clock: &(dyn r::ProbeClock + Sync),
    policy: &r::AdaptivePolicy,
    job: &UpdateDownloadJob,
    progress: impl FnMut(r::DownloadProgress),
    on_event: impl FnMut(r::DownloadEvent),
    verify: impl FnOnce(&Path) -> Result<(), UpdateError>,
) -> Result<PathBuf, DownloadFailure> {
    prepare_adaptive_with_route(
        fetch,
        clock,
        policy,
        job,
        &job.plan,
        &r::RoutePlanHints::default(),
        progress,
        on_event,
        verify,
    )
    .0
}

#[cfg(test)]
fn prepare(
    fetch: &(dyn r::Fetch + Sync),
    job: &UpdateDownloadJob,
    progress: impl FnMut(r::DownloadProgress),
    mut source: impl FnMut(&str, Option<&str>),
    verify: impl FnOnce(&Path) -> Result<(), UpdateError>,
) -> Result<PathBuf, DownloadFailure> {
    let clock = r::MonotonicClock::new();
    let policy = r::AdaptivePolicy::default();
    prepare_adaptive(
        fetch,
        &clock,
        &policy,
        job,
        progress,
        |ev| {
            if let r::DownloadEvent::SourceAttemptEnded { url, error, .. } = ev {
                source(&url, error.as_deref());
            }
        },
        verify,
    )
}

/// 查看 Release: the offered release's page (`notesUrl`), else the project's releases. No
/// caller-provided address is opened.
#[tauri::command]
pub fn open_update_release(app: AppHandle, shared: tauri::State<'_, State>) -> Result<(), ApiError> {
    use tauri_plugin_opener::OpenerExt;
    let url = shared
        .workbench
        .lock()
        .unwrap()
        .update_release_page()
        .unwrap_or_else(|| "https://github.com/qiyi71w/lizzieyzy-desktop/releases".into());
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| ApiError::new(lizzie_core::api::ErrorKind::Unavailable, e.to_string()))
}

fn install(app: &AppHandle, shared: &State, job: UpdateInstallJob) {
    let failed = |error: UpdateError, reason: String| install_failed(app, shared, error, None, &reason);
    let update = match tauri_update(app, &job.offer) {
        Ok(update) => update,
        Err(e) => return failed(UpdateError::Generic, e),
    };
    let bytes = match std::fs::read(&job.path) {
        Ok(bytes) => bytes,
        Err(e) => return failed(UpdateError::Generic, e.to_string()),
    };
    if let Err(e) = update.verify(&bytes) {
        let _ = std::fs::remove_file(&job.path);
        return failed(UpdateError::Integrity, e.to_string());
    }
    shared.log.info(&format!(
        "update: installing {} ({})",
        job.offer.release.version, job.offer.key
    ));
    if job.form == InstallForm::Nsis {
        // The installer starts after the normal exit and reopens the program.
        *PENDING.lock().unwrap() = Some((update, bytes));
        app.exit(0);
        return;
    }
    if job.form == InstallForm::PortableZip {
        drop(bytes);
        // The helper replaces the files after the normal exit and reopens the program.
        match prepare_portable(app, &job) {
            Ok(handover) => {
                *PORTABLE.lock().unwrap() = Some(handover);
                app.exit(0);
            }
            Err((error, reason)) => failed(error, reason),
        }
        return;
    }
    if job.form == InstallForm::Deb {
        drop(bytes);
        return install_deb(app, shared, &job);
    }
    if let Err(e) = update.install(&bytes) {
        return failed(UpdateError::Install, e.to_string());
    }
    shared.log.info("update: installed; restarting");
    app.request_restart();
}

fn install_failed(app: &AppHandle, shared: &State, error: UpdateError, detail: Option<String>, reason: &str) {
    shared.log.warn(&format!("update install failed: {reason}"));
    if shared.workbench.lock().unwrap().update_install_failed(error, detail) {
        publish(app, shared);
    }
}

/// The end of the program's exit: starts a Windows installation or the portable update's helper
/// waiting for it, which takes over; the process ends here. When it cannot start, the program
/// opens again and says so (Java keeps its window and shows the failure; this program has
/// already closed). A deb handover still asking for authorization is withdrawn.
pub fn finish_on_exit(app: &AppHandle, shared: &State) {
    if let Some(mut child) = DEB.lock().unwrap().take() {
        // Only a request the system is still asking authorization for can be ended from here.
        // An installation already running as the administrator finishes on its own, and the
        // next start reads what it did.
        if matches!(child.try_wait(), Ok(None)) && child.kill().is_ok() {
            // (The log's credential filter blanks whatever follows the word "authorization".)
            shared.log.info("update: withdrew the request to authorize the installation");
            let _ = child.wait();
            if let Some(marker) = HANDOVER_FAILED.get() {
                let _ = std::fs::remove_file(marker);
            }
        }
        return;
    }
    if let Some(handover) = PORTABLE.lock().unwrap().take() {
        return start_helper(app, shared, handover);
    }
    let Some((update, bytes)) = PENDING.lock().unwrap().take() else {
        return;
    };
    shared.log.info("update: starting the installer");
    let Err(e) = update.install(&bytes) else {
        return;
    };
    shared.log.warn(&format!("update installer did not start: {e}"));
    handover_failed(app, shared, "install");
}

/// The handover did not start after the program's exit: the program opens again and says so.
fn handover_failed(app: &AppHandle, shared: &State, reason: &str) {
    if let Some(marker) = HANDOVER_FAILED.get() {
        let _ = std::fs::write(marker, reason);
    }
    let env = app.env();
    let reopened = tauri::process::current_binary(&env).and_then(|program| {
        std::process::Command::new(program)
            .args(env.args_os.iter().skip(1))
            .spawn()
    });
    if let Err(e) = reopened {
        shared.log.warn(&format!("update: the program could not reopen: {e}"));
    }
}

// ------------------------------------------------------------------ deb

/// A deb handover under way: the system's authorization prompt, then `apt-get`.
static DEB: Mutex<Option<Child>> = Mutex::new(None);
/// The handover marker of a deb handover whose result has not been seen yet, followed by the
/// offered version and the handover's process id.
const DEB_MARKER: &str = "deb ";
/// What `pkexec` and `apt-get` print, in the update staging folder until it is copied to the log.
const PACKAGE_MANAGER_LOG: &str = "package-manager.log";

/// The output of a dpkg query, in dpkg's own untranslated words.
fn dpkg(command: &mut Command) -> Option<String> {
    let output = command.env("LC_ALL", "C").stdin(Stdio::null()).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Copies what the package manager printed into the log, removes its file and returns the text.
fn log_package_manager(shared: &State, file: &Path) -> String {
    let said = std::fs::read_to_string(file).unwrap_or_default();
    let _ = std::fs::remove_file(file);
    for line in said.lines() {
        shared.log.info(&format!("update package manager: {line}"));
    }
    said
}

fn package_record(name: &str) -> Option<Package> {
    Package::parse(&dpkg(Command::new("dpkg-query").arg("--status").arg(name))?)
}

/// The installed package this program's file belongs to, from dpkg's records.
fn installed_package() -> Option<Package> {
    let program = tauri::utils::platform::current_exe().ok()?;
    let owner = dpkg(Command::new("dpkg-query").arg("--search").arg(program))?;
    // `package: /path`, or `package:architecture: /path`.
    package_record(owner.split(':').next()?.trim())
}

/// The command that installs the prepared package from a terminal.
fn by_hand(package: &Path) -> String {
    format!("sudo apt install '{}'", package.display().to_string().replace('\'', r"'\''"))
}

/// The previous run ended while the system package manager had the `offered` version: what its
/// records say now.
fn deb_left_unobserved(installed: &InstalledApp, offered: &str) -> Option<UpdateError> {
    if installed.form != InstallForm::Deb {
        return None;
    }
    match deb::settle(None, installed_package().as_ref(), offered) {
        Handover::Installed => None,
        Handover::Unfinished => Some(UpdateError::PackageUnfinished),
        _ => Some(UpdateError::PackageManager),
    }
}

/// 立即更新 on a deb installation: the verified package is handed to the system package manager.
/// `pkexec` shows the system's authorization prompt and runs `apt-get` as the administrator;
/// this program asks for no password and writes no package-managed file. `--no-remove` keeps apt
/// from removing other packages for it, and `--allow-downgrades` lets a version that is newer by
/// this program's (signed) reckoning replace one dpkg orders after it, such as a test release.
/// The program keeps running and restarts only when dpkg records the new version as installed.
fn install_deb(app: &AppHandle, shared: &State, job: &UpdateInstallJob) {
    let failed = |error: UpdateError, detail: Option<String>, reason: String| {
        install_failed(app, shared, error, detail, &reason)
    };
    let version = job.offer.release.version.to_string();
    let Some(installed) = installed_package() else {
        return failed(
            UpdateError::Install,
            None,
            "this program does not belong to an installed package".into(),
        );
    };
    let package = dpkg(Command::new("dpkg-deb").arg("--field").arg(&job.path).args([
        "Package",
        "Version",
        "Architecture",
    ]))
    .and_then(|fields| Package::parse(&fields));
    if !package.as_ref().is_some_and(|p| p.updates(&installed, &version)) {
        let _ = std::fs::remove_file(&job.path);
        return failed(
            UpdateError::Integrity,
            None,
            format!("the package is {package:?}, not {version} of {installed:?}"),
        );
    }
    let Some(marker) = HANDOVER_FAILED.get() else {
        return failed(UpdateError::Generic, None, "no update staging folder".into());
    };
    let log = marker.with_file_name(PACKAGE_MANAGER_LOG);
    // Appended: output a start has not copied to the log yet is kept.
    let output = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .and_then(|file| Ok((file.try_clone()?, file)));
    let (stdout, stderr) = match output {
        Ok(pair) => pair,
        Err(e) => return failed(UpdateError::Generic, None, e.to_string()),
    };
    let spawned = Command::new("pkexec")
        .args(["/usr/bin/apt-get", "install", "--yes", "--no-remove", "--allow-downgrades"])
        .arg(&job.path)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr)
        .spawn();
    match spawned {
        Ok(child) => {
            // For the next start, should this run end before the result is seen.
            let _ = std::fs::write(marker, format!("{DEB_MARKER}{version} {}", child.id()));
            *DEB.lock().unwrap() = Some(child);
        }
        Err(e) => {
            return failed(
                UpdateError::Unauthorized,
                Some(by_hand(&job.path)),
                format!("pkexec did not start: {e}"),
            );
        }
    }
    shared.log.info("update: asked the system to authorize the package manager");
    let exit = loop {
        thread::sleep(Duration::from_millis(200));
        let mut handover = DEB.lock().unwrap();
        // The program is closing: `finish_on_exit` took the handover.
        let Some(child) = handover.as_mut() else { return };
        match child.try_wait() {
            Ok(None) => continue,
            Ok(Some(status)) => {
                handover.take();
                break status.code();
            }
            Err(_) => {
                handover.take();
                break None;
            }
        }
    };
    let said = log_package_manager(shared, &log);
    let now = package_record(&installed.name);
    let handover = deb::settle(exit, now.as_ref(), &version);
    let _ = std::fs::remove_file(marker);
    shared
        .log
        .info(&format!("update: the package manager ended with {exit:?}: {handover:?}"));
    match handover {
        Handover::Installed => {
            shared.log.info("update: installed; restarting");
            app.request_restart();
        }
        Handover::Dismissed => failed(
            UpdateError::AuthorizationDismissed,
            None,
            "the system's prompt was dismissed".into(),
        ),
        Handover::Unauthorized => failed(
            UpdateError::Unauthorized,
            Some(by_hand(&job.path)),
            "the system did not authorize the installation".into(),
        ),
        Handover::NotInstalled => failed(
            UpdateError::PackageManager,
            deb::reasons(&said),
            "the package manager did not install the package".into(),
        ),
        Handover::Unfinished => failed(
            UpdateError::PackageUnfinished,
            None,
            format!("the package is left as {now:?}"),
        ),
    }
}

// ------------------------------------------------------------------ portable zip

/// The command-line flag that makes this program the portable update's helper.
const HELPER_FLAG: &str = "--lizzieyzy-portable-update";
/// The helper's notes for the next start's log, in the update staging folder.
const HELPER_LOG: &str = "portable-helper.log";
/// How long the helper waits for the program to close (Java `waitForProcessExit`).
const EXIT_WAIT: Duration = Duration::from_secs(30);

/// A portable update waiting for the program's exit.
struct PortableHandover {
    /// A copy of this program that applies the update.
    helper: PathBuf,
    folder: PathBuf,
    program: OsString,
}

static PORTABLE: Mutex<Option<PortableHandover>> = Mutex::new(None);

fn portable_error(failure: PortableFailure) -> UpdateError {
    match failure {
        PortableFailure::Permission => UpdateError::Permission,
        PortableFailure::InUse => UpdateError::InUse,
        PortableFailure::Link => UpdateError::Link,
        PortableFailure::Unrecovered => UpdateError::Unrecovered,
        PortableFailure::Package | PortableFailure::Io => UpdateError::Install,
    }
}

/// The helper's result as the handover marker records it: the reason, then the link or junction
/// where the update stopped.
fn marker(failure: PortableFailure, link: Option<&Path>) -> String {
    let reason = match portable_error(failure) {
        UpdateError::Permission => "permission",
        UpdateError::InUse => "in-use",
        UpdateError::Link => "link",
        UpdateError::Unrecovered => "unrecovered",
        _ => "install",
    };
    match link {
        Some(link) => format!("{reason} {}", link.display()),
        None => reason.into(),
    }
}

fn marker_error(marker: &str) -> (UpdateError, Option<String>) {
    let marker = marker.trim();
    let (reason, location) = match marker.split_once(' ') {
        Some((reason, location)) => (reason, Some(location.to_string())),
        None => (marker, None),
    };
    let error = match reason {
        "permission" => UpdateError::Permission,
        "in-use" => UpdateError::InUse,
        "link" => UpdateError::Link,
        "unrecovered" => UpdateError::Unrecovered,
        _ => UpdateError::Install,
    };
    (error, location)
}

/// 立即更新 on the portable zip, while the program runs: unpacks the verified package into the
/// program folder's work folder and copies this program as the helper. Nothing in the folder
/// changes yet; a folder that cannot be written fails here.
fn prepare_portable(app: &AppHandle, job: &UpdateInstallJob) -> Result<PortableHandover, (UpdateError, String)> {
    let program = std::env::current_exe().map_err(|e| (UpdateError::Install, e.to_string()))?;
    let (Some(folder), Some(name)) = (program.parent(), program.file_name()) else {
        return Err((UpdateError::Install, format!("no program folder for {}", program.display())));
    };
    let binary = format!(
        "{}{}",
        app.config()
            .main_binary_name
            .clone()
            .unwrap_or_else(|| app.package_info().crate_name.to_string()),
        std::env::consts::EXE_SUFFIX
    );
    portable::prepare(
        &job.path,
        folder,
        &name.to_string_lossy(),
        &binary,
        &job.offer.release.version.to_string(),
    )
    .map_err(|e| (portable_error(e.failure), e.to_string()))?;
    let helper = job
        .path
        .with_file_name(format!("lizzieyzy-update-helper{}", std::env::consts::EXE_SUFFIX));
    if let Err(e) = std::fs::copy(&program, &helper) {
        portable::discard(folder);
        return Err((UpdateError::Install, format!("the helper could not be copied: {e}")));
    }
    Ok(PortableHandover {
        helper,
        folder: folder.to_path_buf(),
        program: name.to_os_string(),
    })
}

/// The end of the program's exit: starts the helper, which waits for this process to end,
/// replaces the files and opens the program again.
fn start_helper(app: &AppHandle, shared: &State, handover: PortableHandover) {
    let Some(staging) = HANDOVER_FAILED.get().and_then(|m| m.parent()) else {
        return;
    };
    shared.log.info("update: starting the portable update helper");
    let mut command = Command::new(&handover.helper);
    command
        .arg(HELPER_FLAG)
        .arg(&handover.folder)
        .arg(&handover.program)
        .arg(std::process::id().to_string())
        .arg(staging)
        .current_dir(staging);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS: no console of its own.
        command.creation_flags(0x0000_0008);
    }
    if let Err(e) = command.spawn() {
        shared.log.warn(&format!("update: the portable update helper did not start: {e}"));
        portable::discard(&handover.folder);
        handover_failed(app, shared, "install");
    }
}

/// When this process was started as the portable update's helper: applies the update and
/// returns the exit code. The program's own start is never reached.
pub fn helper() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != HELPER_FLAG {
        return None;
    }
    let args: Vec<OsString> = args.collect();
    let [folder, program, parent, staging] = args.as_slice() else {
        return Some(2);
    };
    let Some(parent) = parent.to_str().and_then(|p| p.parse::<u32>().ok()) else {
        return Some(2);
    };
    let (folder, staging) = (PathBuf::from(folder), PathBuf::from(staging));
    Some(run_helper(&folder, program, parent, &staging))
}

fn run_helper(folder: &Path, program: &OsStr, parent: u32, staging: &Path) -> i32 {
    let mut log = std::fs::File::create(staging.join(HELPER_LOG)).ok();
    let mut note = |text: &str| {
        if let Some(file) = log.as_mut() {
            let _ = writeln!(file, "{text}");
        }
    };
    let failed = |note: &mut dyn FnMut(&str), failure: PortableFailure, detail: &str, link: Option<&Path>| {
        note(&format!("failed ({failure:?}): {detail}"));
        let _ = std::fs::write(staging.join("handover-failed"), marker(failure, link));
    };
    // The log names no install path.
    note(&format!("helper for {}", program.to_string_lossy()));
    let claim = match portable::claim(folder) {
        Ok(claim) => claim,
        Err(e) => {
            failed(&mut note, e.failure, &e.detail, e.link.as_deref());
            reopen(folder, program, &mut note);
            return 1;
        }
    };
    note(&format!("version {}", claim.version()));
    if !wait_for_exit(parent, EXIT_WAIT) {
        // The program is still open: nothing was changed, and it is not opened a second time.
        failed(&mut note, PortableFailure::InUse, "the program did not close", None);
        return 1;
    }
    #[cfg(feature = "acceptance")]
    let stop_after = std::env::var("LIZZIEYZY_TAURI_UPDATE_HELPER_STOP_AFTER")
        .ok()
        .and_then(|n| n.parse::<usize>().ok());
    let mut count = 0usize;
    let result = claim.apply(&mut |file| {
        count += 1;
        note(&format!("replaced {file}"));
        // Acceptance builds only: the helper stops as if the computer had, mid-way.
        #[cfg(feature = "acceptance")]
        if stop_after == Some(count) {
            std::process::exit(9);
        }
    });
    match result {
        Ok(()) => note(&format!("done: {count} files")),
        Err(e) => failed(&mut note, e.failure, &e.detail, e.link.as_deref()),
    }
    reopen(folder, program, &mut note);
    0
}

fn reopen(folder: &Path, program: &OsStr, note: &mut dyn FnMut(&str)) {
    if let Err(e) = Command::new(folder.join(program)).current_dir(folder).spawn() {
        note(&format!("the program could not open: {e}"));
    }
}

/// Waits up to `timeout` for process `pid` to end; true when it has.
#[cfg(windows)]
fn wait_for_exit(pid: u32, timeout: Duration) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    // SAFETY: the handle is used for this wait only and closed afterwards.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
            // The process has already ended.
            return true;
        };
        let ended = WaitForSingleObject(handle, timeout.as_millis() as u32) == WAIT_OBJECT_0;
        let _ = CloseHandle(handle);
        ended
    }
}

/// Waits up to `timeout` for process `pid` to end (or to be a zombie); true when it has.
#[cfg(target_os = "linux")]
fn wait_for_exit(pid: u32, timeout: Duration) -> bool {
    let end = std::time::Instant::now() + timeout;
    loop {
        let running = std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|s| s.rsplit_once(')').map(|(_, rest)| rest.trim_start().starts_with(|c| c != 'Z')))
            .unwrap_or(false);
        if !running {
            return true;
        }
        if std::time::Instant::now() >= end {
            return false;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// The portable zip exists only on Windows (and is exercised on Linux in acceptance builds).
#[cfg(not(any(windows, target_os = "linux")))]
fn wait_for_exit(_pid: u32, _timeout: Duration) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_https::{authority, closed_port_url, Answer, Server, REFUSAL};
    use lizzie_core::api::{UpdateDownloadPhase, UpdateDownloadView};
    use lizzie_core::engine::gtp::LaunchSpec;
    use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
    use lizzie_core::settings::Storage;
    use lizzie_core::workbench::Workbench;
    use lizzie_core::settings::ProxyMode;
    use lizzie_core::update::UpdateChannel;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    /// A saved 手动代理 that makes no valid proxy: no HTTP client can be built.
    fn invalid_proxy(host: &str) -> NetworkSettings {
        NetworkSettings {
            proxy_mode: ProxyMode::Manual,
            proxy_host: host.into(),
            proxy_port: 7897,
        }
    }
    fn appimage(signing_configured: bool) -> InstalledApp {
        InstalledApp {
            version: env!("CARGO_PKG_VERSION").parse().unwrap(),
            os: "linux".into(),
            arch: "x86_64".into(),
            form: InstallForm::AppImage,
            signing_configured,
        }
    }
    /// A check of `installed` on `channel` under 自动, nothing accepted before.
    fn check_of(installed: InstalledApp, channel: UpdateChannel) -> u::ManifestCheck {
        u::ManifestCheck {
            installed,
            channel,
            route: r::DownloadRoute::default(),
            fallback: Vec::new(),
            mirror: None,
            accepted: u::AcceptedReleases::default(),
        }
    }

    #[test]
    fn a_build_without_the_update_key_says_so_whatever_the_proxy() {
        for channel in [UpdateChannel::Stable, UpdateChannel::Beta] {
            let (found, client_failure) = discover(&check_of(appimage(false), channel), "", &invalid_proxy("bad host"));
            let result = found.settle(&u::AcceptedReleases::default()).0;
            assert!(
                matches!(result.outcome, u::CheckOutcome::SigningNotConfigured),
                "{channel:?}: {:?}",
                result.outcome
            );
            assert_eq!(client_failure, None, "no client was needed");
        }
    }

    #[test]
    fn a_proxy_that_makes_no_client_fails_the_check_and_notes_each_manifest_not_read() {
        // An empty host is refused before any request could be made.
        for channel in [UpdateChannel::Stable, UpdateChannel::Beta] {
            let (found, client_failure) = discover(&check_of(appimage(true), channel), TEST_PUBKEY, &invalid_proxy(""));
            let result = found.settle(&u::AcceptedReleases::default()).0;
            assert!(
                matches!(result.outcome, u::CheckOutcome::Failed(u::FailureKind::Fetch)),
                "{:?}",
                result.outcome
            );
            assert!((result.stable_failure, result.beta_failure) == (None, None));
            assert!(client_failure.is_some());
            // Every manifest this check reads has its record, saying it was not read because of
            // the proxy; nothing else is recorded.
            let pointers: &[&str] = match channel {
                UpdateChannel::Stable => &[u::STABLE_POINTER],
                UpdateChannel::Beta => &[u::STABLE_POINTER, u::BETA_POINTER],
            };
            // Without an accelerator each manifest has exactly one record, at its own address.
            for source in u::MANIFEST_SOURCES {
                for &pointer in pointers {
                    let url = if pointer == u::STABLE_POINTER { source.stable } else { source.beta };
                    let records: Vec<_> = result.reads.iter().filter(|r| (r.source, r.pointer) == (source.name, pointer)).collect();
                    assert_eq!(records.len(), 1, "{channel:?}: records of {} {pointer}: {records:?}", source.name);
                    assert_eq!(records[0].url, url, "{channel:?}");
                }
            }
            assert_eq!(result.reads.len(), u::MANIFEST_SOURCES.len() * pointers.len(), "{:?}", result.reads);
            for read in &result.reads {
                let why = read.result.as_ref().unwrap_err();
                assert!(why.contains("not read") && why.contains("proxy"), "{read}");
            }
        }
    }

    /// A transfer of the package `data` from `urls`, announced with its size and `signature`.
    fn package_job(dir: &Path, urls: Vec<String>, data: &[u8], signature: &str) -> UpdateDownloadJob {
        let offer = test_offer("2612.20.1", &urls, signature, data.len() as u64);
        let plan = r::DownloadPlan::from_urls(&urls, false);
        UpdateDownloadJob {
            id: 1,
            dir: dir.into(),
            spec: r::DownloadSpec {
                urls,
                file_name: offer.asset.file_name(),
                size: Some(offer.asset.size),
                sha256: None,
            },
            plan,
            offer,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    fn test_offer(version: &str, urls: &[String], signature: &str, size: u64) -> Offer {
        let key = "linux-x86_64-appimage".to_string();
        let asset = u::ReleaseAsset { url: urls[0].clone(), mirrors: urls[1..].to_vec(), signature: signature.into(), size };
        let release = u::Release {
            version: version.parse().unwrap(),
            prerelease: false,
            sequence: 1,
            notes_url: None,
            platforms: [(key.clone(), asset.clone())].into(),
            digest: String::new(),
        };
        Offer { release, key, asset }
    }
    /// Gives an address up after 400 ms without an answer, longer where a closed port takes
    /// longer to refuse.
    fn client() -> HttpFetch {
        HttpFetch::build(&NetworkSettings::default(), Duration::from_millis(400) + REFUSAL, vec![authority()]).unwrap()
    }

    /// A package of the wrong size from one address is fetched again from the next, whose
    /// package goes on to the signature check.
    #[test]
    fn a_package_of_the_wrong_size_is_fetched_from_the_next_address() {
        let data: Arc<Vec<u8>> = Arc::new((0..200_000u32).map(|i| (i % 253) as u8).collect());
        let server = Server::start(vec![
            ("/a/pkg.AppImage", Answer::File(Arc::new(data[..150_000].to_vec()))),
            ("/b/pkg.AppImage", Answer::File(data.clone())),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let urls = vec![server.url("/a/pkg.AppImage"), server.url("/b/pkg.AppImage")];
        let job = package_job(dir.path(), urls, &data, "c2ln");
        let mut sources = Vec::new();
        let mut checked = Vec::new();
        let prepared = prepare(&client(), &job, |_| {}, |url, e| sources.push((url.to_string(), e.is_some())), |path| {
            checked.push(std::fs::read(path).unwrap());
            Ok(())
        })
        .unwrap();
        assert_eq!(std::fs::read(prepared).unwrap(), *data);
        assert_eq!(checked, [data.to_vec()]);
        assert_eq!(sources, [(server.url("/a/pkg.AppImage"), true), (server.url("/b/pkg.AppImage"), false)]);
        // The short package said its own length; a range would not have continued it.
        assert_eq!(
            server.requests(),
            [("/a/pkg.AppImage".to_string(), None), ("/b/pkg.AppImage".to_string(), None)]
        );

        // Every address sends it short: the package is refused as a bad file, not a network one.
        let short = Arc::new(data[..150_000].to_vec());
        let server = Server::start(vec![("/a/pkg.AppImage", Answer::File(short.clone())), ("/b/pkg.AppImage", Answer::File(short))]);
        let urls = vec![server.url("/a/pkg.AppImage"), server.url("/b/pkg.AppImage")];
        let dir = tempfile::tempdir().unwrap();
        let job = package_job(dir.path(), urls, &data, "c2ln");
        let result = prepare(&client(), &job, |_| {}, |_, _| {}, |_| Ok(()));
        assert_eq!(result, Err(UpdateError::Integrity.into()));
    }

    /// A throwaway update key (`tauri signer generate`, its secret key not kept) and its
    /// signature of [`signed_package`] for version 2612.20.1 (`tauri signer sign --app-version`).
    const TEST_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDMxMDRFNDNENzE0NkUzNkUKUldSdTQwWnhQZVFFTVdkRjBydkFMRW1XUktmS0pOU2VNSDI4M2dhY2FGYWIySTVyeE1PSVQxR24K";
    const TEST_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVSdTQwWnhQZVFFTVJ1MVRub2NoUDVqRFpvSCt5bG51OU1BUThFTEdFYVBqQXdtb0lwWHBBY0E5eDZKZktyQ0pnWFEwTEMyZ2JqekwrcDlFZHdicy9KQytwZVJMQldiU1FBPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk2Nzk5NjU5CWZpbGU6cGtnLkFwcEltYWdlCXZlcnNpb246MjYxMi4yMC4xCmE1Ny9kcHVNeWtGS2RReDVocmRZQ1R1d01LLzcwT2tYbDJ5RXFRL25CcWhmazNXN0QwY3lsV1lrVldjRi8vcHhUNDd6UTBxVDhEOFBVNlEyT2x1Z0J3PT0K";

    fn signed_package() -> Vec<u8> {
        (0..50_000u32).map(|i| (i % 249) as u8).collect()
    }

    /// A program with the updater plugin as the program sets it up, and the test key as its
    /// update key.
    fn updater_app() -> tauri::App<tauri::test::MockRuntime> {
        let _ = PUBKEY.set(TEST_PUBKEY.into());
        assert_eq!(pubkey(), TEST_PUBKEY);
        let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context
            .config_mut()
            .plugins
            .0
            .insert("updater".into(), config["plugins"]["updater"].clone());
        tauri::test::mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .unwrap()
    }

    /// The package transfer with the program's own signature check, from addresses `a` and `b`
    /// that both serve `served`: the result, whether the package was left, and the requests.
    fn transfer_checked(served: Vec<u8>) -> (Result<PathBuf, DownloadFailure>, bool, Vec<(String, Option<u64>)>) {
        let app = updater_app();
        let served = Arc::new(served);
        let server = Server::start(vec![
            ("/a/pkg.AppImage", Answer::File(served.clone())),
            ("/b/pkg.AppImage", Answer::File(served.clone())),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let urls = vec![server.url("/a/pkg.AppImage"), server.url("/b/pkg.AppImage")];
        let job = package_job(dir.path(), urls, &served, TEST_SIGNATURE);
        let result = prepare(&client(), &job, |_| {}, |_, _| {}, |path| verify(app.handle(), &job.offer, path));
        let left = job.dir.join(&job.spec.file_name).exists();
        (result, left, server.requests())
    }

    /// A package changed after it was signed is refused by the signature check the program
    /// uses and deleted; no other address is tried for it.
    #[test]
    fn a_tampered_package_is_refused_by_the_signature_check_and_deleted() {
        let mut tampered = signed_package();
        tampered[25_000] ^= 1;
        let (result, left, requests) = transfer_checked(tampered);
        assert_eq!(result, Err(UpdateError::Integrity.into()));
        assert!(!left, "the package was not deleted");
        assert_eq!(requests, [("/a/pkg.AppImage".to_string(), None)]);
    }

    #[test]
    fn the_signed_package_passes_the_signature_check() {
        let (result, left, requests) = transfer_checked(signed_package());
        assert!(result.is_ok(), "{result:?}");
        assert!(left);
        assert_eq!(requests, [("/a/pkg.AppImage".to_string(), None)]);
    }

    #[test]
    fn adaptive_update_switches_from_stalled_source_and_never_retries_signature_error() {
        let app = updater_app();
        let good = Arc::new(signed_package());
        let mut tampered = signed_package();
        tampered[10_000] ^= 0xff;
        let tampered = Arc::new(tampered);

        // 1. Stalled source A -> switches to source B with exact Range resume -> passes signature check!
        let server = Server::start(vec![
            ("/stall/pkg.AppImage", Answer::StallAfter(good.clone(), 20_000)),
            ("/good/pkg.AppImage", Answer::File(good.clone())),
            ("/tampered/pkg.AppImage", Answer::File(tampered.clone())),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let urls = vec![server.url("/stall/pkg.AppImage"), server.url("/good/pkg.AppImage")];
        let job = package_job(dir.path(), urls, &good, TEST_SIGNATURE);
        let cancel = job.cancel.clone();
        let fetch = CancelHttpFetch::build_adaptive(&NetworkSettings::default(), vec![authority()], cancel).unwrap();
        let policy = r::AdaptivePolicy {
            no_data_switch_timeout: Duration::from_millis(400),
            stall_timeout: Duration::from_millis(1200),
            connect_retries: 0,
            retry_delay: Duration::ZERO,
            ..r::AdaptivePolicy::default()
        };
        let mut switches = Vec::new();
        let prepared = prepare_adaptive(
            &fetch,
            &r::MonotonicClock::new(),
            &policy,
            &job,
            |_| {},
            |ev| {
                if let r::DownloadEvent::Switched { notice, .. } = ev {
                    switches.push(notice);
                }
            },
            |path| verify(app.handle(), &job.offer, path),
        )
        .unwrap();
        assert_eq!(std::fs::read(&prepared).unwrap(), *good);
        assert_eq!(switches.len(), 1);
        assert_eq!(switches[0].reason, r::DownloadSwitchReason::Stalled);
        assert!(
            server.requests().iter().any(|(p, r)| p == "/good/pkg.AppImage" && *r == Some(20_000)),
            "expected Range resume at 20_000 on /good: {:?}",
            server.requests()
        );

        // 2. Signature failure on tampered package is NOT retried against /good!
        let dir2 = tempfile::tempdir().unwrap();
        let before = server.requests().len();
        let urls2 = vec![server.url("/tampered/pkg.AppImage"), server.url("/good/pkg.AppImage")];
        let job2 = package_job(dir2.path(), urls2, &good, TEST_SIGNATURE);
        let err = prepare_adaptive(
            &fetch,
            &r::MonotonicClock::new(),
            &policy,
            &job2,
            |_| {},
            |_| {},
            |path| verify(app.handle(), &job2.offer, path),
        )
        .unwrap_err();
        assert_eq!(err, UpdateError::Integrity.into());
        assert!(!job2.dir.join(&job2.spec.file_name).exists(), "tampered package must be deleted");
        assert_eq!(
            server.requests()[before..],
            [("/tampered/pkg.AppImage".to_string(), None)],
            "signature failure must never fail over as a network error"
        );

        // 3. Tampered update package delivered by an accelerator must NEVER cache that source as
        //    preferred and MUST record it as failed/evicted, while a verified package DOES cache!
        let dir3 = tempfile::tempdir().unwrap();
        let mut job3 = package_job(
            dir3.path(),
            vec![server.url("/tampered/pkg.AppImage")],
            &good,
            TEST_SIGNATURE,
        );
        let alpha_source = r::DownloadSourceInfo {
            kind: r::DownloadSourceKind::Site { id: "alpha".into() },
            label: "alpha".into(),
            destination: server.url("/tampered"),
        };
        let alpha_key = r::RouteKey::from_source_info(&alpha_source);
        job3.plan = r::DownloadPlan {
            candidates: vec![r::DownloadCandidate {
                url: server.url("/tampered/pkg.AppImage"),
                tier: r::CandidateTier::ThirdParty,
                source: alpha_source.clone(),
            }],
            adaptive: true,
        };
        let (res3, obs3) = prepare_adaptive_with_route(
            &fetch,
            &r::MonotonicClock::new(),
            &policy,
            &job3,
            &job3.plan,
            &r::RoutePlanHints::default(),
            |_| {},
            |_| {},
            |path| verify(app.handle(), &job3.offer, path),
        );
        assert_eq!(res3.unwrap_err(), UpdateError::Integrity.into());
        assert_eq!(obs3.winner, None, "tampered package must never become cached winner");
        assert!(obs3.failed.contains(&alpha_key));
        assert!(obs3.evicted.contains(&alpha_key));
    }

    struct NoEngine;
    impl Launcher for NoEngine {
        fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
            Err(std::io::Error::other("not started"))
        }
    }

    /// 立即更新 on an offer whose package is at `urls` (the manifest's address, then its
    /// mirrors), every one of which fails: the download view after the transfer, with what the
    /// log got for each address.
    fn failed_update(urls: &[String]) -> (UpdateDownloadView, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let mut wb = Workbench::new(
            Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data")),
            Some("zh-CN"),
            Box::new(NoEngine),
            Vec::new(),
        );
        let installed = appimage(true);
        wb.set_update_installation(installed.clone(), dir.path().join("cache/updates"));
        let Some(UpdateTask::Check(check)) = wb.update(UpdateCommand::Check).unwrap().task else {
            panic!("no check")
        };
        let found = read_offer(&check.check, urls);
        wb.complete_update_check(check.id, found);
        let offer = wb.view(false).update.result.and_then(|r| r.offer).expect("an offer").id;
        let Some(UpdateTask::Download(job)) = wb.update(UpdateCommand::Update { offer }).unwrap().task else {
            panic!("no download")
        };
        assert_eq!(job.spec.urls, urls);
        let mut log = Vec::new();
        let result = prepare(&client(), &job, |_| {}, |url, e| log.push(format!("{url}: {e:?}")), |_| Ok(()));
        wb.complete_update_download(job.id, result.map_err(Some));
        (wb.view(false).update.download, log)
    }

    /// What `check` read: the first source's 正式 manifest, signed with a throwaway key, offering
    /// 9.0.0 with its package at `urls` (the manifest's address, then its mirrors).
    fn read_offer(check: &u::ManifestCheck, urls: &[String]) -> u::Discovery {
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        struct One(String);
        impl r::Fetch for One {
            fn get(&self, url: &str, _: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
                if url != u::MANIFEST_SOURCES[0].stable {
                    return Err(r::ResourceError::Invalid(format!("{url} unreachable")));
                }
                let body = self.0.clone().into_bytes();
                Ok(r::FetchResponse {
                    status: 200,
                    total_length: Some(body.len() as u64),
                    content_type: None,
                    content_range: None,
                    body: Box::new(std::io::Cursor::new(body)),
                })
            }
        }
        let key = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let package = serde_json::json!({"url": urls[0], "mirrors": &urls[1..], "signature": TEST_SIGNATURE, "size": 50_000});
        let payload = serde_json::json!({
            "version": "9.0.0",
            "prerelease": false,
            "sequence": 1,
            "platforms": {"linux-x86_64-appimage": package},
        })
        .to_string();
        let comment = "timestamp:1\tfile:manifest\tversion:lizzieyzy-update-manifest-v1";
        let signature = minisign::sign(Some(&key.pk), &key.sk, payload.as_bytes(), Some(comment), None).unwrap();
        let manifest = serde_json::json!({"payload": payload, "signature": STANDARD.encode(signature.into_string())});
        let pubkey = STANDARD.encode(key.pk.to_box().unwrap().into_string());
        u::discover(check, &pubkey, Duration::ZERO, &One(manifest.to_string()))
    }

    /// When no address delivers the package, the failure keeps the last address's reason (a
    /// 404 is told apart from no answer and from no connection), and every address was logged.
    #[test]
    fn when_no_address_delivers_the_update_the_last_ones_reason_is_shown() {
        let server = Server::start(vec![("/silent/pkg.AppImage", Answer::Silent)]);
        let refused = closed_port_url("/pkg.AppImage");
        let missing = server.url("/missing/pkg.AppImage");
        let silent = server.url("/silent/pkg.AppImage");
        let cases = [
            (vec![refused.clone(), missing.clone()], SourceFailure::Http { status: 404 }),
            (vec![missing.clone(), silent.clone()], SourceFailure::TimedOut),
            (vec![missing.clone(), refused.clone()], SourceFailure::Unreachable),
        ];
        for (urls, last) in cases {
            let (view, log) = failed_update(&urls);
            assert_eq!(
                (view.phase, view.error, view.source_failure),
                (UpdateDownloadPhase::Failed, Some(UpdateError::Sources), Some(last)),
                "{urls:?}"
            );
            assert_eq!(log.len(), urls.len(), "{log:?}");
            assert!(log.iter().zip(&urls).all(|(line, url)| line.starts_with(&format!("{url}: Some("))), "{log:?}");
        }
    }

    /// A package this computer cannot write is a local failure by cause, never blamed on an
    /// address: no address is asked for it, and the download view says what to fix here.
    #[cfg(unix)]
    #[test]
    fn an_update_package_that_cannot_be_written_is_a_local_failure() {
        use std::os::unix::fs::PermissionsExt;
        let data = signed_package();
        let server = Server::start(vec![("/pkg.AppImage", Answer::File(Arc::new(data.clone())))]);
        let dir = tempfile::tempdir().unwrap();
        let staging = dir.path().join("updates");
        std::fs::create_dir(&staging).unwrap();
        std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o500)).unwrap();
        let job = package_job(&staging.join("2612.20.1"), vec![server.url("/pkg.AppImage")], &data, TEST_SIGNATURE);
        let failure = prepare(&client(), &job, |_| {}, |_, _| {}, |_| Ok(())).unwrap_err();
        std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            failure,
            DownloadFailure { error: UpdateError::Local, last: None, local: Some(LocalFailure::Permission) }
        );
        assert!(server.requests().is_empty(), "{:?}", server.requests());

        // Under a file where a folder should be: the cause is neither space nor permission.
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, b"").unwrap();
        let job = package_job(&blocker.join("2612.20.1"), vec![server.url("/pkg.AppImage")], &data, TEST_SIGNATURE);
        let failure = prepare(&client(), &job, |_| {}, |_, _| {}, |_| Ok(())).unwrap_err();
        assert_eq!((failure.error, failure.local), (UpdateError::Local, Some(LocalFailure::Other)));
        assert!(server.requests().is_empty(), "{:?}", server.requests());
    }

    /// The portable update helper's first note, which the next start writes to app.log, names the
    /// helper and its program but not the folder the program is installed in.
    #[test]
    fn the_helper_names_itself_without_the_program_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Users").join("someone").join("LizzieYzy Next");
        let staging = dir.path().join("staging");
        std::fs::create_dir_all(&staging).unwrap();
        assert_eq!(run_helper(&folder, OsStr::new("lizzieyzy-next.exe"), std::process::id(), &staging), 1);
        let notes = std::fs::read_to_string(staging.join(HELPER_LOG)).unwrap();
        let banner = notes.lines().next().unwrap();
        assert!(banner.starts_with("helper for lizzieyzy-next.exe"), "{notes}");
        assert!(!banner.contains("someone") && !banner.contains("LizzieYzy Next"), "{notes}");
    }

    /// An update that could not be undone at a link: the work folder itself as the link has its
    /// own failure; a link inside the program or inside the work folder keeps the usual one.
    #[test]
    fn the_work_folder_as_the_link_has_its_own_failure() {
        let folder = Path::new("/apps/LizzieYzy Next");
        let work = folder.join(portable::WORK_DIR_NAME);
        assert_eq!(unrecovered_error(folder, Some(&work)), UpdateError::UnrecoveredWorkFolder);
        for link in [folder.join("readboard"), work.join("new/readboard"), work.join("backup/readboard")] {
            assert_eq!(unrecovered_error(folder, Some(&link)), UpdateError::Unrecovered, "{}", link.display());
        }
        assert_eq!(unrecovered_error(folder, None), UpdateError::Unrecovered);
    }
}
