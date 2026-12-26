//! 检查更新 through the operations the page, the offer window and the platform adapter use: the
//! release manifest, the check, package preparation, installation authority and the Java import.
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD, Engine as _};

use lizzie_core::api::{
    ImportReason, ImportStatus, ImportTarget, ResourceResult as Saved, UpdateCommand, UpdateDownloadPhase, UpdateError,
    UpdateOrigin, UpdateOutcome, UpdateView,
};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::java_import::{self, JavaSource};
use lizzie_core::resources::{
    builtin_download_sites, github_accelerator, redirect_allowed, speed_test_candidates, Catalog, DownloadPlan,
    DownloadRoute, DownloadSite, Fetch, FetchResponse, ProjectMirror, ResourceError, ResourceResult, RouteKey,
    RouteObservation,
};
use lizzie_core::settings::{DownloadSettings, DownloadSource, Storage};
use lizzie_core::update::{
    self as update, AcceptedReleases, CheckOutcome, CheckResult, Discovery, FailureKind, InstallForm, InstalledApp,
    ManifestCheck, ManifestSource, Unconfirmed, UpdateChannel, UpdateSettings, BETA_POINTER, MANIFEST_SOURCES,
    STABLE_POINTER,
};
use lizzie_core::workbench::{UpdateDownloadJob, UpdateNote, UpdateStep, UpdateTask, Workbench};
use serde_json::json;

struct NoEngine;
impl Launcher for NoEngine {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("not started"))
    }
}

fn workbench(root: &Path) -> Workbench {
    Workbench::new(
        Storage::in_dirs(&root.join("config"), &root.join("data")),
        Some("zh-CN"),
        Box::new(NoEngine),
        Vec::new(),
    )
}

fn installed(form: InstallForm) -> InstalledApp {
    let (os, arch) = match form {
        InstallForm::Nsis | InstallForm::PortableZip => ("windows", "x86_64"),
        InstallForm::App => ("darwin", "aarch64"),
        _ => ("linux", "x86_64"),
    };
    InstalledApp {
        version: semver::Version::new(0, 1, 0),
        os: os.into(),
        arch: arch.into(),
        form,
        signing_configured: true,
    }
}

fn entry(name: &str) -> serde_json::Value {
    json!({"url": format!("https://example.test/{name}"), "signature": TEST_PACKAGE_SIGNATURE.as_str(), "size": 1234})
}

/// A release manifest with entries for Windows NSIS, macOS x86_64 and the Linux AppImage.
fn payload(version: &str, prerelease: bool) -> serde_json::Value {
    payload_at(version, prerelease, 42)
}

/// [`payload`] with release sequence `sequence`.
fn payload_at(version: &str, prerelease: bool, sequence: u64) -> serde_json::Value {
    json!({
        "version": version,
        "sequence": sequence,
        "prerelease": prerelease,
        "notesUrl": format!("https://example.test/releases/{version}"),
        "platforms": {
            "windows-x86_64-nsis": entry("setup.exe"),
            "darwin-x86_64-app": entry("app.tar.gz"),
            "linux-x86_64-appimage": entry("app.AppImage"),
        },
    })
}

// Independent Minisign signer; only ephemeral keys are used. Tests pass through discovery
// with the same envelope and public-key encoding the maintainer's Tauri signer emits.
static TEST_KEY: LazyLock<minisign::KeyPair> =
    LazyLock::new(|| minisign::KeyPair::generate_unencrypted_keypair().unwrap());
static TEST_PUBKEY: LazyLock<String> =
    LazyLock::new(|| STANDARD.encode(TEST_KEY.pk.to_box().unwrap().into_string()));
static TEST_PACKAGE_SIGNATURE: LazyLock<String> =
    LazyLock::new(|| sign(&TEST_KEY, "fixture update", "0.2.0"));

fn pubkey() -> &'static str {
    TEST_PUBKEY.as_str()
}

fn sign(key: &minisign::KeyPair, payload: &str, purpose: &str) -> String {
    let comment = format!("timestamp:1234\tfile:fixture\tversion:{purpose}");
    let signature = minisign::sign(Some(&key.pk), &key.sk, payload.as_bytes(), Some(&comment), None).unwrap();
    STANDARD.encode(signature.into_string())
}

fn envelope(key: &minisign::KeyPair, payload: &str, purpose: &str) -> serde_json::Value {
    json!({ "payload": payload, "signature": sign(key, payload, purpose) })
}

fn signed(payload: &serde_json::Value) -> String {
    envelope(&TEST_KEY, &payload.to_string(), "lizzieyzy-update-manifest-v1").to_string()
}

fn manifest(version: &str, prerelease: bool) -> String {
    signed(&payload(version, prerelease))
}

fn manifest_at(version: &str, prerelease: bool, sequence: u64) -> String {
    signed(&payload_at(version, prerelease, sequence))
}

/// Manifests by address; an address not listed is unreachable.
#[derive(Default)]
struct Site(HashMap<String, String>);

impl Site {
    fn with(mut self, url: &str, body: String) -> Self {
        self.0.insert(url.into(), body);
        self
    }
}

impl Fetch for Site {
    fn get(&self, url: &str, _: Option<u64>) -> ResourceResult<FetchResponse> {
        let body = self
            .0
            .get(url)
            .ok_or_else(|| ResourceError::Invalid(format!("{url} unreachable")))?;
        Ok(FetchResponse {
            status: 200,
            total_length: Some(body.len() as u64),
            content_type: None,
            content_range: None,
            body: Box::new(Cursor::new(body.clone().into_bytes())),
        })
    }
}

/// The source named `name`, wherever `MANIFEST_SOURCES` lists it: the tests that depend on the
/// order of the sources say which source comes first themselves.
fn source(name: &str) -> &'static ManifestSource {
    MANIFEST_SOURCES
        .iter()
        .find(|source| source.name == name)
        .unwrap_or_else(|| panic!("{name} is a manifest source"))
}
/// `wimi321/lizzieyzy-next`, read first.
fn a() -> &'static ManifestSource {
    source("wimi321/lizzieyzy-next")
}
/// `qiyi71w/lizzieyzy-desktop`.
fn b() -> &'static ManifestSource {
    source("qiyi71w/lizzieyzy-desktop")
}

const STABLE: UpdateChannel = UpdateChannel::Stable;
const BETA: UpdateChannel = UpdateChannel::Beta;

/// Long enough that no official read in these tests is still running when it passes.
const WAIT: Duration = Duration::from_secs(5);

/// A check of `app` on `channel` along `route`, nothing accepted before and no third-party
/// accelerator to fall back on.
fn check(app: &InstalledApp, channel: UpdateChannel, route: DownloadRoute) -> ManifestCheck {
    ManifestCheck { installed: app.clone(), channel, route, fallback: Vec::new(), mirror: None, accepted: AcceptedReleases::default() }
}

/// `check` read through `fetch`, and judged against the releases it accepted when it started.
fn settled(check: &ManifestCheck, fetch: &(dyn Fetch + Sync)) -> CheckResult {
    update::discover(check, pubkey(), WAIT, fetch).settle(&check.accepted).0
}

/// A check on 自动 with nothing accepted before.
fn discover(app: &InstalledApp, channel: UpdateChannel, site: &Site) -> CheckResult {
    settled(&check(app, channel, DownloadRoute::default()), site)
}

/// Saves 下载源 as 网络设置 does, sent from the setting saved now.
fn choose(wb: &mut Workbench, source: DownloadSource, custom_prefix: &str) -> Saved {
    let expected = wb.config().download.clone();
    let next = DownloadSettings { source, custom_prefix: custom_prefix.into() };
    wb.set_download_source(next, &expected).unwrap()
}

fn refused(key: &str) -> Saved {
    Saved::Refused { message_key: key.into() }
}

fn offered_version(result: &CheckResult) -> Option<String> {
    match &result.outcome {
        CheckOutcome::Offer(offer) => Some(offer.release.version.to_string()),
        _ => None,
    }
}

#[test]
fn a_manifest_entry_without_signature_size_or_valid_addresses_is_refused() {
    let app = installed(InstallForm::AppImage);
    let mut good = payload("0.2.0", false);
    good["pub_date"] = json!("2026-12-20T00:00:00Z");
    let result = discover(&app, STABLE, &Site::default().with(a().stable, signed(&good)));
    let CheckOutcome::Offer(offer) = result.outcome else { panic!("{result:?}") };
    assert_eq!(offer.release.sequence, 42);
    assert_eq!(offer.release.notes_url.as_deref(), Some("https://example.test/releases/0.2.0"));
    for (field, bad) in [
        ("/version", json!("latest")),
        ("/prerelease", json!(null)),
        ("/sequence", json!(0)),
        ("/sequence", json!(9_007_199_254_740_992_u64)),
        ("/pub_date", json!("yesterday")),
        ("/notesUrl", json!("file:///a")),
        ("/platforms/linux-x86_64-appimage/url", json!("file:///a")),
        ("/platforms/linux-x86_64-appimage/mirrors", json!(["ftp://m/a"])),
        ("/platforms/linux-x86_64-appimage/signature", json!("")),
        ("/platforms/linux-x86_64-appimage/size", json!(0)),
        ("/platforms", json!({})),
    ] {
        let mut malformed = good.clone();
        if field.ends_with("/mirrors") {
            malformed["platforms"]["linux-x86_64-appimage"]["mirrors"] = bad;
        } else {
            *malformed.pointer_mut(field).unwrap() = bad;
        }
        let site = Site::default().with(a().stable, signed(&malformed));
        assert_eq!(discover(&app, STABLE, &site).outcome, CheckOutcome::Failed(FailureKind::InvalidCandidate), "{field}");
    }
}

#[test]
fn only_the_program_key_and_manifest_purpose_authorize_all_release_fields() {
    let app = installed(InstallForm::AppImage);
    let mut good = payload("0.9.0", false);
    good["pub_date"] = json!("2026-12-20T00:00:00Z");
    good["platforms"]["linux-x86_64-appimage"]["mirrors"] = json!(["https://mirror.test/app.AppImage"]);
    let body = good.to_string();
    let correct = envelope(&TEST_KEY, &body, "lizzieyzy-update-manifest-v1");
    let other_key = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
    let mut missing_signature = correct.clone();
    missing_signature.as_object_mut().unwrap().remove("signature");
    // Corrupt the trusted-comment signature while keeping the message signature intact.
    let signature_box = STANDARD.decode(correct["signature"].as_str().unwrap()).unwrap();
    let signature_box = String::from_utf8(signature_box).unwrap();
    let mut lines: Vec<_> = signature_box.lines().collect();
    let mut global_signature = STANDARD.decode(lines[3]).unwrap();
    global_signature[0] ^= 1;
    let invalid_global_signature = STANDARD.encode(global_signature);
    lines[3] = &invalid_global_signature;
    let mut counterfeit = vec![
        body.clone(),
        json!({"payload": body, "signature": STANDARD.encode(lines.join("\n"))}).to_string(),
        missing_signature.to_string(),
        envelope(&other_key, &body, "lizzieyzy-update-manifest-v1").to_string(),
        // Same bytes and trusted key, but signed as a package. Even this must not be accepted.
        envelope(&TEST_KEY, &body, "0.9.0").to_string(),
    ];
    for (field, new_value) in [
        ("/version", json!("0.9.1")),
        ("/sequence", json!(43)),
        ("/pub_date", json!("2026-12-21T00:00:00Z")),
        ("/notesUrl", json!("https://untrusted.test/release")),
        ("/platforms", json!({"linux-x86_64-appimage": entry("other.AppImage")})),
        ("/platforms/linux-x86_64-appimage/url", json!("https://untrusted.test/file")),
        ("/platforms/linux-x86_64-appimage/mirrors/0", json!("https://untrusted.test/mirror")),
        ("/platforms/linux-x86_64-appimage/signature", json!(sign(&TEST_KEY, "different package bytes", "0.2.0"))),
        ("/platforms/linux-x86_64-appimage/size", json!(5678)),
    ] {
        let mut tampered = good.clone();
        *tampered.pointer_mut(field).unwrap() = new_value;
        counterfeit.push(json!({"payload": tampered.to_string(), "signature": correct["signature"]}).to_string());
    }
    for bad in counterfeit {
        let site = Site::default().with(a().stable, bad);
        let fetch = Recorded::new(&site);
        let result = settled(&check(&app, STABLE, DownloadRoute::default()), &fetch);
        assert_eq!(result.outcome, CheckOutcome::Failed(FailureKind::InvalidCandidate));
        assert_eq!(sorted(fetch.asked()), sorted(vec![a().stable.to_string(), b().stable.to_string()]));
        let with_good = site.with(b().stable, manifest("0.2.0", false));
        assert_eq!(offered_version(&discover(&app, STABLE, &with_good)).as_deref(), Some("0.2.0"));
    }

    good["prerelease"] = json!(true);
    let beta = Site::default().with(a().beta, signed(&good));
    assert_eq!(offered_version(&discover(&app, BETA, &beta)).as_deref(), Some("0.9.0"));

    let tampered = json!({"payload": good.to_string(), "signature": correct["signature"]}).to_string();
    let beta = Site::default().with(a().beta, tampered);
    let rejected = discover(&app, BETA, &beta);
    assert_eq!(rejected.beta_failure, Some(FailureKind::InvalidCandidate));
    assert!(offered_version(&rejected).is_none());
}

#[test]
fn a_build_that_cannot_update_itself_reads_nothing() {
    // An empty site: any read would fail the check instead of giving these answers.
    let empty = Site::default();
    let site = Recorded::new(&empty);
    let mut unsigned = installed(InstallForm::AppImage);
    unsigned.signing_configured = false;
    for (app, expected) in [
        (installed(InstallForm::Unpackaged), CheckOutcome::UnavailableBuild),
        (unsigned, CheckOutcome::SigningNotConfigured),
        (installed(InstallForm::Other), CheckOutcome::UnsupportedForm),
    ] {
        let result = settled(&check(&app, STABLE, DownloadRoute::default()), &site);
        assert_eq!(result.outcome, expected, "{:?}", app.form);
        assert!(site.asked().is_empty());
    }
    for key in ["", "not a public key"] {
        let check = check(&installed(InstallForm::AppImage), STABLE, DownloadRoute::default());
        let result = update::discover(&check, key, WAIT, &site).settle(&AcceptedReleases::default()).0;
        assert_eq!(result.outcome, CheckOutcome::SigningNotConfigured);
        assert!(site.asked().is_empty());
    }
}

#[test]
fn official_and_test_manifests_select_each_supported_installation() {
    let cases = [
        (InstallForm::Nsis, "x86_64", "windows-x86_64-nsis", "x64-setup.exe"),
        (InstallForm::PortableZip, "x86_64", "windows-x86_64-zip", "x64-portable.zip"),
        (InstallForm::App, "aarch64", "darwin-aarch64-app", "arm64.app.tar.gz"),
        (InstallForm::App, "x86_64", "darwin-x86_64-app", "x64.app.tar.gz"),
        (InstallForm::AppImage, "x86_64", "linux-x86_64-appimage", "x64.AppImage"),
        (InstallForm::Deb, "x86_64", "linux-x86_64-deb", "x64.deb"),
    ];
    for (channel, pointer) in [(STABLE, a().stable), (BETA, a().beta)] {
        let mut manifest = payload("0.2.0", channel == BETA);
        for (_, _, key, file) in cases {
            manifest["platforms"][key] = entry(file);
        }
        let site = Site::default().with(pointer, signed(&manifest));
        for (form, arch, key, file) in cases {
            let mut app = installed(form);
            app.arch = arch.into();
            let result = discover(&app, channel, &site);
            let CheckOutcome::Offer(offer) = result.outcome else { panic!("{key}: {result:?}") };
            assert_eq!(offer.key, key);
            assert_eq!(offer.asset.file_name(), file);
        }
    }
}

#[test]
fn the_stable_channel_offers_the_package_of_this_installation_only() {
    let site = Site::default().with(a().stable, manifest("0.2.0", false));
    let result = discover(&installed(InstallForm::Nsis), STABLE, &site);
    let CheckOutcome::Offer(offer) = &result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(
        (offer.key.as_str(), offer.asset.file_name()),
        ("windows-x86_64-nsis", "setup.exe".to_string())
    );
    // The manifest has an Intel package only: an Apple Silicon Mac gets none.
    assert_eq!(
        discover(&installed(InstallForm::App), STABLE, &site).outcome,
        CheckOutcome::NoPackage
    );
    // The portable zip is never offered the installer, and takes its own zip entry.
    assert_eq!(
        discover(&installed(InstallForm::PortableZip), STABLE, &site).outcome,
        CheckOutcome::NoPackage
    );
    let mut with_zip = payload("0.2.0", false);
    with_zip["platforms"]["windows-x86_64-zip"] = entry("portable.zip");
    let zip_site = Site::default().with(b().stable, signed(&with_zip));
    let CheckOutcome::Offer(offer) = discover(&installed(InstallForm::PortableZip), STABLE, &zip_site).outcome else {
        panic!("no zip offer")
    };
    assert_eq!(offer.key, "windows-x86_64-zip");
    // A deb installation is never offered the AppImage, and takes its own deb entry.
    assert_eq!(
        discover(&installed(InstallForm::Deb), STABLE, &site).outcome,
        CheckOutcome::NoPackage
    );
    let mut with_deb = payload("0.2.0", false);
    with_deb["platforms"]["linux-x86_64-deb"] = entry("app.deb");
    let deb_site = Site::default().with(a().stable, signed(&with_deb));
    let CheckOutcome::Offer(offer) = discover(&installed(InstallForm::Deb), STABLE, &deb_site).outcome else {
        panic!("no deb offer")
    };
    assert_eq!(
        (offer.key.as_str(), offer.asset.file_name()),
        ("linux-x86_64-deb", "app.deb".to_string())
    );

    let same = Site::default().with(a().stable, manifest("0.1.0", false));
    assert_eq!(
        discover(&installed(InstallForm::Nsis), STABLE, &same).outcome,
        CheckOutcome::NoUpdate
    );
    // 正式 never offers a test release, even a newer one.
    let test = Site::default().with(a().stable, manifest("0.3.0-beta.1", true));
    assert_eq!(
        discover(&installed(InstallForm::Nsis), STABLE, &test).outcome,
        CheckOutcome::Failed(FailureKind::InvalidCandidate)
    );
    assert_eq!(
        discover(&installed(InstallForm::Nsis), STABLE, &Site::default()).outcome,
        CheckOutcome::Failed(FailureKind::Fetch)
    );
}

/// Of a channel's sources, the manifest with the higher release sequence is current, wherever it
/// is listed and whichever version it names.
#[test]
fn the_higher_release_sequence_of_the_two_sources_is_current_whichever_it_is() {
    let app = installed(InstallForm::AppImage);
    for (newer, older) in [(a(), b()), (b(), a())] {
        let site = Site::default()
            .with(newer.stable, manifest_at("0.3.0", false, 43))
            .with(older.stable, manifest_at("0.2.0", false, 42));
        assert_eq!(offered_version(&discover(&app, STABLE, &site)).as_deref(), Some("0.3.0"), "{} newer", newer.name);
        // A higher sequence that names an earlier version withdraws the later one.
        let withdrawn = Site::default()
            .with(newer.stable, manifest_at("0.2.0", false, 44))
            .with(older.stable, manifest_at("0.3.0", false, 43));
        assert_eq!(offered_version(&discover(&app, STABLE, &withdrawn)).as_deref(), Some("0.2.0"), "{} newer", newer.name);
    }
}

#[test]
fn a_source_that_is_unreachable_or_invalid_leaves_the_other() {
    let app = installed(InstallForm::AppImage);
    let unreachable = Site::default().with(b().stable, manifest("0.2.0", false));
    let result = discover(&app, STABLE, &unreachable);
    assert_eq!(offered_version(&result).as_deref(), Some("0.2.0"));
    // Each source's result is kept for the log, the failed one too.
    let reads: Vec<_> = result
        .reads
        .iter()
        .map(|r| (r.source, r.pointer, r.result.is_ok()))
        .collect();
    assert_eq!(
        reads,
        [(a().name, STABLE_POINTER, false), (b().name, STABLE_POINTER, true)]
    );
    assert!(result.reads[0].to_string().contains("unreachable"), "{}", result.reads[0]);

    let broken = json!({"version": "0.9.0", "platforms": {"linux-x86_64-appimage": {"url": "https://e.test/a", "size": 1}}});
    let invalid = Site::default()
        .with(a().stable, broken.to_string())
        .with(b().stable, manifest("0.2.0", false));
    let result = discover(&app, STABLE, &invalid);
    assert_eq!(offered_version(&result).as_deref(), Some("0.2.0"));
    assert!(result.reads[0].to_string().contains("invalid manifest"), "{}", result.reads[0]);

    // Another source's newer test release on the 正式 pointer is passed over.
    let mislabelled = Site::default()
        .with(a().stable, manifest("0.3.0-beta.1", true))
        .with(b().stable, manifest("0.2.0", false));
    assert_eq!(
        offered_version(&discover(&app, STABLE, &mislabelled)).as_deref(),
        Some("0.2.0")
    );
}

#[test]
fn a_check_fails_only_when_every_source_fails() {
    let app = installed(InstallForm::AppImage);
    let not_json = Site::default().with(b().stable, "<html>".into());
    for (channel, site, failure) in [
        (STABLE, Site::default(), FailureKind::Fetch),
        (STABLE, not_json, FailureKind::InvalidCandidate),
        (BETA, Site::default(), FailureKind::Fetch),
    ] {
        let result = discover(&app, channel, &site);
        assert_eq!(result.outcome, CheckOutcome::Failed(failure), "{channel:?}");
        assert!(result.reads.iter().all(|r| r.result.is_err()));
        assert_eq!(result.reads.len(), MANIFEST_SOURCES.len() * if channel == BETA { 2 } else { 1 });
    }
}

#[test]
fn the_beta_channel_takes_the_highest_release_of_both_pointers_of_every_source() {
    let app = installed(InstallForm::AppImage);
    let site = Site::default()
        .with(a().stable, manifest_at("0.2.0", false, 41))
        .with(a().beta, manifest_at("0.3.0-beta.1", true, 7))
        .with(b().stable, manifest_at("0.2.1", false, 42))
        .with(b().beta, manifest_at("0.3.0-beta.2", true, 8));
    let result = discover(&app, BETA, &site);
    assert_eq!(offered_version(&result).as_deref(), Some("0.3.0-beta.2"));
    let read: Vec<_> = result.reads.iter().map(|r| (r.source, r.pointer)).collect();
    assert_eq!(
        read,
        [
            (a().name, STABLE_POINTER),
            (a().name, BETA_POINTER),
            (b().name, STABLE_POINTER),
            (b().name, BETA_POINTER)
        ]
    );
    // 正式 reads the 正式 pointers only.
    assert_eq!(offered_version(&discover(&app, STABLE, &site)).as_deref(), Some("0.2.1"));

    // Each channel counts its own sequence: the same number in the other channel is no conflict.
    let stable_newer = Site::default()
        .with(a().beta, manifest_at("0.3.0-beta.1", true, 42))
        .with(b().stable, manifest_at("0.3.0", false, 42));
    assert_eq!(
        offered_version(&discover(&app, BETA, &stable_newer)).as_deref(),
        Some("0.3.0")
    );
}

#[test]
fn the_beta_channel_reports_a_pointer_no_source_could_give() {
    let app = installed(InstallForm::AppImage);
    let beta_missing = Site::default().with(b().stable, manifest("0.2.0", false));
    let result = discover(&app, BETA, &beta_missing);
    assert_eq!(offered_version(&result).as_deref(), Some("0.2.0"));
    assert_eq!(
        (result.stable_failure, result.beta_failure),
        (None, Some(FailureKind::Fetch))
    );

    // A beta pointer at a non-test release is not trusted as the beta candidate.
    let mislabelled = Site::default()
        .with(a().stable, manifest("0.2.0", false))
        .with(b().beta, manifest("0.9.0", false));
    let result = discover(&app, BETA, &mislabelled);
    assert_eq!(offered_version(&result).as_deref(), Some("0.2.0"));
    assert_eq!(result.beta_failure, Some(FailureKind::InvalidCandidate));

    // One source's beta pointer is enough: the other's failure is only logged.
    let one_beta = Site::default()
        .with(a().stable, manifest("0.2.0", false))
        .with(b().beta, manifest("0.3.0-beta.1", true));
    let result = discover(&app, BETA, &one_beta);
    assert_eq!(offered_version(&result).as_deref(), Some("0.3.0-beta.1"));
    assert_eq!((result.stable_failure, result.beta_failure), (None, None));

    let result = discover(&app, BETA, &Site::default());
    assert_eq!(
        (result.stable_failure, result.beta_failure),
        (Some(FailureKind::Fetch), Some(FailureKind::Fetch))
    );
}

/// Only a channel's current manifest counts: a newer one without this installation's package
/// leaves no package, and an older manifest of that channel that has one is not used instead.
/// The other channel's current manifest still can be.
#[test]
fn an_older_manifest_of_a_channel_never_stands_in_for_its_current_one() {
    let app = installed(InstallForm::Deb);
    let mut with_deb = payload_at("0.2.0", false, 42);
    with_deb["platforms"]["linux-x86_64-deb"] = entry("app.deb");
    let site = Site::default()
        .with(a().stable, manifest_at("0.3.0", false, 43))
        .with(b().stable, signed(&with_deb));
    assert_eq!(discover(&app, STABLE, &site).outcome, CheckOutcome::NoPackage);
    let current = Site::default().with(b().stable, signed(&with_deb));
    let CheckOutcome::Offer(offer) = discover(&app, STABLE, &current).outcome else {
        panic!("no offer")
    };
    assert_eq!((offer.release.version.to_string(), offer.key.as_str()), ("0.2.0".into(), "linux-x86_64-deb"));
    // Nothing newer anywhere: already up to date.
    let none_newer = Site::default()
        .with(a().stable, manifest_at("0.1.0", false, 43))
        .with(b().stable, manifest_at("0.0.9", false, 42));
    assert_eq!(discover(&app, STABLE, &none_newer).outcome, CheckOutcome::NoUpdate);
    // 测试: the current test release has no package, the current release has.
    let beta = Site::default()
        .with(a().beta, manifest("0.4.0-beta.1", true))
        .with(b().stable, signed(&with_deb));
    assert_eq!(offered_version(&discover(&app, BETA, &beta)).as_deref(), Some("0.2.0"));
}

#[test]
fn between_equal_versions_a_release_goes_before_a_test_release() {
    let app = installed(InstallForm::AppImage);
    let noted = |version: &str, prerelease: bool, notes: &str| {
        let mut m = payload(version, prerelease);
        m["notesUrl"] = json!(notes);
        signed(&m)
    };
    let channels = Site::default()
        .with(a().beta, noted("0.2.0", true, "https://a.test/beta"))
        .with(b().stable, noted("0.2.0", false, "https://b.test/n"));
    let CheckOutcome::Offer(offer) = discover(&app, BETA, &channels).outcome else {
        panic!("no offer")
    };
    assert_eq!(offer.release.notes_url.as_deref(), Some("https://b.test/n"));
}

/// Answers as `Site` does, an address in `slow` only after its delay, and keeps every address
/// asked for.
struct Recorded<'a> {
    site: &'a Site,
    slow: HashMap<String, Duration>,
    asked: Mutex<Vec<String>>,
}

impl<'a> Recorded<'a> {
    fn new(site: &'a Site) -> Self {
        Recorded { site, slow: HashMap::new(), asked: Mutex::default() }
    }

    fn slow(mut self, url: &str, millis: u64) -> Self {
        self.slow.insert(url.into(), Duration::from_millis(millis));
        self
    }

    /// The addresses asked for since the last call, in the order asked.
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}

impl Fetch for Recorded<'_> {
    fn get(&self, url: &str, start: Option<u64>) -> ResourceResult<FetchResponse> {
        self.asked.lock().unwrap().push(url.into());
        if let Some(delay) = self.slow.get(url) {
            std::thread::sleep(*delay);
        }
        self.site.get(url, start)
    }
}

fn sorted<T: Ord>(mut items: Vec<T>) -> Vec<T> {
    items.sort();
    items
}

/// Whether `first` was asked for before `then`.
fn before(asked: &[String], first: &str, then: &str) -> bool {
    let at = |url: &str| asked.iter().position(|a| a == url);
    matches!((at(first), at(then)), (Some(f), Some(t)) if f < t)
}

/// Through a chosen accelerator, each manifest is read from its accelerated address first and
/// from its own address only when that fails; both reads are kept for the log.
#[test]
fn the_accelerator_is_read_before_each_github_manifest_address() {
    let app = installed(InstallForm::AppImage);
    let route = DownloadRoute::Accelerated("https://acc.test/gh/".into());
    let fast = |url: &str| format!("https://acc.test/gh/{url}");
    let site = Site::default()
        .with(&fast(a().stable), manifest_at("0.3.0", false, 43))
        .with(b().stable, manifest_at("0.2.0", false, 42));
    let fetch = Recorded::new(&site);
    let result = settled(&check(&app, STABLE, route), &fetch);
    assert_eq!(offered_version(&result).as_deref(), Some("0.3.0"));
    let asked = fetch.asked();
    assert_eq!(
        sorted(asked.clone()),
        sorted(vec![fast(a().stable), fast(b().stable), b().stable.to_string()]),
        "the accelerated address answered for the first source and failed for the second"
    );
    assert!(before(&asked, &fast(b().stable), b().stable), "{asked:?}");
    let reads: Vec<_> = result.reads.iter().map(|r| (r.url.clone(), r.result.is_ok())).collect();
    assert_eq!(
        reads,
        [(fast(a().stable), true), (fast(b().stable), false), (b().stable.to_string(), true)]
    );
    assert!(result.reads[1].to_string().contains("unreachable"), "{}", result.reads[1]);
    assert_eq!(result.stable_failure, None);
}

/// An accelerated manifest that announces the other channel than its pointer's is passed over
/// like an unreachable one: the pointer's own address is read next, and both reads are kept.
/// When every response is for the wrong channel the check fails.
#[test]
fn an_accelerated_manifest_of_the_other_channel_gives_way_to_the_direct_one() {
    let app = installed(InstallForm::AppImage);
    let route = DownloadRoute::Accelerated("https://acc.test/gh/".into());
    let fast = |url: &str| format!("https://acc.test/gh/{url}");
    // 正式: the accelerated stable pointer gives a test release, the direct one a release.
    let site = Site::default()
        .with(&fast(a().stable), manifest("0.2.0", true))
        .with(a().stable, manifest("0.3.0", false));
    let result = settled(&check(&app, STABLE, route.clone()), &site);
    assert_eq!(offered_version(&result).as_deref(), Some("0.3.0"), "{:?}", result.outcome);
    let reads: Vec<_> = result.reads.iter().take(2).map(|r| (r.url.clone(), r.result.is_ok())).collect();
    assert_eq!(reads, [(fast(a().stable), false), (a().stable.to_string(), true)]);
    assert!(result.reads[0].to_string().contains("0.2.0 is a test release"), "{}", result.reads[0]);
    // 测试: the accelerated beta pointer gives a release, the direct one a test release.
    let site = Site::default()
        .with(&fast(a().beta), manifest("0.4.0", false))
        .with(a().beta, manifest("0.3.0-beta.1", true));
    let result = settled(&check(&app, BETA, route.clone()), &site);
    assert_eq!(offered_version(&result).as_deref(), Some("0.3.0-beta.1"), "{:?}", result.outcome);
    assert_eq!(result.beta_failure, None);
    // Both addresses give a test release on the stable pointer: there is no trusted response.
    let site = Site::default()
        .with(&fast(a().stable), manifest("0.2.0", true))
        .with(a().stable, manifest("0.3.0", true));
    let result = settled(&check(&app, STABLE, route), &site);
    assert_eq!(result.outcome, CheckOutcome::Failed(FailureKind::InvalidCandidate));
}

#[test]
fn a_signed_manifest_with_a_malformed_package_signature_gives_way_to_the_direct_one() {
    let app = installed(InstallForm::AppImage);
    let route = DownloadRoute::Accelerated("https://acc.test/gh/".into());
    let fast = format!("https://acc.test/gh/{}", a().stable);
    let mut malformed = payload("0.3.0", false);
    malformed["platforms"]["linux-x86_64-appimage"]["signature"] = json!("c2ln");
    let site = Site::default().with(&fast, signed(&malformed));
    let result = settled(&check(&app, STABLE, route.clone()), &site);
    assert_eq!(result.outcome, CheckOutcome::Failed(FailureKind::InvalidCandidate));
    let site = site.with(a().stable, manifest("0.2.0", false));
    let fetch = Recorded::new(&site);
    let result = settled(&check(&app, STABLE, route), &fetch);
    assert_eq!(offered_version(&result).as_deref(), Some("0.2.0"));
    let asked = fetch.asked();
    let fast_b = format!("https://acc.test/gh/{}", b().stable);
    assert_eq!(sorted(asked.clone()), sorted(vec![fast.clone(), a().stable.to_string(), fast_b.clone(), b().stable.to_string()]));
    assert!(before(&asked, &fast, a().stable) && before(&asked, &fast_b, b().stable), "{asked:?}");
}

/// The releases accepted from a check of `channel` that reads `manifest` at the first source.
fn accepting(channel: UpdateChannel, manifest: String) -> AcceptedReleases {
    let pointer = if channel == BETA { a().beta } else { a().stable };
    let site = Site::default().with(pointer, manifest);
    let found = update::discover(&check(&installed(InstallForm::AppImage), channel, DownloadRoute::default()), pubkey(), WAIT, &site);
    found.settle(&AcceptedReleases::default()).1
}

/// A chosen accelerator's manifests can offer a newer release, but GitHub is asked only when the
/// accelerator fails, so with nothing newer the check cannot say this is the latest version.
#[test]
fn a_chosen_accelerators_manifests_alone_cannot_confirm_the_latest_version() {
    let app = installed(InstallForm::AppImage);
    let route = DownloadRoute::Accelerated("https://acc.test/gh/".into());
    let fast = |url: &str| format!("https://acc.test/gh/{url}");
    let site = Site::default()
        .with(&fast(a().stable), manifest("0.1.0", false))
        .with(&fast(b().stable), manifest("0.1.0", false));
    let fetch = Recorded::new(&site);
    let result = settled(&check(&app, STABLE, route.clone()), &fetch);
    assert_eq!(result.outcome, CheckOutcome::Unconfirmed(Unconfirmed::ThirdPartyOnly));
    assert!(fetch.asked().iter().all(|url| url.starts_with("https://acc.test/")));
    // GitHub answered for the second source: the same release, confirmed.
    let site = Site::default()
        .with(&fast(a().stable), manifest("0.1.0", false))
        .with(b().stable, manifest("0.1.0", false));
    assert_eq!(settled(&check(&app, STABLE, route.clone()), &site).outcome, CheckOutcome::NoUpdate);
    let newer = Site::default().with(&fast(a().stable), manifest("0.2.0", false));
    assert_eq!(offered_version(&settled(&check(&app, STABLE, route), &newer)).as_deref(), Some("0.2.0"));
}

/// Only an official read of a channel's current manifest confirms there is no newer version: an
/// official manifest older than an accelerator's copy does not.
#[test]
fn an_older_official_manifest_does_not_confirm_a_newer_accelerated_one() {
    let app = installed(InstallForm::AppImage);
    let route = DownloadRoute::Accelerated("https://acc.test/gh/".into());
    let fast = |url: &str| format!("https://acc.test/gh/{url}");
    let site = Site::default()
        .with(&fast(a().stable), manifest_at("0.1.0", false, 102))
        .with(b().stable, manifest_at("0.1.0", false, 101));
    let result = settled(&check(&app, STABLE, route.clone()), &site);
    assert_eq!(result.outcome, CheckOutcome::Unconfirmed(Unconfirmed::ThirdPartyOnly));
    let site = site.with(b().stable, manifest_at("0.1.0", false, 102));
    assert_eq!(settled(&check(&app, STABLE, route), &site).outcome, CheckOutcome::NoUpdate);
}

/// An accelerator's copy older than the release this installation accepted is not usable: that
/// manifest is read at GitHub next, and no other accelerator is asked.
#[test]
fn a_chosen_accelerators_older_copy_gives_way_to_github() {
    let app = installed(InstallForm::AppImage);
    let route = DownloadRoute::Accelerated("https://acc.test/gh/".into());
    let fast = |url: &str| format!("https://acc.test/gh/{url}");
    let mut stale = check(&app, STABLE, route);
    stale.accepted = accepting(STABLE, manifest_at("0.2.0", false, 43));
    let site = Site::default()
        .with(&fast(a().stable), manifest_at("0.3.0", false, 42))
        .with(a().stable, manifest_at("0.2.0", false, 43))
        .with(&fast(b().stable), manifest_at("0.2.0", false, 43));
    let fetch = Recorded::new(&site);
    let result = settled(&stale, &fetch);
    assert_eq!(offered_version(&result).as_deref(), Some("0.2.0"), "never the older copy's later version");
    let asked = fetch.asked();
    assert_eq!(sorted(asked.clone()), sorted(vec![fast(a().stable), a().stable.to_string(), fast(b().stable)]));
    assert!(before(&asked, &fast(a().stable), a().stable), "{asked:?}");
    assert!(result.reads[0].result.is_err(), "{}", result.reads[0]);
}

/// Every source of a channel is read and compared: a fast source's older manifest does not end
/// the check before a slow source's newer one, and a slow older one does not replace a newer one.
#[test]
fn a_fast_older_manifest_does_not_decide_before_a_slow_newer_one() {
    let app = installed(InstallForm::AppImage);
    let site = Site::default()
        .with(a().stable, manifest_at("0.2.0", false, 100))
        .with(b().stable, manifest_at("0.3.0", false, 101));
    for slow in [b().stable, a().stable] {
        let fetch = Recorded::new(&site).slow(slow, 300);
        let result = settled(&check(&app, STABLE, DownloadRoute::default()), &fetch);
        assert_eq!(offered_version(&result).as_deref(), Some("0.3.0"), "{slow} slow");
    }
}

/// 自动 asks the third-party accelerators only for a channel no official address gave a usable
/// manifest in time, through every one of them. Their manifest can offer a newer release but not
/// confirm there is none, and an official answer arriving later still counts.
#[test]
fn automatic_asks_accelerators_only_when_official_sources_do_not_answer_in_time() {
    let app = installed(InstallForm::AppImage);
    let acc = |url: &str| format!("https://acc.test/gh/{url}");
    let auto = |channel| ManifestCheck { fallback: vec!["https://acc.test/gh/".into()], ..check(&app, channel, DownloadRoute::Official) };
    let read = |check: &ManifestCheck, fetch: &Recorded| {
        update::discover(check, pubkey(), Duration::from_secs(1), fetch).settle(&check.accepted).0
    };
    // An official source answers: no third-party request.
    let site = Site::default()
        .with(a().stable, manifest("0.2.0", false))
        .with(&acc(b().stable), manifest("0.2.0", false));
    let fetch = Recorded::new(&site);
    assert_eq!(offered_version(&read(&auto(STABLE), &fetch)).as_deref(), Some("0.2.0"));
    assert_eq!(sorted(fetch.asked()), sorted(vec![a().stable.to_string(), b().stable.to_string()]));
    // None does: every accelerated address of the channel is read, and a newer release offered.
    let site = Site::default().with(&acc(b().stable), manifest("0.2.0", false));
    let fetch = Recorded::new(&site);
    assert_eq!(offered_version(&read(&auto(STABLE), &fetch)).as_deref(), Some("0.2.0"));
    assert_eq!(
        sorted(fetch.asked()),
        sorted(vec![a().stable.to_string(), b().stable.to_string(), acc(a().stable), acc(b().stable)])
    );
    let site = Site::default().with(&acc(b().stable), manifest("0.1.0", false));
    let result = read(&auto(STABLE), &Recorded::new(&site));
    assert_eq!(result.outcome, CheckOutcome::Unconfirmed(Unconfirmed::ThirdPartyOnly));
    // Too slow: the accelerators are read meanwhile, and the official newer release decides.
    let site = Site::default()
        .with(a().stable, manifest_at("0.3.0", false, 43))
        .with(&acc(a().stable), manifest_at("0.2.0", false, 42));
    let fetch = Recorded::new(&site).slow(a().stable, 2000);
    assert_eq!(offered_version(&read(&auto(STABLE), &fetch)).as_deref(), Some("0.3.0"));
    assert!(fetch.asked().contains(&acc(a().stable)));
    // Only the channel without an official answer goes to the accelerators.
    let site = Site::default()
        .with(a().stable, manifest("0.1.0", false))
        .with(&acc(a().beta), manifest_at("0.2.0-beta.1", true, 5));
    let fetch = Recorded::new(&site);
    assert_eq!(offered_version(&read(&auto(BETA), &fetch)).as_deref(), Some("0.2.0-beta.1"));
    let asked = fetch.asked();
    let third_party: Vec<_> = asked.iter().filter(|url| url.starts_with("https://acc.test/")).collect();
    assert_eq!(sorted(third_party), sorted(vec![&acc(a().beta), &acc(b().beta)]), "{asked:?}");
}

/// One release sequence is one signed manifest: two that differ stop the whole check, whichever
/// source or channel they came from, and nothing is accepted. The same manifest twice is fine.
#[test]
fn two_different_manifests_with_one_release_sequence_stop_the_check() {
    let app = installed(InstallForm::AppImage);
    let noted = |notes: &str| {
        let mut m = payload("0.2.0", false);
        m["notesUrl"] = json!(notes);
        signed(&m)
    };
    let same = Site::default()
        .with(a().stable, manifest("0.2.0", false))
        .with(b().stable, manifest("0.2.0", false));
    assert_eq!(offered_version(&discover(&app, STABLE, &same)).as_deref(), Some("0.2.0"));
    let differ = Site::default()
        .with(a().stable, noted("https://a.test/n"))
        .with(b().stable, noted("https://b.test/n"));
    let found = update::discover(&check(&app, STABLE, DownloadRoute::default()), pubkey(), WAIT, &differ);
    let (result, accepted) = found.settle(&AcceptedReleases::default());
    assert_eq!((result.outcome, accepted), (CheckOutcome::Conflict, AcceptedReleases::default()));
    // A conflict in the test channel stops the release channel's offer too.
    let beta = Site::default()
        .with(a().stable, manifest_at("0.3.0", false, 50))
        .with(a().beta, manifest_at("0.4.0-beta.1", true, 9))
        .with(b().beta, manifest_at("0.4.0-beta.2", true, 9));
    assert_eq!(discover(&app, BETA, &beta).outcome, CheckOutcome::Conflict);
    // A manifest that differs from the one accepted with its sequence: the record stays.
    let mut known = check(&app, STABLE, DownloadRoute::default());
    known.accepted = accepting(STABLE, manifest_at("0.2.0", false, 43));
    let replaced = Site::default().with(b().stable, manifest_at("0.3.0", false, 43));
    let (result, next) = update::discover(&known, pubkey(), WAIT, &replaced).settle(&known.accepted);
    assert_eq!((result.outcome, next), (CheckOutcome::Conflict, known.accepted.clone()));
}

/// Each channel accepts its own highest release sequence; a check of 正式 leaves 测试's record.
#[test]
fn each_channel_accepts_its_own_highest_release_sequence() {
    let app = installed(InstallForm::AppImage);
    let site = Site::default()
        .with(a().stable, manifest_at("0.2.0", false, 43))
        .with(b().stable, manifest_at("0.1.0", false, 41))
        .with(b().beta, manifest_at("0.3.0-beta.1", true, 7));
    let found = update::discover(&check(&app, BETA, DownloadRoute::default()), pubkey(), WAIT, &site);
    let (_, accepted) = found.settle(&AcceptedReleases::default());
    let sequence = |a: &Option<update::AcceptedRelease>| a.as_ref().map(|a| a.sequence);
    assert_eq!((sequence(&accepted.stable), sequence(&accepted.beta)), (Some(43), Some(7)));
    let newer = Site::default().with(a().stable, manifest_at("0.2.1", false, 44));
    let found = update::discover(&check(&app, STABLE, DownloadRoute::default()), pubkey(), WAIT, &newer);
    let (_, next) = found.settle(&accepted);
    assert_eq!((sequence(&next.stable), next.beta), (Some(44), accepted.beta));
}

/// Manifests older than the accepted release are not used, and never say this is the latest
/// version; in a 测试 check, a channel with only older ones is reported as incomplete.
#[test]
fn manifests_older_than_the_accepted_release_never_say_this_is_the_latest() {
    let app = installed(InstallForm::AppImage);
    let mut known = check(&app, STABLE, DownloadRoute::default());
    known.accepted = accepting(STABLE, manifest_at("0.2.0", false, 43));
    let replay = Site::default()
        .with(a().stable, manifest_at("0.3.0", false, 42))
        .with(b().stable, manifest_at("0.3.0", false, 42));
    let (result, next) = update::discover(&known, pubkey(), WAIT, &replay).settle(&known.accepted);
    assert_eq!(result.outcome, CheckOutcome::Unconfirmed(Unconfirmed::Outdated));
    assert_eq!(next, known.accepted);
    assert!(result.reads.iter().all(|r| r.result.is_err()), "{:?}", result.reads);
    // The accepted release itself is current.
    let current = replay.with(a().stable, manifest_at("0.2.0", false, 43));
    assert_eq!(offered_version(&settled(&known, &current)).as_deref(), Some("0.2.0"));

    let mut both = check(&app, BETA, DownloadRoute::default());
    both.accepted = AcceptedReleases {
        stable: known.accepted.stable.clone(),
        beta: accepting(BETA, manifest_at("0.3.0-beta.2", true, 9)).beta,
    };
    let site = Site::default()
        .with(a().stable, manifest_at("0.2.0", false, 43))
        .with(a().beta, manifest_at("0.4.0-beta.1", true, 8));
    let result = settled(&both, &site);
    assert_eq!(offered_version(&result).as_deref(), Some("0.2.0"));
    assert_eq!((result.stable_failure, result.beta_failure), (None, Some(FailureKind::Outdated)));
}

/// 自定义's address: an `https://` address is saved ending in `/`; anything else is refused with
/// its reason and the saved setting stays. 自定义 needs an address; another source keeps it.
#[test]
fn the_custom_address_takes_only_an_https_address() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let saved = |wb: &Workbench| wb.resource_snapshot().download;
    let custom = |prefix: &str| DownloadSettings { source: DownloadSource::Custom, custom_prefix: prefix.into() };
    assert_eq!(choose(&mut wb, DownloadSource::Custom, " https://acc.test/gh "), Saved::Done);
    assert_eq!(saved(&wb), custom("https://acc.test/gh/"));
    for refused_address in ["http://acc.test/", "acc.test", "ftp://acc.test/", "https://", "https://acc.test/?x=1", "https://acc .test/"] {
        assert_eq!(choose(&mut wb, DownloadSource::Custom, refused_address), refused("Network.githubAcceleratorInvalid"), "{refused_address}");
        assert_eq!(saved(&wb), custom("https://acc.test/gh/"), "{refused_address}");
    }
    assert_eq!(saved(&workbench(dir.path())), custom("https://acc.test/gh/"), "kept for the next start");
    assert_eq!(choose(&mut wb, DownloadSource::Custom, ""), refused("Network.githubAcceleratorInvalid"));
    assert_eq!(choose(&mut wb, DownloadSource::Auto, "https://acc.test/gh/"), Saved::Done);
    assert_eq!(saved(&wb), DownloadSettings { source: DownloadSource::Auto, custom_prefix: "https://acc.test/gh/".into() });
}

/// Where an accelerator's answer may send a download: over HTTPS within its own site or to
/// GitHub's hosts, nowhere else. GitHub's and other official addresses follow their redirects.
#[test]
fn an_accelerator_hands_a_download_on_only_within_its_site_or_to_github() {
    let through = "https://acc.test/gh/https://github.com/o/r/releases/download/v1/a.zip";
    for allowed in [
        "https://acc.test/cache/a.zip",
        "https://github.com/o/r/releases/download/v1/a.zip",
        "https://objects.githubusercontent.com/a",
        "https://release-assets.githubusercontent.com/a",
    ] {
        assert!(redirect_allowed(through, allowed), "{allowed}");
    }
    for refused in [
        "https://other.test/a.zip",
        "http://acc.test/cache/a.zip",
        "https://acc.test:8443/a.zip",
        "http://github.com/o/r/releases/download/v1/a.zip",
        "https://github.com.other.test/a.zip",
        "https://othergithubusercontent.com/a",
        "not an address",
    ] {
        assert!(!redirect_allowed(through, refused), "{refused}");
    }
    for official in ["https://github.com/o/r/releases/download/v1/a.zip", "https://media.katagotraining.org/a.bin.gz"] {
        assert!(redirect_allowed(official, "https://cdn.test/a"), "{official}");
    }
}

/// The custom address's format, the same table as the interface's check
/// (`ui/tests/githubAccelerator.test.ts`): only text that starts with `https://` and names a host
/// right after it, with no user name or password before it, in visible ASCII without `\`, `?` or
/// `#`; spaces, tabs and line breaks around it are dropped. Anything else is refused and the saved
/// value stays.
#[test]
fn the_accelerator_is_saved_only_in_the_format_the_interface_checks() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let saved = |wb: &Workbench| wb.resource_snapshot().download.custom_prefix;
    for (input, kept) in [
        ("", ""),
        (" \thttps://acc.test/gh\r\n", "https://acc.test/gh/"),
        ("https://acc.test/", "https://acc.test/"),
        ("https://acc.test:8443/gh/", "https://acc.test:8443/gh/"),
    ] {
        assert_eq!(choose(&mut wb, DownloadSource::Auto, input), Saved::Done, "{input:?}");
        assert_eq!(saved(&wb), kept, "{input:?}");
    }
    for input in [
        "https:mirror.example/",
        "https:/mirror.example/",
        "https:///mirror.example/",
        "HTTPS://acc.test/",
        "http://acc.test/",
        "https://",
        "https://acc.test/?x=1",
        "https://acc.test/#top",
        "https://acc.test\\gh/",
        "https://acc .test/",
        "https://acc.test/\u{85}",
        "\u{85}https://acc.test/",
        "\u{a0}https://acc.test/",
        "https://acc.test/\u{3000}",
        "https://bücher.example/",
        "https://user@acc.test/",
        "https://user:secret@acc.test/gh/",
        "https://:secret@acc.test/",
        "https://@acc.test/",
        " https://user:secret@acc.test",
    ] {
        assert_eq!(choose(&mut wb, DownloadSource::Auto, input), refused("Network.githubAcceleratorInvalid"), "{input:?}");
        assert_eq!(saved(&wb), "https://acc.test:8443/gh/", "{input:?}");
    }
}

/// An accelerator saved with a user name or password (taken before the format refused it)
/// becomes 自定义 with that address as it was, which is not used: the check and the package
/// download go to GitHub alone, not to the address, the mirror or any other accelerator. The
/// settings file is not rewritten, and once the address is corrected it is used.
#[test]
fn a_saved_accelerator_with_credentials_is_not_used_and_the_settings_file_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    // As an earlier version wrote it, before the format refused credentials.
    let file = dir.path().join("config/config.json");
    let legacy = r#"{"download":{"githubAccelerator":"https://user:secret@acc.test/"}}"#;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, legacy).unwrap();

    let mut wb = started(dir.path(), None);
    let raw = DownloadSettings { source: DownloadSource::Custom, custom_prefix: "https://user:secret@acc.test/".into() };
    assert_eq!(wb.resource_snapshot().download, raw);
    let check = match wb.update(UpdateCommand::Check).unwrap().task {
        Some(UpdateTask::Check(job)) => job,
        other => panic!("expected a check, got {other:?}"),
    };
    assert_eq!(check.check.route, DownloadRoute::Github);
    wb.complete_update_check(check.id, mirrored_offer("0.2.0"));
    let offer = offer_id(&mut wb);
    let job = download(wb.update(UpdateCommand::Update { offer }).unwrap());
    let github = "https://github.com/qiyi71w/lizzieyzy-desktop/releases/download/tauri-next/app-0.2.0.AppImage";
    assert_eq!(job.spec.urls, [github]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), legacy);
    // Sent back unchanged with another source it stays; corrected, it is used.
    assert_eq!(choose(&mut wb, DownloadSource::Custom, "https://user:secret@acc.test/"), Saved::Done);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), legacy, "nothing to save");
    wb.update(UpdateCommand::Cancel).unwrap();
    wb.complete_update_download(job.id, Err(None));
    assert_eq!(choose(&mut wb, DownloadSource::Custom, "https://acc.test/"), Saved::Done);
    let retry = download(wb.update(UpdateCommand::Retry).unwrap());
    assert_eq!(retry.spec.urls, [format!("https://acc.test/{github}").as_str(), github]);
}

// ------------------------------------------------------------------ 下载源

/// The settings of earlier versions, an 更新源 order and a GitHub download accelerator, become
/// one 下载源 when read: either 更新源 with no accelerator is 自动, an accelerator is 自定义 with
/// its address. Reading writes nothing, so every start reads the same; the first save writes the
/// new form, after which the earlier keys are gone and nothing is converted again.
#[test]
fn earlier_update_source_and_accelerator_settings_become_one_download_source() {
    let auto = DownloadSettings::default();
    let custom = DownloadSettings { source: DownloadSource::Custom, custom_prefix: "https://acc.test/gh/".into() };
    for (legacy, expected) in [
        (r#"{"update":{"source":"Official"},"download":{"githubAccelerator":""}}"#, &auto),
        (r#"{"update":{"source":"Github","autoCheck":true}}"#, &auto),
        (r#"{"update":{"source":"Github"},"download":{"githubAccelerator":"https://acc.test/gh/"}}"#, &custom),
        (r#"{"download":{"githubAccelerator":"https://acc.test/gh/"}}"#, &custom),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config/config.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, legacy).unwrap();
        for _ in 0..2 {
            assert_eq!(&started(dir.path(), None).resource_snapshot().download, expected, "{legacy}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), legacy, "{legacy}");
        }
        let mut wb = started(dir.path(), None);
        assert_eq!(view(&mut wb).settings.auto_check, legacy.contains("autoCheck"), "the update options stay");
        assert_eq!(choose(&mut wb, DownloadSource::GithubOnly, &expected.custom_prefix), Saved::Done);
        let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(written.pointer("/update/source"), None, "{written}");
        assert_eq!(written.pointer("/download/githubAccelerator"), None, "{written}");
        assert_eq!(written["download"], json!({"source": {"type": "GithubOnly"}, "customPrefix": expected.custom_prefix}), "{written}");
        let again = DownloadSettings { source: DownloadSource::GithubOnly, ..expected.clone() };
        assert_eq!(started(dir.path(), None).resource_snapshot().download, again, "{legacy}");
    }
}

/// A 下载源 the settings file cannot take is not in force: the earlier file and setting stay, and
/// the next start reads them as before.
#[cfg(unix)]
#[test]
fn a_download_source_that_cannot_be_saved_keeps_the_earlier_settings() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let file = config.join("config.json");
    let legacy = r#"{"download":{"githubAccelerator":"https://acc.test/gh/"}}"#;
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(&file, legacy).unwrap();
    let mut wb = started(dir.path(), None);
    let before = wb.resource_snapshot().download;
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o500)).unwrap();
    let expected = wb.config().download.clone();
    let result = wb.set_download_source(DownloadSettings { source: DownloadSource::GithubOnly, ..expected.clone() }, &expected);
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(result.is_err(), "{result:?}");
    assert_eq!(wb.resource_snapshot().download, before);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), legacy);
    assert_eq!(started(dir.path(), None).resource_snapshot().download, before);
}

/// 网络设置 saves its draft with 保存设置, 检查更新 at once. A draft opened before 检查更新 saved
/// another 下载源 does not write over it: it is refused, and the setting stays as 检查更新 saved
/// it. A draft sent unchanged, or one matching what is saved, saves nothing and is no refusal.
#[test]
fn a_stale_draft_does_not_write_over_a_download_source_saved_elsewhere() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let opened = wb.config().download.clone();
    assert_eq!(choose(&mut wb, DownloadSource::GithubOnly, ""), Saved::Done, "检查更新 saves at once");
    let draft = DownloadSettings { source: DownloadSource::Custom, custom_prefix: "https://acc.test/".into() };
    assert_eq!(wb.set_download_source(draft, &opened).unwrap(), refused("Network.downloadSourceChanged"));
    assert_eq!(wb.config().download.source, DownloadSource::GithubOnly);
    let same = DownloadSettings { source: DownloadSource::GithubOnly, custom_prefix: String::new() };
    assert_eq!(wb.set_download_source(same, &opened).unwrap(), Saved::Done);
    assert_eq!(workbench(dir.path()).config().download.source, DownloadSource::GithubOnly);
}

/// A built-in accelerator is chosen by its id: reordering the list keeps it, a site the list does
/// not offer cannot be chosen, and a chosen one the list no longer offers sends nothing to it or
/// to another site in its place (the update check reads GitHub alone).
#[test]
fn a_chosen_site_is_kept_by_its_id_and_never_replaced_by_another() {
    let site = |id: &str, prefix: &str| DownloadSite { id: id.into(), name: id.into(), prefix: prefix.into() };
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), None);
    wb.set_download_sites(vec![site("one", "https://one.test/"), site("two", "https://two.test/gh/")]);
    assert_eq!(choose(&mut wb, DownloadSource::Site { id: "three".into() }, ""), refused("Network.downloadSiteUnavailable"));
    assert_eq!(choose(&mut wb, DownloadSource::Site { id: "two".into() }, ""), Saved::Done);
    wb.set_download_sites(vec![site("two", "https://two.test/gh/"), site("one", "https://one.test/")]);
    let route = |wb: &mut Workbench| match wb.update(UpdateCommand::Check).unwrap().task {
        Some(UpdateTask::Check(job)) => {
            wb.complete_update_check(job.id, Discovery::failed(FailureKind::Fetch, Vec::new()));
            job.check.route
        }
        other => panic!("expected a check, got {other:?}"),
    };
    assert_eq!(route(&mut wb), DownloadRoute::Accelerated("https://two.test/gh/".into()));
    wb.set_download_sites(vec![site("one", "https://one.test/")]);
    assert_eq!(route(&mut wb), DownloadRoute::Github);
    assert_eq!(wb.resource_snapshot().download.source, DownloadSource::Site { id: "two".into() }, "kept as chosen");
}

// ------------------------------------------------------------------ the coordinator

/// What a check of the test installation on 自动 read from `site`, for the workbench to judge.
fn read_from(site: &Site) -> Discovery {
    update::discover(&check(&installed(InstallForm::AppImage), STABLE, DownloadRoute::default()), pubkey(), WAIT, site)
}

fn offer_result(version: &str) -> Discovery {
    read_from(&Site::default().with(a().stable, manifest(version, false)))
}

fn started(dir: &Path, settings: Option<UpdateSettings>) -> Workbench {
    if let Some(settings) = settings {
        // Saved in an earlier run.
        let mut wb = workbench(dir);
        wb.update(UpdateCommand::Settings { settings }).unwrap();
    }
    let mut wb = workbench(dir);
    wb.set_update_installation(installed(InstallForm::AppImage), dir.join("cache/updates"));
    wb
}

fn view(wb: &mut Workbench) -> UpdateView {
    wb.view(false).update
}

fn check_id(step: UpdateStep) -> u64 {
    match step.task {
        Some(UpdateTask::Check(job)) => job.id,
        other => panic!("expected a check, got {other:?}"),
    }
}

fn download(step: UpdateStep) -> UpdateDownloadJob {
    match step.task {
        Some(UpdateTask::Download(job)) => job,
        other => panic!("expected a download, got {other:?}"),
    }
}

fn offer_id(wb: &mut Workbench) -> u64 {
    view(wb).result.and_then(|r| r.offer).expect("an offer").id
}

const AUTO: UpdateSettings = UpdateSettings {
    auto_check: true,
    auto_download: false,
    channel: UpdateChannel::Stable,
};

#[test]
fn turning_on_the_automatic_check_applies_from_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), None);
    assert!(wb.update_application_ready().task.is_none(), "off by default");
    wb.update(UpdateCommand::Settings { settings: AUTO }).unwrap();
    let v = view(&mut wb);
    assert!(
        v.settings.auto_check && !v.auto_check_active,
        "saved, shown as 下次启动生效"
    );
    assert!(wb.update_application_ready().task.is_none());
    drop(wb);

    let mut wb = started(dir.path(), None);
    assert!(view(&mut wb).auto_check_active);
    let id = check_id(wb.update_application_ready());
    assert!(
        wb.update_application_ready().task.is_none(),
        "one automatic check per run"
    );
    assert_eq!(view(&mut wb).origin, Some(UpdateOrigin::Automatic));
    // The automatic offer is shown once without anything downloading.
    let step = wb.complete_update_check(id, offer_result("0.2.0"));
    assert!(step.task.is_none());
    let v = view(&mut wb);
    assert_eq!((v.remind, v.download.phase), (1, UpdateDownloadPhase::None));
}

#[test]
fn automatic_download_prepares_but_only_update_now_installs() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(
        dir.path(),
        Some(UpdateSettings {
            auto_download: true,
            ..AUTO
        }),
    );
    let id = check_id(wb.update_application_ready());
    let job = download(wb.complete_update_check(id, offer_result("0.2.0")));
    assert_eq!(job.dir, dir.path().join("cache/updates/0.2.0"));
    assert_eq!(view(&mut wb).remind, 0, "shown once prepared");
    assert!(wb.update_download_progress(job.id, 600, Some(1234)));
    let v = view(&mut wb).download;
    assert_eq!(
        (v.phase, v.started, v.bytes, v.total),
        (UpdateDownloadPhase::Downloading, true, 600, 1234)
    );

    let package = job.dir.join("app.AppImage");
    let step = wb.complete_update_download(job.id, Ok(package.clone()));
    assert!(step.task.is_none(), "an automatic download never installs");
    let v = view(&mut wb);
    assert_eq!(
        (v.download.phase, v.remind, v.installing),
        (UpdateDownloadPhase::Ready, 1, false)
    );

    // 立即更新 for an offer that is no longer current does nothing.
    let offer = offer_id(&mut wb);
    assert!(wb
        .update(UpdateCommand::Update { offer: offer + 1 })
        .unwrap()
        .task
        .is_none());
    let step = wb.update(UpdateCommand::Update { offer }).unwrap();
    let Some(UpdateTask::Install(install)) = step.task else {
        panic!("expected the installation")
    };
    assert_eq!((install.form, install.path), (InstallForm::AppImage, package));
    let v = view(&mut wb);
    assert!(v.installing && v.busy);
}

#[test]
fn a_dated_release_is_offered_over_0_1_0_under_its_display_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), None);
    let id = check_id(wb.update(UpdateCommand::Check).unwrap());
    wb.complete_update_check(id, offer_result("2612.20.1"));
    let v = view(&mut wb);
    let offer = v.result.and_then(|r| r.offer).expect("2612.20.1 is newer than 0.1.0");
    assert_eq!(
        (offer.version.as_str(), offer.current_version.as_str(), v.current_version.as_str()),
        ("next-2026-12-20.1", "0.1.0", "0.1.0")
    );
}

#[test]
fn update_now_downloads_pauses_resumes_and_installs() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), None);
    let id = check_id(wb.update(UpdateCommand::Check).unwrap());
    assert!(
        wb.update(UpdateCommand::Check).unwrap().task.is_none(),
        "one check at a time"
    );
    wb.complete_update_check(id, offer_result("0.2.0"));
    assert_eq!(view(&mut wb).remind, 1, "a manual check's offer is shown");

    let offer = offer_id(&mut wb);
    let job = download(wb.update(UpdateCommand::Update { offer }).unwrap());
    assert!(!view(&mut wb).download.started, "准备下载... until progress arrives");
    wb.update_download_progress(job.id, 100, Some(1234));
    wb.update(UpdateCommand::TogglePause).unwrap();
    assert!(job.cancel.load(Ordering::Acquire), "pausing stops the transfer");
    assert!(
        !wb.update_download_progress(job.id, 200, Some(1234)),
        "late progress is ignored"
    );
    wb.complete_update_download(job.id, Err(None));
    assert_eq!(view(&mut wb).download.phase, UpdateDownloadPhase::Paused);
    assert!(view(&mut wb).busy, "a paused download still holds 检查更新");

    let resumed = download(wb.update(UpdateCommand::TogglePause).unwrap());
    assert_eq!(
        (resumed.dir.clone(), resumed.spec.file_name.clone()),
        (job.dir.clone(), job.spec.file_name.clone())
    );
    assert!(
        wb.complete_update_download(job.id, Ok(PathBuf::from("stale")))
            .task
            .is_none(),
        "an old transfer's result is dropped"
    );
    wb.update_download_verifying(resumed.id);
    assert!(view(&mut wb).download.verifying);
    let step = wb.complete_update_download(resumed.id, Ok(resumed.dir.join("app.AppImage")));
    assert!(
        matches!(step.task, Some(UpdateTask::Install(_))),
        "立即更新 installs once prepared"
    );

    // The handover failed: the package stays ready for another try, with the system's reason.
    assert!(wb.update_install_failed(
        UpdateError::PackageManager,
        Some("Could not get lock /var/lib/dpkg/lock-frontend".into())
    ));
    let v = view(&mut wb);
    assert_eq!(
        (v.installing, v.download.phase, v.download.error, v.download.detail.as_deref()),
        (
            false,
            UpdateDownloadPhase::Ready,
            Some(UpdateError::PackageManager),
            Some("Could not get lock /var/lib/dpkg/lock-frontend")
        )
    );
    assert!(matches!(
        wb.update(UpdateCommand::Update { offer }).unwrap().task,
        Some(UpdateTask::Install(_))
    ));
    let v = view(&mut wb);
    assert_eq!(
        (v.installing, v.download.error, v.download.detail),
        (true, None, None),
        "another try starts clean"
    );
    // A package that no longer verifies is discarded instead.
    assert!(wb.update_install_failed(UpdateError::Integrity, None));
    assert_eq!(view(&mut wb).download.phase, UpdateDownloadPhase::Failed);
}

/// 暂停 then 继续 before the stopped transfer's worker ends: what that worker saw of its sources
/// is dropped like any stopped transfer's, while the transfer 继续 starts records its own.
#[test]
fn a_transfer_paused_and_resumed_before_it_ended_records_no_source_failure() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), None);
    let id = check_id(wb.update(UpdateCommand::Check).unwrap());
    wb.complete_update_check(id, offer_result("0.2.0"));
    let offer = offer_id(&mut wb);
    let job = download(wb.update(UpdateCommand::Update { offer }).unwrap());
    let (_, _, epoch, env) = wb.prepare_update_download_route(&job);
    let failed = RouteObservation {
        adaptive: true,
        winner: None,
        winner_selected: false,
        evicted: vec![RouteKey::Github],
        failed: vec![RouteKey::Github],
    };
    wb.update(UpdateCommand::TogglePause).unwrap();
    assert!(wb.update(UpdateCommand::TogglePause).unwrap().task.is_none(), "继续 waits for the stopped worker");
    assert!(!wb.record_update_download_route(job.id, &failed, epoch, &env));
    let now = wb.route_clock().now();
    assert_eq!(wb.route_memory().failure_count(&RouteKey::Github, now), 0);

    let resumed = download(wb.complete_update_download(job.id, Err(None)));
    assert!(wb.record_update_download_route(resumed.id, &failed, epoch, &env));
    assert_eq!(wb.route_memory().failure_count(&RouteKey::Github, now), 1);
}

#[test]
fn a_cancelled_or_failed_download_can_be_retried() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), None);
    let id = check_id(wb.update(UpdateCommand::Check).unwrap());
    wb.complete_update_check(id, offer_result("0.2.0"));
    let offer = offer_id(&mut wb);
    let job = download(wb.update(UpdateCommand::Update { offer }).unwrap());
    wb.update(UpdateCommand::Cancel).unwrap();
    assert!(job.cancel.load(Ordering::Acquire));
    assert!(
        wb.update(UpdateCommand::Retry).unwrap().task.is_none(),
        "not until the transfer has stopped"
    );
    wb.complete_update_download(job.id, Err(None));
    assert_eq!(view(&mut wb).download.phase, UpdateDownloadPhase::Cancelled);

    let retry = download(wb.update(UpdateCommand::Retry).unwrap());
    wb.complete_update_download(retry.id, Err(Some(UpdateError::Integrity.into())));
    let v = view(&mut wb).download;
    assert_eq!(
        (v.phase, v.error),
        (UpdateDownloadPhase::Failed, Some(UpdateError::Integrity))
    );
    assert!(!view(&mut wb).busy);
    // 立即更新 asked for this preparation, so the retried one installs when ready.
    let again = download(wb.update(UpdateCommand::Retry).unwrap());
    assert!(matches!(
        wb.complete_update_download(again.id, Ok(again.dir.join("p"))).task,
        Some(UpdateTask::Install(_))
    ));
}

#[test]
fn turning_off_the_automatic_options_withdraws_this_runs_work_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(
        dir.path(),
        Some(UpdateSettings {
            auto_download: true,
            ..AUTO
        }),
    );
    let id = check_id(wb.update_application_ready());
    let job = download(wb.complete_update_check(id, offer_result("0.2.0")));

    wb.update(UpdateCommand::Settings {
        settings: UpdateSettings {
            auto_check: false,
            auto_download: true,
            ..AUTO
        },
    })
    .unwrap();
    assert!(job.cancel.load(Ordering::Acquire));
    let v = view(&mut wb);
    assert!(
        !v.settings.auto_download,
        "自动下载更新 goes off with 启动时自动检查更新"
    );
    assert!(!v.auto_check_active && v.result.is_none());
    // The withdrawn transfer's late success prepares nothing.
    wb.complete_update_download(job.id, Ok(job.dir.join("p")));
    let v = view(&mut wb);
    assert_eq!((v.download.phase, v.remind), (UpdateDownloadPhase::None, 0));

    // A channel change withdraws a running automatic check: its result is dropped.
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), Some(AUTO));
    let id = check_id(wb.update_application_ready());
    wb.update(UpdateCommand::Settings {
        settings: UpdateSettings {
            channel: UpdateChannel::Beta,
            ..AUTO
        },
    })
    .unwrap();
    wb.complete_update_check(id, offer_result("0.2.0"));
    assert!(view(&mut wb).result.is_none());
    assert!(!view(&mut wb).busy);
}

#[test]
fn a_manual_check_is_not_withdrawn_and_old_check_results_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), Some(AUTO));
    let auto = check_id(wb.update_application_ready());
    assert!(wb
        .complete_update_check(auto + 100, offer_result("0.2.0"))
        .task
        .is_none());
    assert!(view(&mut wb).checking, "an unknown task's result is dropped");
    wb.complete_update_check(auto, read_from(&Site::default().with(a().stable, manifest_at("0.1.0", false, 41))));
    let manual = check_id(wb.update(UpdateCommand::Check).unwrap());
    wb.update(UpdateCommand::Settings {
        settings: UpdateSettings {
            auto_check: false,
            ..AUTO
        },
    })
    .unwrap();
    wb.complete_update_check(manual, offer_result("0.2.0"));
    let v = view(&mut wb);
    assert_eq!(v.result.map(|r| r.outcome), Some(UpdateOutcome::Offer));
    assert_eq!(v.origin, Some(UpdateOrigin::Manual));
}

/// An offer whose package is on GitHub with one mirror elsewhere.
fn mirrored_offer(version: &str) -> Discovery {
    let github = format!("https://github.com/qiyi71w/lizzieyzy-desktop/releases/download/tauri-next/app-{version}.AppImage");
    let manifest = json!({
        "version": version,
        "prerelease": false,
        "sequence": 42,
        "platforms": {"linux-x86_64-appimage": {
            "url": github,
            "mirrors": ["https://mirror.test/app.AppImage"],
            "signature": TEST_PACKAGE_SIGNATURE.as_str(),
            "size": 1234,
        }},
    });
    let site = Site::default().with(a().stable, signed(&manifest));
    read_from(&site)
}

/// 下载源 decides a package's addresses: 自动 its own (GitHub, then the mirror), 仅 GitHub the
/// GitHub one alone, 自定义 and a chosen site the GitHub one through that accelerator and then
/// directly, with no mirror and no other accelerator. Each transfer takes the setting saved when
/// it starts.
#[test]
fn the_download_source_decides_the_package_addresses() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), None);
    let id = check_id(wb.update(UpdateCommand::Check).unwrap());
    wb.complete_update_check(id, mirrored_offer("0.2.0"));
    let github = "https://github.com/qiyi71w/lizzieyzy-desktop/releases/download/tauri-next/app-0.2.0.AppImage";
    let builtin_gh_proxy = format!("https://gh-proxy.org/{github}");
    let offer = offer_id(&mut wb);
    let job = download(wb.update(UpdateCommand::Update { offer }).unwrap());
    assert_eq!(job.spec.urls, [github, "https://mirror.test/app.AppImage", builtin_gh_proxy.as_str()]);
    assert_eq!((job.spec.size, job.spec.sha256.as_deref()), (Some(1234), None));
    let mut last = job.id;
    let mut retry_with = |wb: &mut Workbench, source: DownloadSource, prefix: &str| {
        wb.update(UpdateCommand::Cancel).unwrap();
        wb.complete_update_download(last, Err(None));
        assert_eq!(choose(wb, source, prefix), Saved::Done);
        let job = download(wb.update(UpdateCommand::Retry).unwrap());
        last = job.id;
        job.spec.urls
    };
    assert_eq!(retry_with(&mut wb, DownloadSource::GithubOnly, ""), [github]);
    let accelerated = format!("https://acc.test/{github}");
    assert_eq!(retry_with(&mut wb, DownloadSource::Custom, "https://acc.test/"), [accelerated.as_str(), github]);
    wb.set_download_sites(vec![DownloadSite { id: "fast".into(), name: "Fast".into(), prefix: "https://fast.test/gh/".into() }]);
    let through_site = format!("https://fast.test/gh/{github}");
    let site = DownloadSource::Site { id: "fast".into() };
    assert_eq!(retry_with(&mut wb, site, "https://acc.test/"), [through_site.as_str(), github]);
}

/// Changing only 下载源 withdraws nothing: an automatic check under way and its offer stay, a
/// check or transfer under way keeps the setting it started with, and the next one (here the
/// automatic download, then 继续) takes the new one. Changing the channel still withdraws the
/// automatic work.
#[test]
fn changing_only_the_download_source_keeps_the_automatic_check_and_its_offer() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), Some(UpdateSettings { auto_download: true, ..AUTO }));
    let github = "https://github.com/qiyi71w/lizzieyzy-desktop/releases/download/tauri-next/app-0.2.0.AppImage";
    // While the check runs.
    let check = match wb.update_application_ready().task {
        Some(UpdateTask::Check(job)) => job,
        other => panic!("expected a check, got {other:?}"),
    };
    assert_eq!(choose(&mut wb, DownloadSource::Custom, "https://acc.test/"), Saved::Done);
    assert_eq!(check.check.route, DownloadRoute::Official, "the check goes on as it started");
    assert!(view(&mut wb).auto_check_active && view(&mut wb).checking);
    let job = download(wb.complete_update_check(check.id, mirrored_offer("0.2.0")));
    assert_eq!(job.spec.urls, [format!("https://acc.test/{github}").as_str(), github]);
    // While its package downloads.
    assert_eq!(choose(&mut wb, DownloadSource::GithubOnly, "https://acc.test/"), Saved::Done);
    assert!(!job.cancel.load(Ordering::Acquire), "the transfer goes on with its own addresses");
    let v = view(&mut wb);
    assert_eq!(
        (v.result.and_then(|r| r.offer).is_some(), v.download.phase, v.auto_download_active),
        (true, UpdateDownloadPhase::Downloading, true)
    );
    // 暂停 then 继续: the new transfer takes the setting now saved.
    wb.update(UpdateCommand::TogglePause).unwrap();
    wb.complete_update_download(job.id, Err(None));
    let resumed = download(wb.update(UpdateCommand::TogglePause).unwrap());
    assert_eq!(resumed.spec.urls, [github]);
    wb.complete_update_download(resumed.id, Ok(resumed.dir.join("app.AppImage")));
    assert_eq!(view(&mut wb).download.phase, UpdateDownloadPhase::Ready);

    // A channel change withdraws the automatic offer and its prepared package.
    wb.update(UpdateCommand::Settings {
        settings: UpdateSettings {
            auto_download: true,
            channel: UpdateChannel::Beta,
            ..AUTO
        },
    })
    .unwrap();
    let v = view(&mut wb);
    assert!(v.result.is_none() && !v.auto_check_active);
}

/// Runs the check `step` started against `site`, as the platform adapter does.
fn answer(wb: &mut Workbench, step: UpdateStep, site: &Site) -> UpdateStep {
    let Some(UpdateTask::Check(job)) = step.task else {
        panic!("expected a check, got {:?}", step.task)
    };
    let found = update::discover(&job.check, pubkey(), WAIT, site);
    wb.complete_update_check(job.id, found)
}

fn offered(v: &UpdateView) -> Option<String> {
    v.result.as_ref().and_then(|r| r.offer.as_ref()).map(|o| o.version.clone())
}

/// Sequences 100, 101 and 102 name 1.0.1, 1.0.2 and 1.0.1 again: #102 withdraws 1.0.2. From then
/// on 1.0.2 is never offered or installed again, across starts, from a replayed #101, from a
/// prepared package or from a check that started before #102 was accepted.
#[test]
fn a_withdrawn_release_is_never_offered_again_from_an_older_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let at = |version: &str, sequence| manifest_at(version, false, sequence);
    let mut wb = started(dir.path(), None);
    let step = wb.update(UpdateCommand::Check).unwrap();
    answer(&mut wb, step, &Site::default().with(a().stable, at("1.0.1", 100)));
    assert_eq!(offered(&view(&mut wb)).as_deref(), Some("1.0.1"));
    drop(wb);

    // The next start's automatic check finds #101 and prepares 1.0.2 without installing it.
    let mut wb = started(dir.path(), Some(UpdateSettings { auto_download: true, ..AUTO }));
    let step = wb.update_application_ready();
    let job = download(answer(&mut wb, step, &Site::default().with(b().stable, at("1.0.2", 101))));
    wb.complete_update_download(job.id, Ok(job.dir.join("app.AppImage")));
    let withdrawn = offer_id(&mut wb);
    assert_eq!(view(&mut wb).download.phase, UpdateDownloadPhase::Ready);
    // Another program window's check started meanwhile, before #102 was known.
    let mut other = started(dir.path(), None);
    let late = other.update(UpdateCommand::Check).unwrap();
    // #102: the prepared 1.0.2 cannot be installed any more; 1.0.1 is offered.
    let step = wb.update(UpdateCommand::Check).unwrap();
    answer(&mut wb, step, &Site::default().with(a().stable, at("1.0.1", 102)).with(b().stable, at("1.0.2", 101)));
    let v = view(&mut wb);
    assert_eq!((offered(&v).as_deref(), v.download.phase), (Some("1.0.1"), UpdateDownloadPhase::None));
    assert!(wb.update(UpdateCommand::Update { offer: withdrawn }).unwrap().task.is_none());
    let offer = offer_id(&mut wb);
    let job = download(wb.update(UpdateCommand::Update { offer }).unwrap());
    assert_eq!(job.offer.release.version.to_string(), "1.0.1");
    // The other window's check ends with #101 only: judged by the record as it is now.
    answer(&mut other, late, &Site::default().with(b().stable, at("1.0.2", 101)));
    let v = view(&mut other);
    assert_eq!(v.result.map(|r| (r.outcome, r.unconfirmed)), Some((UpdateOutcome::Unconfirmed, Some(Unconfirmed::Outdated))));
    drop((wb, other));

    // Later starts: replays offer nothing and cannot say this is the latest version.
    let mut wb = started(dir.path(), None);
    for replay in [at("1.0.2", 101), at("1.0.1", 100)] {
        let step = wb.update(UpdateCommand::Check).unwrap();
        answer(&mut wb, step, &Site::default().with(a().stable, replay.clone()).with(b().stable, replay));
        let v = view(&mut wb);
        assert_eq!(v.result.map(|r| (r.outcome, r.unconfirmed)), Some((UpdateOutcome::Unconfirmed, Some(Unconfirmed::Outdated))));
    }
    let step = wb.update(UpdateCommand::Check).unwrap();
    answer(&mut wb, step, &Site::default().with(a().stable, at("1.0.2", 101)).with(b().stable, at("1.0.1", 102)));
    assert_eq!(offered(&view(&mut wb)).as_deref(), Some("1.0.1"));
    // An installation of 1.0.2 from before the withdrawal is not downgraded.
    let mut wb = workbench(dir.path());
    let newer = InstalledApp { version: semver::Version::new(1, 0, 2), ..installed(InstallForm::AppImage) };
    wb.set_update_installation(newer, dir.path().join("cache/updates"));
    let step = wb.update(UpdateCommand::Check).unwrap();
    answer(&mut wb, step, &Site::default().with(a().stable, at("1.0.1", 102)));
    assert_eq!(view(&mut wb).result.map(|r| r.outcome), Some(UpdateOutcome::NoUpdate));
}

/// A package for an offer that another window's check has since withdrawn is never handed over
/// to install, whether it was prepared before or its download ends after: 立即更新 checks again.
#[test]
fn a_release_withdrawn_in_another_window_is_not_installed() {
    let dir = tempfile::tempdir().unwrap();
    let at = |version: &str, sequence| manifest_at(version, false, sequence);
    let current = Site::default().with(b().stable, at("1.0.2", 101));
    let withdrawing = Site::default().with(a().stable, at("1.0.1", 102)).with(b().stable, at("1.0.2", 101));
    let installs = |step: &UpdateStep| matches!(step.task, Some(UpdateTask::Install(_)));
    // One window prepared 1.0.2; another is downloading it after 立即更新.
    let mut prepared = started(dir.path(), Some(UpdateSettings { auto_download: true, ..AUTO }));
    let step = prepared.update_application_ready();
    let job = download(answer(&mut prepared, step, &current));
    prepared.complete_update_download(job.id, Ok(job.dir.join("app.AppImage")));
    let ready = offer_id(&mut prepared);
    let mut downloading = started(dir.path(), None);
    let step = downloading.update(UpdateCommand::Check).unwrap();
    answer(&mut downloading, step, &current);
    let offer = offer_id(&mut downloading);
    let job = download(downloading.update(UpdateCommand::Update { offer }).unwrap());
    // A third window accepts #102, which withdraws 1.0.2.
    let mut other = started(dir.path(), None);
    let step = other.update(UpdateCommand::Check).unwrap();
    answer(&mut other, step, &withdrawing);
    assert_eq!(offered(&view(&mut other)).as_deref(), Some("1.0.1"));

    let step = prepared.update(UpdateCommand::Update { offer: ready }).unwrap();
    assert!(!installs(&step), "{:?}", step.task);
    answer(&mut prepared, step, &withdrawing);
    let v = view(&mut prepared);
    assert_eq!((offered(&v).as_deref(), v.download.phase), (Some("1.0.1"), UpdateDownloadPhase::None));
    let step = downloading.complete_update_download(job.id, Ok(job.dir.join("app.AppImage")));
    assert!(!installs(&step), "{:?}", step.task);
    answer(&mut downloading, step, &withdrawing);
    assert_eq!(offered(&view(&mut downloading)).as_deref(), Some("1.0.1"));
}

/// Two windows finishing their checks at the same moment keep the higher release: neither writes
/// its older one over the record the other has just saved.
#[test]
fn checks_finishing_together_keep_the_highest_accepted_release() {
    for _ in 0..40 {
        let dir = tempfile::tempdir().unwrap();
        let file = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data")).update_releases_file();
        let found = [101, 102].map(|sequence| read_from(&Site::default().with(a().stable, manifest_at("1.0.2", false, sequence))));
        let mut windows = [(); 2].map(|_| started(dir.path(), None));
        let ids = windows.each_mut().map(|wb| check_id(wb.update(UpdateCommand::Check).unwrap()));
        let together = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            for ((wb, id), found) in windows.iter_mut().zip(ids).zip(found) {
                let together = &together;
                scope.spawn(move || {
                    together.wait();
                    wb.complete_update_check(id, found);
                });
            }
        });
        assert_eq!(AcceptedReleases::load(&file).unwrap().stable.map(|r| r.sequence), Some(102));
    }
}

/// A record of accepted releases that cannot be read is never taken for empty: the check fails
/// without reading anything, and the file stays as it is.
#[test]
fn an_unreadable_record_of_accepted_releases_fails_the_check_and_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let file = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data")).update_releases_file();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "{not json").unwrap();
    let mut wb = started(dir.path(), None);
    let step = wb.update(UpdateCommand::Check).unwrap();
    assert!(step.task.is_none(), "nothing is read");
    assert!(matches!(&step.notes[..], [UpdateNote::Warning(_)]), "{:?}", step.notes);
    let v = view(&mut wb);
    assert_eq!(v.result.map(|r| (r.outcome, r.failure)), Some((UpdateOutcome::Failed, Some(FailureKind::Record))));
    assert!(!v.busy);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{not json");
}

#[cfg(unix)]
#[path = "support/permissions.rs"]
mod permissions;

/// A newer release that cannot be saved as accepted is not used: the check fails, nothing is
/// offered, and the record keeps the release accepted before. A later check saves it.
#[cfg(unix)]
#[test]
fn a_release_that_cannot_be_recorded_is_not_offered() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let file = Storage::in_dirs(&dir.path().join("config"), &data).update_releases_file();
    let mut wb = started(dir.path(), None);
    let step = wb.update(UpdateCommand::Check).unwrap();
    answer(&mut wb, step, &Site::default().with(a().stable, manifest_at("1.0.1", false, 100)));
    let accepted = std::fs::read(&file).unwrap();
    let previous = offer_id(&mut wb);
    assert_eq!(AcceptedReleases::load(&file).unwrap().stable.unwrap().sequence, 100);
    let newer = Site::default().with(a().stable, manifest_at("1.0.2", false, 101));
    let step = wb.update(UpdateCommand::Check).unwrap();
    let set = |mode| std::fs::set_permissions(&data, std::fs::Permissions::from_mode(mode)).unwrap();
    set(0o555);
    let step = permissions::obeying_permissions(|| answer(&mut wb, step, &newer));
    set(0o755);
    assert!(step.notes.iter().any(|n| matches!(n, UpdateNote::Warning(_))), "{:?}", step.notes);
    let v = view(&mut wb);
    assert_eq!(v.result.as_ref().map(|r| (r.outcome, r.failure)), Some((UpdateOutcome::Failed, Some(FailureKind::Record))));
    assert_eq!((offered(&v), v.remind), (None, 1), "only the first check's offer was shown");
    assert_eq!(std::fs::read(&file).unwrap(), accepted);
    assert_eq!(AcceptedReleases::load(&file).unwrap().stable.unwrap().sequence, 100);
    assert!(step.task.is_none());
    assert!(wb.update(UpdateCommand::Update { offer: previous }).unwrap().task.is_none());
    assert!(wb.update(UpdateCommand::Retry).unwrap().task.is_none());
    drop(wb);
    let mut wb = started(dir.path(), None);
    let step = wb.update(UpdateCommand::Check).unwrap();
    answer(&mut wb, step, &newer);
    assert_eq!(offered(&view(&mut wb)).as_deref(), Some("1.0.2"));
    assert_ne!(std::fs::read(&file).unwrap(), accepted);
    assert_eq!(AcceptedReleases::load(&file).unwrap().stable.unwrap().sequence, 101);
    let offer = offer_id(&mut wb);
    assert_eq!(download(wb.update(UpdateCommand::Update { offer }).unwrap()).offer.release.sequence, 101);
}

// ------------------------------------------------------------------ Java import

fn java_dir(root: &Path, config: serde_json::Value) -> PathBuf {
    let java = root.join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    java
}

/// Java's update switches and channel come over as Java reads them. Its 更新源 does not: the
/// import reports it as not carried over and leaves the 下载源 chosen here as it is.
#[test]
fn java_update_settings_come_over_with_javas_reading() {
    let dir = tempfile::tempdir().unwrap();
    let java = java_dir(
        dir.path(),
        json!({"ui": {"auto-check-update": true, "auto-download-update": true, "update-channel": " BETA ", "update-source": "GitHub"}}),
    );
    let mut wb = workbench(dir.path());
    assert_eq!(choose(&mut wb, DownloadSource::Custom, "https://acc.test/"), Saved::Done);
    let chosen = wb.config().download.clone();
    let p = wb.preview_java_import(java_import::read(&JavaSource::new(&java, None)).unwrap());
    for key in ["ui.auto-check-update", "ui.auto-download-update", "ui.update-channel"] {
        let it = p.items.iter().find(|i| i.key == key).unwrap();
        assert_eq!(
            (it.status, it.target),
            (ImportStatus::Imported, Some(ImportTarget::Update)),
            "{key}"
        );
    }
    let it = p.items.iter().find(|i| i.key == "ui.update-source").unwrap();
    assert_eq!((it.status, it.reason), (ImportStatus::NotMigrated, Some(ImportReason::NotCarriedOver)));
    wb.apply_java_import(p.id, &[], false, false, true, None)
        .unwrap()
        .unwrap();
    let expected = UpdateSettings {
        auto_check: true,
        auto_download: true,
        channel: UpdateChannel::Beta,
    };
    assert_eq!(wb.view(false).update.settings, expected);
    assert!(
        !wb.view(false).update.auto_check_active,
        "imported automatic options apply from the next start"
    );
    let mut next = workbench(dir.path());
    let settings = next.view(false).update.settings;
    assert_eq!((settings, &next.config().download), (expected, &chosen));
}

#[test]
fn java_update_values_outside_its_choices_read_as_the_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let java = java_dir(
        dir.path(),
        json!({"ui": {"auto-check-update": "maybe", "auto-download-update": true, "update-channel": "nightly", "update-source": 3}}),
    );
    let mut wb = workbench(dir.path());
    let p = wb.preview_java_import(java_import::read(&JavaSource::new(&java, None)).unwrap());
    let it = p.items.iter().find(|i| i.key == "ui.auto-check-update").unwrap();
    assert_eq!(
        (it.status, it.reason),
        (ImportStatus::Incompatible, Some(ImportReason::InvalidValue))
    );
    wb.apply_java_import(p.id, &[], false, false, true, None)
        .unwrap()
        .unwrap();
    // 自动下载更新 needs 启动时自动检查更新; other channels mean 正式.
    assert_eq!(wb.view(false).update.settings, UpdateSettings::default());
    assert_eq!(wb.config().download, DownloadSettings::default());
}

#[test]
fn a_java_import_that_turns_the_automatic_options_off_withdraws_this_runs_work() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), Some(UpdateSettings { auto_download: true, ..AUTO }));
    let id = check_id(wb.update_application_ready());
    let job = download(wb.complete_update_check(id, offer_result("0.2.0")));
    let java = java_dir(dir.path(), json!({"ui": {"auto-check-update": false}}));
    let p = wb.preview_java_import(java_import::read(&JavaSource::new(&java, None)).unwrap());
    wb.apply_java_import(p.id, &[], false, false, true, None).unwrap().unwrap();
    assert!(job.cancel.load(Ordering::Acquire), "the automatic download stops");
    wb.complete_update_download(job.id, Ok(job.dir.join("p")));
    let v = view(&mut wb);
    assert!(!v.settings.auto_check && !v.settings.auto_download && !v.auto_check_active);
    assert_eq!((v.download.phase, v.remind, v.result.is_none()), (UpdateDownloadPhase::None, 0, true));
}

/// Built-in accelerator admission contract: only admitted GH-Proxy (`gh-proxy` / `https://gh-proxy.org/`)
/// is shipped, redirect boundaries hold, explicit selection falls back only to GitHub, Auto and
/// manual speed test obey mode limits, update manifests through the site cannot bypass signature
/// verification, and an empty site list still works with official sources and a custom prefix.
#[test]
fn admitted_builtin_site_integrates_with_auto_explicit_speed_test_and_signed_updates() {
    let sites = builtin_download_sites();
    assert_eq!(sites.len(), 1);
    let gh_proxy = &sites[0];
    assert_eq!((gh_proxy.id.as_str(), gh_proxy.name.as_str(), gh_proxy.prefix.as_str()), ("gh-proxy", "GH-Proxy", "https://gh-proxy.org/"));
    assert_eq!(github_accelerator(&gh_proxy.prefix).as_deref(), Ok("https://gh-proxy.org/"));

    // T6 redirect boundaries for the admitted prefix.
    let asset = "https://github.com/lightvector/KataGo/releases/download/v1.17.1/b10c384h6nbttflrs.bin.gz";
    let accelerated = format!("{}{asset}", gh_proxy.prefix);
    assert!(redirect_allowed(&accelerated, "https://gh-proxy.org/edge/file"));
    assert!(redirect_allowed(&accelerated, "https://release-assets.githubusercontent.com/asset"));
    assert!(redirect_allowed(&accelerated, "https://github.com/lightvector/KataGo/releases/download/v1.17.1/b10c384h6nbttflrs.bin.gz"));
    assert!(!redirect_allowed(&accelerated, "http://gh-proxy.org/edge/file"), "must refuse HTTP downgrade");
    assert!(!redirect_allowed(&accelerated, "https://cdn.jsdelivr.net/gh/x/y"), "must refuse third-party CDN");
    assert!(!redirect_allowed(&accelerated, "https://ghproxy.net/file"), "must refuse unchosen accelerator");

    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), None);
    assert_eq!(wb.resource_snapshot().download_sites, sites);

    // Manual speed test candidates enforce mode limits against the admitted built-in site.
    let catalog = Catalog::embedded().unwrap();
    let probe_target = catalog.speed_test_target().unwrap();
    let auto_cands = speed_test_candidates(&DownloadSettings::default(), &sites, &probe_target).unwrap();
    assert_eq!(auto_cands.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), vec!["GitHub", "GH-Proxy"]);
    let gh_only = DownloadSettings { source: DownloadSource::GithubOnly, custom_prefix: "https://acc.test/".into() };
    let gh_only_cands = speed_test_candidates(&gh_only, &sites, &probe_target).unwrap();
    assert_eq!(gh_only_cands.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), vec!["GitHub"]);
    let explicit_site = DownloadSettings {
        source: DownloadSource::Site { id: "gh-proxy".into() },
        custom_prefix: "https://acc.test/".into(),
    };
    let site_cands = speed_test_candidates(&explicit_site, &sites, &probe_target).unwrap();
    assert_eq!(site_cands.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), vec!["GH-Proxy", "GitHub"]);

    // Download plans: explicit GH-Proxy falls back ONLY to GitHub (ignores custom prefix & other mirrors).
    let urls = |plan: DownloadPlan| plan.candidates.into_iter().map(|c| c.url).collect::<Vec<_>>();
    let plan = DownloadPlan::build(asset, &["https://mirror.test/file".into()], &explicit_site, &sites);
    assert_eq!(urls(plan), vec![accelerated.as_str(), asset]);
    let gh_plan = DownloadPlan::build(asset, &["https://mirror.test/file".into()], &gh_only, &sites);
    assert_eq!(urls(gh_plan), vec![asset]);

    // Signed update checks through GH-Proxy cannot bypass signature verification.
    assert_eq!(choose(&mut wb, DownloadSource::Site { id: "gh-proxy".into() }, "https://acc.test/"), Saved::Done);
    let step = wb.update(UpdateCommand::Check).unwrap();
    let UpdateTask::Check(job) = step.task.unwrap() else { panic!("expected check") };
    assert_eq!(job.check.route, DownloadRoute::Accelerated("https://gh-proxy.org/".into()));
    assert!(job.check.fallback.is_empty(), "explicit site must not add auto fallbacks");
    let forged = json!({"payload": payload_at("9.9.9", false, 999).to_string(), "signature": "bm90LWEtc2ln"}).to_string();
    let acc_a = format!("https://gh-proxy.org/{}", a().stable);
    let acc_b = format!("https://gh-proxy.org/{}", b().stable);
    let site_mock = Site::default()
        .with(&acc_a, forged.clone())
        .with(&acc_b, forged)
        .with(a().stable, manifest_at("1.0.1", false, 10));
    let found = update::discover(&job.check, pubkey(), WAIT, &site_mock);
    let read_urls: Vec<String> = found.reads.iter().map(|r| r.url.clone()).collect();
    wb.complete_update_check(job.id, found);
    assert_eq!(offered(&view(&mut wb)).as_deref(), Some("1.0.1"), "forged manifest from GH-Proxy must be rejected and fall back to GitHub");
    assert!(read_urls.iter().any(|u| u == &acc_a), "explicit site must request GH-Proxy first");
    assert!(read_urls.iter().all(|u| !u.contains("acc.test")), "explicit site must never contact custom prefix");

    // Empty built-in list fallback: official (Auto / GithubOnly) and Custom still work cleanly.
    wb.set_download_sites(Vec::new());
    let empty_auto = DownloadPlan::build(asset, &[], &DownloadSettings::default(), &[]);
    assert_eq!(urls(empty_auto), vec![asset]);
    let empty_custom = DownloadSettings { source: DownloadSource::Custom, custom_prefix: "https://acc.test/".into() };
    let empty_custom_plan = DownloadPlan::build(asset, &[], &empty_custom, &[]);
    assert_eq!(urls(empty_custom_plan), vec![format!("https://acc.test/{asset}"), asset.to_string()]);
    assert_eq!(
        speed_test_candidates(&DownloadSettings::default(), &[], &probe_target).unwrap().iter().map(|c| c.label.as_str()).collect::<Vec<_>>(),
        vec!["GitHub"]
    );
    // Saved Site("gh-proxy") when list is empty sends nothing to gh-proxy.org and falls back to GitHub only.
    let step = wb.update(UpdateCommand::Check).unwrap();
    let UpdateTask::Check(job) = step.task.unwrap() else { panic!("expected check") };
    assert_eq!(job.check.route, DownloadRoute::Github);
    assert!(job.check.fallback.is_empty());
    wb.complete_update_check(job.id, Discovery::failed(FailureKind::Fetch, Vec::new()));
}

// ------------------------------------------------------------------ the website mirror

const MIRROR_ROOT: &str = "https://r2.test/";
const MIRROR_MANIFEST: &str = "https://r2.test/tauri/channels/stable/lizzieyzy-tauri-update.json";

/// The website mirror with its releases approved, at a local stand-in.
fn approved_mirror() -> ProjectMirror {
    ProjectMirror { root: MIRROR_ROOT.into(), releases: true, human_sl: false }
}

/// The mirror's copy of the 正式 manifest is one more official source of that channel: the
/// highest release sequence decides whichever source gave it, so an older copy there never hides
/// GitHub's newer release; a timely copy keeps the accelerators away but cannot confirm the
/// latest version; and a 测试 check reads it for its 正式 channel only.
#[test]
fn the_website_mirror_is_one_more_official_source_of_the_stable_channel() {
    let app = installed(InstallForm::AppImage);
    let acc = |url: &str| format!("https://acc.test/gh/{url}");
    let auto = |channel| ManifestCheck {
        fallback: vec!["https://acc.test/gh/".into()],
        mirror: Some(MIRROR_MANIFEST.into()),
        ..check(&app, channel, DownloadRoute::Official)
    };
    let read = |check: &ManifestCheck, fetch: &Recorded| {
        update::discover(check, pubkey(), Duration::from_secs(1), fetch).settle(&check.accepted).0
    };
    // Older at the mirror, newer on GitHub; then the other way round.
    for (mirror, github) in [(("0.2.0", 42), ("0.3.0", 43)), (("0.3.0", 43), ("0.2.0", 42))] {
        let site = Site::default()
            .with(MIRROR_MANIFEST, manifest_at(mirror.0, false, mirror.1))
            .with(b().stable, manifest_at(github.0, false, github.1));
        let result = read(&auto(STABLE), &Recorded::new(&site));
        let CheckOutcome::Offer(offer) = &result.outcome else { panic!("{result:?}") };
        assert_eq!((offer.release.version.to_string(), offer.release.sequence), ("0.3.0".into(), 43));
        let mirror_read = result.reads.iter().find(|r| r.url == MIRROR_MANIFEST).expect("the mirror is read");
        assert_eq!((mirror_read.source, mirror_read.pointer), (update::MIRROR_SOURCE, STABLE_POINTER));
    }
    // GitHub cannot be reached: a timely mirror suppresses fallback even if it is behind.
    let site = Site::default()
        .with(MIRROR_MANIFEST, manifest("0.1.0", false))
        .with(&acc(a().stable), manifest_at("0.2.0", false, 43));
    let fetch = Recorded::new(&site);
    let result = read(&auto(STABLE), &fetch);
    let asked = fetch.asked();
    assert!(asked.iter().all(|url| !url.starts_with("https://acc.test/")), "{asked:?}");
    assert_eq!(sorted(asked), sorted(vec![a().stable, b().stable, MIRROR_MANIFEST]));
    let mirror_only = CheckOutcome::Unconfirmed(Unconfirmed::WebsiteMirror);
    assert_eq!(result.outcome, mirror_only);
    // Only a direct read of the same sequence confirms the mirror, even with the same version.
    for (sequence, expected) in [(41, mirror_only.clone()), (42, CheckOutcome::NoUpdate)] {
        let site = Site::default()
            .with(MIRROR_MANIFEST, manifest("0.1.0", false))
            .with(b().stable, manifest_at("0.1.0", false, sequence));
        let fetch = Recorded::new(&site);
        assert_eq!(read(&auto(STABLE), &fetch).outcome, expected);
        assert_eq!(sorted(fetch.asked()), sorted(vec![a().stable, b().stable, MIRROR_MANIFEST]));
    }
    // Direct confirmation of the same number on 测试 says nothing about 正式.
    let site = Site::default()
        .with(MIRROR_MANIFEST, manifest("0.1.0", false))
        .with(a().beta, manifest("0.1.0-beta.1", true));
    let fetch = Recorded::new(&site);
    assert_eq!(read(&auto(BETA), &fetch).outcome, mirror_only);
    assert_eq!(sorted(fetch.asked()), sorted(vec![a().stable, b().stable, a().beta, b().beta, MIRROR_MANIFEST]));
    // 测试 reads the mirror once, for 正式; a test release served there is refused.
    let site = Site::default()
        .with(MIRROR_MANIFEST, manifest_at("0.3.0-beta.1", true, 7))
        .with(a().stable, manifest_at("0.2.0", false, 42))
        .with(a().beta, manifest_at("0.2.0-beta.1", true, 6));
    let fetch = Recorded::new(&site);
    let result = read(&auto(BETA), &fetch);
    assert_eq!(offered_version(&result).as_deref(), Some("0.2.0"));
    let asked = fetch.asked();
    assert_eq!(asked.iter().filter(|url| url.starts_with(MIRROR_ROOT)).collect::<Vec<_>>(), [MIRROR_MANIFEST], "{asked:?}");
    let mirror_read = result.reads.iter().find(|r| r.url == MIRROR_MANIFEST).unwrap();
    assert!(mirror_read.result.as_ref().is_err_and(|why| why.contains("a test release")), "{mirror_read:?}");
}

/// A mirror can offer a release and withdraw it, even when it cannot confirm the latest
/// version. Neither a replay nor conflicting signed replacements can restore the old offer.
#[test]
fn a_mirror_withdrawal_survives_replay_and_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let file = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data")).update_releases_file();
    let load = || AcceptedReleases::load(&file).unwrap();
    let open = || {
        let mut wb = started(dir.path(), Some(UpdateSettings { auto_download: true, ..AUTO }));
        wb.set_project_mirror(approved_mirror());
        wb
    };
    let mut wb = open();
    let first = Site::default().with(MIRROR_MANIFEST, manifest_at("0.2.0", false, 41));
    let step = wb.update_application_ready();
    let job = download(answer(&mut wb, step, &first));
    assert_eq!(job.offer.release.sequence, 41);
    assert_eq!(load().stable.unwrap().sequence, 41);
    wb.complete_update_download(job.id, Ok(job.dir.join("app.AppImage")));
    assert_eq!(view(&mut wb).download.phase, UpdateDownloadPhase::Ready);
    let old = offer_id(&mut wb);

    let withdrawal = Site::default()
        .with(a().stable, manifest_at("0.2.0", false, 41))
        .with(MIRROR_MANIFEST, manifest_at("0.1.0", false, 42));
    let step = wb.update(UpdateCommand::Check).unwrap();
    assert!(answer(&mut wb, step, &withdrawal).task.is_none());
    let v = view(&mut wb);
    assert_eq!((offered(&v), v.download.phase), (None, UpdateDownloadPhase::None));
    assert_eq!(v.result.unwrap().unconfirmed, Some(Unconfirmed::WebsiteMirror));
    assert!(wb.update(UpdateCommand::Update { offer: old }).unwrap().task.is_none());
    let accepted = load();
    assert_eq!(accepted.stable.as_ref().unwrap().sequence, 42);
    drop(wb);

    let conflict = Site::default()
        .with(a().stable, manifest_at("0.3.0", false, 43))
        .with(MIRROR_MANIFEST, manifest_at("0.4.0", false, 43));
    for (site, outcome, reason) in [
        (conflict, UpdateOutcome::Conflict, None),
        (first, UpdateOutcome::Unconfirmed, Some(Unconfirmed::Outdated)),
    ] {
        let mut wb = open();
        let step = wb.update_application_ready();
        assert!(answer(&mut wb, step, &site).task.is_none());
        let v = view(&mut wb);
        assert_eq!((offered(&v), v.download.phase), (None, UpdateDownloadPhase::None));
        let result = v.result.unwrap();
        assert_eq!((result.outcome, result.unconfirmed), (outcome, reason));
        assert!(wb.update(UpdateCommand::Retry).unwrap().task.is_none());
        assert!(wb.update(UpdateCommand::Update { offer: old }).unwrap().task.is_none());
        assert_eq!(load(), accepted);
    }
}

/// Only 自动 reads the mirror, and only once its releases are approved: until then, and under 仅
/// GitHub, a chosen site or a custom address, a check names no mirror address, for 正式 or 测试.
#[test]
fn a_check_reads_the_website_mirror_under_automatic_once_approved() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), None);
    let mirror_of = |wb: &mut Workbench| {
        let step = wb.update(UpdateCommand::Check).unwrap();
        let Some(UpdateTask::Check(job)) = step.task else { panic!("expected a check") };
        wb.complete_update_check(job.id, Discovery::failed(FailureKind::Fetch, Vec::new()));
        job.check.mirror
    };
    assert_eq!(mirror_of(&mut wb), None, "not approved in this version");
    wb.set_project_mirror(ProjectMirror { human_sl: true, releases: false, ..approved_mirror() });
    assert_eq!(mirror_of(&mut wb), None, "HumanSL's approval is not the releases'");
    wb.set_project_mirror(approved_mirror());
    assert_eq!(mirror_of(&mut wb).as_deref(), Some(MIRROR_MANIFEST));
    wb.update(UpdateCommand::Settings { settings: UpdateSettings { channel: BETA, ..UpdateSettings::default() } }).unwrap();
    assert_eq!(mirror_of(&mut wb).as_deref(), Some(MIRROR_MANIFEST), "测试 reads the 正式 copy too");
    wb.set_download_sites(vec![DownloadSite { id: "fast".into(), name: "Fast".into(), prefix: "https://fast.test/gh/".into() }]);
    for (source, prefix) in [
        (DownloadSource::GithubOnly, ""),
        (DownloadSource::Site { id: "fast".into() }, ""),
        (DownloadSource::Custom, "https://acc.test/"),
    ] {
        assert_eq!(choose(&mut wb, source.clone(), prefix), Saved::Done);
        assert_eq!(mirror_of(&mut wb), None, "{source:?}");
    }
}

/// A signed 正式 manifest whose package for this installation is on its GitHub release.
fn dated_release(version: &str, prerelease: bool, sequence: u64) -> (String, String) {
    let tag = format!("tauri-{}", lizzie_core::version::display_version(&semver::Version::parse(version).unwrap()));
    let github = format!("https://github.com/qiyi71w/lizzieyzy-desktop/releases/download/{tag}/LizzieYzy.Next_{version}_amd64.AppImage");
    let manifest = json!({
        "version": version,
        "prerelease": prerelease,
        "sequence": sequence,
        "platforms": {"linux-x86_64-appimage": {"url": github, "signature": TEST_PACKAGE_SIGNATURE.as_str(), "size": 1234}},
    });
    (github, signed(&manifest))
}

/// Under 自动 an approved mirror adds its copy of a 正式 package (same release tag and file name)
/// as a second official address; 仅 GitHub, a chosen site and a custom address never reach it, and
/// a test release's package or an unapproved mirror adds nothing.
#[test]
fn a_stable_package_also_comes_from_the_website_mirror_under_automatic() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), None);
    wb.set_download_sites(Vec::new());
    let (github, signed) = dated_release("2612.20.1", false, 42);
    let r2 = "https://r2.test/tauri/releases/tauri-next-2026-12-20.1/LizzieYzy.Next_2612.20.1_amd64.AppImage";
    let site = Site::default().with(a().stable, signed);
    let urls_of = |wb: &mut Workbench| {
        let step = wb.update(UpdateCommand::Check).unwrap();
        answer(wb, step, &site);
        let offer = offer_id(wb);
        let job = download(wb.update(UpdateCommand::Update { offer }).unwrap());
        wb.update(UpdateCommand::Cancel).unwrap();
        wb.complete_update_download(job.id, Err(None));
        job.spec.urls
    };
    assert_eq!(urls_of(&mut wb), [github.as_str()], "not approved in this version");
    wb.set_project_mirror(approved_mirror());
    assert_eq!(urls_of(&mut wb), [github.as_str(), r2]);
    wb.set_download_sites(vec![DownloadSite { id: "fast".into(), name: "Fast".into(), prefix: "https://fast.test/gh/".into() }]);
    for (source, prefix, expected) in [
        (DownloadSource::GithubOnly, "", vec![github.clone()]),
        (DownloadSource::Site { id: "fast".into() }, "", vec![format!("https://fast.test/gh/{github}"), github.clone()]),
        (DownloadSource::Custom, "https://acc.test/", vec![format!("https://acc.test/{github}"), github.clone()]),
    ] {
        assert_eq!(choose(&mut wb, source.clone(), prefix), Saved::Done);
        assert_eq!(urls_of(&mut wb), expected, "{source:?}");
    }

    // A test release's package stays on GitHub (and the accelerators).
    let dir = tempfile::tempdir().unwrap();
    let mut wb = started(dir.path(), Some(UpdateSettings { channel: BETA, ..UpdateSettings::default() }));
    wb.set_download_sites(Vec::new());
    wb.set_project_mirror(approved_mirror());
    let (github, signed) = dated_release("2612.21.1", true, 5);
    let site = Site::default().with(a().beta, signed);
    let step = wb.update(UpdateCommand::Check).unwrap();
    answer(&mut wb, step, &site);
    let offer = offer_id(&mut wb);
    assert_eq!(download(wb.update(UpdateCommand::Update { offer }).unwrap()).spec.urls, [github]);
}

/// The mirror keeps a release's files under its release tag, so only a package of a dated release
/// on a GitHub release has a copy there.
#[test]
fn only_a_dated_release_package_on_github_has_a_website_mirror_copy() {
    let mirror = approved_mirror();
    let version = |v: &str| semver::Version::parse(v).unwrap();
    let on_github = "https://github.com/qiyi71w/lizzieyzy-desktop/releases/download/tauri-next-2026-12-20.1/LizzieYzy%20Next_2612.20.1_x64-setup.exe";
    assert_eq!(
        mirror.release_package(&version("2612.20.1"), on_github).as_deref(),
        Some("https://r2.test/tauri/releases/tauri-next-2026-12-20.1/LizzieYzy%20Next_2612.20.1_x64-setup.exe")
    );
    for (v, url) in [
        ("0.2.0", on_github),
        ("2612.20.1-beta.1", on_github),
        ("2612.20.1", "https://example.test/LizzieYzy.Next_2612.20.1_x64-setup.exe"),
        ("2612.20.1", "https://github.com/qiyi71w/lizzieyzy-desktop/archive/tauri-next-2026-12-20.1.zip"),
    ] {
        assert_eq!(mirror.release_package(&version(v), url), None, "{v} {url}");
    }
    assert_eq!(ProjectMirror::builtin().release_package(&version("2612.20.1"), on_github), None);
    assert_eq!(ProjectMirror::builtin().stable_manifest(), None);
    assert_eq!(ProjectMirror::builtin().human_sl_model("b18c384nbt-humanv0.bin.gz"), None);
}
