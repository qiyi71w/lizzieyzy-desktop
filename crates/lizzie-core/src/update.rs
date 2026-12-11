//! 检查更新 (Java `featurecat.lizzie.update`): the saved update preferences, which installation
//! this client is, and the discovery of a newer release from the project's update manifests.
//!
//! The program verifies the signed manifest before using its channel, version, package entries
//! or release link. Platform entries are keyed `{os}-{arch}-{form}` (for example
//! `windows-x86_64-nsis`). The shell checks each package's separate, version-bound signature
//! after downloading and again before installing.
//!
//! This module does no I/O of its own: manifests are read through a caller-owned
//! [`crate::resources::Fetch`], each from the candidates of a [`DownloadRoute`].

pub mod deb;
mod manifest;
pub mod portable;

use crate::resources::{DownloadRoute, Fetch};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::io::Read;
use manifest::ManifestKey;
use ts_rs::TS;

/// The update manifest's file name, a release asset of every release.
pub const MANIFEST_NAME: &str = "lizzieyzy-tauri-update.json";
/// The pointer release of the 正式 channel: it carries the manifest of the newest release.
pub const STABLE_POINTER: &str = "tauri-stable";
/// The pointer release of the 测试 channel: it carries the manifest of the newest test release.
pub const BETA_POINTER: &str = "tauri-beta";

/// One place the project publishes update manifests: a pointer release per channel, to which
/// the pointer step (`tools/update-pointer.mjs`) copies each published release's manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManifestSource {
    /// How the log names it.
    pub name: &'static str,
    /// The manifest on the [`STABLE_POINTER`] release.
    pub stable: &'static str,
    /// The manifest on the [`BETA_POINTER`] release.
    pub beta: &'static str,
}

/// Every source a check reads, in the order that decides between equal versions. A source is
/// added here alone: [`discover`] and its callers read whatever this lists.
pub const MANIFEST_SOURCES: &[ManifestSource] = &[
    ManifestSource {
        name: "wimi321/lizzieyzy-next",
        stable: "https://github.com/wimi321/lizzieyzy-next/releases/download/tauri-stable/lizzieyzy-tauri-update.json",
        beta: "https://github.com/wimi321/lizzieyzy-next/releases/download/tauri-beta/lizzieyzy-tauri-update.json",
    },
    ManifestSource {
        name: "qiyi71w/lizzieyzy-desktop",
        stable: "https://github.com/qiyi71w/lizzieyzy-desktop/releases/download/tauri-stable/lizzieyzy-tauri-update.json",
        beta: "https://github.com/qiyi71w/lizzieyzy-desktop/releases/download/tauri-beta/lizzieyzy-tauri-update.json",
    },
];

/// Java `UpdateManifestClient.MAX_ENVELOPE_BYTES`.
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// 更新通道 (`update-channel`): 正式 or 测试. Switching it changes no installed file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum UpdateChannel {
    #[default]
    Stable,
    Beta,
}

/// 更新源 (`update-source`). Saved and imported from Java. It orders the addresses of a package
/// download ([`DownloadRoute::first`]); the manifests a check reads do not depend on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum UpdateSource {
    #[default]
    Official,
    Github,
}

/// The saved update preferences (Java `ui.auto-check-update`, `ui.auto-download-update`,
/// `ui.update-channel`, `ui.update-source`; all off, 正式, 官网 by default). The automatic ones
/// take effect at the next start; turning one off takes effect at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdateSettings {
    /// 启动时自动检查更新.
    pub auto_check: bool,
    /// 自动下载更新: only with 启动时自动检查更新 (`UpdatePreferences.autoDownload`).
    pub auto_download: bool,
    pub channel: UpdateChannel,
    pub source: UpdateSource,
}

impl UpdateSettings {
    /// 自动下载更新 counts only while 启动时自动检查更新 is on.
    pub fn normalized(mut self) -> Self {
        self.auto_download &= self.auto_check;
        self
    }
}

/// How this client was installed, which decides the package an update needs and how it is
/// handed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum InstallForm {
    /// Windows NSIS installation.
    Nsis,
    /// macOS application bundle.
    App,
    /// Linux AppImage.
    AppImage,
    /// Windows portable zip.
    PortableZip,
    /// Ubuntu deb package.
    Deb,
    /// A form the project does not distribute (MSI, RPM).
    Other,
    /// A development or unpackaged build: no update applies.
    Unpackaged,
}

impl InstallForm {
    /// The `{form}` part of the manifest key.
    fn key_name(self) -> Option<&'static str> {
        match self {
            InstallForm::Nsis => Some("nsis"),
            InstallForm::App => Some("app"),
            InstallForm::AppImage => Some("appimage"),
            InstallForm::PortableZip => Some("zip"),
            InstallForm::Deb => Some("deb"),
            InstallForm::Other | InstallForm::Unpackaged => None,
        }
    }

    /// Forms whose installation the client hands over itself: the Tauri updater's routes, the
    /// portable zip's own file replacement ([`portable`]) and the deb's handover to the system
    /// package manager ([`deb`]).
    pub fn hands_over(self) -> bool {
        matches!(
            self,
            InstallForm::Nsis
                | InstallForm::App
                | InstallForm::AppImage
                | InstallForm::PortableZip
                | InstallForm::Deb
        )
    }
}

/// The running client: its version, platform, architecture and installation form, and whether
/// this build knows the project's update key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledApp {
    pub version: semver::Version,
    /// `windows`, `darwin` or `linux`.
    pub os: String,
    /// `x86_64` or `aarch64`.
    pub arch: String,
    pub form: InstallForm,
    pub signing_configured: bool,
}

impl InstalledApp {
    /// The manifest entry this installation takes, `{os}-{arch}-{form}`.
    pub fn asset_key(&self) -> Option<String> {
        self.form
            .key_name()
            .map(|form| format!("{}-{}-{form}", self.os, self.arch))
    }
}

/// One platform entry of a release.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReleaseAsset {
    pub url: String,
    #[serde(default)]
    pub mirrors: Vec<String>,
    /// The Tauri updater signature (the `.sig` file's text).
    pub signature: String,
    pub size: u64,
}

impl ReleaseAsset {
    /// The file name the package is kept under while it is prepared.
    pub fn file_name(&self) -> String {
        let name = self
            .url
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .rsplit('/')
            .next()
            .unwrap_or("");
        let safe = !name.is_empty()
            && name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            && !name.ends_with(".part");
        if safe {
            name.to_string()
        } else {
            "update-package".into()
        }
    }
}

/// Metadata from a verified update manifest.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: semver::Version,
    pub prerelease: bool,
    pub sequence: u64,
    pub notes_url: Option<String>,
    pub platforms: BTreeMap<String, ReleaseAsset>,
}

/// What one check found (Java `UpdateCheckResult.Reason`).
#[derive(Clone, Debug, PartialEq)]
pub enum CheckOutcome {
    /// A development or unpackaged build.
    UnavailableBuild,
    /// This build carries no update key, so no release could be trusted.
    SigningNotConfigured,
    /// The installation form updates through another route (not this client's handover).
    UnsupportedForm,
    NoUpdate,
    /// A newer release has no package for this installation.
    NoPackage,
    Offer(Box<Offer>),
    Failed(FailureKind),
}

/// Java `UpdateCheckResult.FailureKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum FailureKind {
    /// No manifest could be read.
    Fetch,
    /// A manifest could not be authenticated or did not describe the expected channel.
    InvalidCandidate,
    Unexpected,
}

/// A newer release with a package for this installation.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub release: Release,
    /// The manifest entry chosen, `{os}-{arch}-{form}`.
    pub key: String,
    pub asset: ReleaseAsset,
}

/// One manifest address a check tried, for the log.
#[derive(Clone, Debug, PartialEq)]
pub struct ManifestRead {
    /// [`ManifestSource::name`].
    pub source: &'static str,
    /// [`STABLE_POINTER`] or [`BETA_POINTER`].
    pub pointer: &'static str,
    /// The address read: the manifest's own, or its accelerated address.
    pub url: String,
    /// The version of the release the manifest describes, or why it was not considered.
    pub result: Result<semver::Version, String>,
}

impl fmt::Display for ManifestRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (source, pointer, url) = (self.source, self.pointer, &self.url);
        match &self.result {
            Ok(version) => write!(f, "{source} {pointer} from {url}: {version}"),
            Err(why) => write!(f, "{source} {pointer} from {url}: not used: {why}"),
        }
    }
}

/// The result of one check: the outcome, the 测试 channel's incomplete-candidate warnings and
/// every manifest read.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckResult {
    pub outcome: CheckOutcome,
    /// 测试 channel: no source's [`STABLE_POINTER`] manifest could be used.
    pub stable_failure: Option<FailureKind>,
    /// 测试 channel: no source's [`BETA_POINTER`] manifest could be used.
    pub beta_failure: Option<FailureKind>,
    /// In [`MANIFEST_SOURCES`] order, a manifest's accelerated address before its own; empty when
    /// the check read nothing.
    pub reads: Vec<ManifestRead>,
}

impl CheckResult {
    fn of(outcome: CheckOutcome) -> Self {
        CheckResult {
            outcome,
            stable_failure: None,
            beta_failure: None,
            reads: Vec::new(),
        }
    }
}

fn fetch_text(fetch: &dyn Fetch, url: &str) -> Result<String, String> {
    let response = fetch.get(url, None).map_err(|e| e.to_string())?;
    if !(200..300).contains(&response.status) {
        return Err(format!("HTTP {}", response.status));
    }
    if response.total_length.is_some_and(|n| n > MAX_MANIFEST_BYTES) {
        return Err("the manifest is unexpectedly large".into());
    }
    let mut body = Vec::new();
    response
        .body
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut body)
        .map_err(|e| e.to_string())?;
    if body.len() as u64 > MAX_MANIFEST_BYTES {
        return Err("the manifest is unexpectedly large".into());
    }
    String::from_utf8(body).map_err(|e| e.to_string())
}

/// Java `UpdateDiscovery.discover`: one check of `channel`, run off the state lock.
///
/// 正式 reads every source's [`STABLE_POINTER`] manifest; 测试 reads every source's
/// [`STABLE_POINTER`] and [`BETA_POINTER`] manifests.
/// Each pointer uses the first address in `route` that gives an authenticated manifest for
/// that channel. Of those, the newest release with a package for this installation is
/// offered. Between equal versions, a release goes before a test release, then the earlier
/// source before the later. No trusted response is a failed check, not an up-to-date result.
pub fn discover(
    installed: &InstalledApp,
    channel: UpdateChannel,
    route: &DownloadRoute,
    pubkey: &str,
    fetch: &dyn Fetch,
) -> CheckResult {
    if installed.form == InstallForm::Unpackaged {
        return CheckResult::of(CheckOutcome::UnavailableBuild);
    }
    if !installed.signing_configured {
        return CheckResult::of(CheckOutcome::SigningNotConfigured);
    }
    let Ok(key_for_manifests) = ManifestKey::new(pubkey) else {
        return CheckResult::of(CheckOutcome::SigningNotConfigured);
    };
    let Some(key) = installed.asset_key().filter(|_| installed.form.hands_over()) else {
        return CheckResult::of(CheckOutcome::UnsupportedForm);
    };
    let beta = channel == UpdateChannel::Beta;
    let pointers: &[bool] = if beta { &[false, true] } else { &[false] };
    let mut reads = Vec::new();
    // Per pointer (正式, 测试): whether any source's manifest was used, else the worst failure.
    let mut used = [false; 2];
    let mut failure: [Option<FailureKind>; 2] = [None; 2];
    let mut best: Option<Release> = None;
    let mut newer_without_package = false;
    for source in MANIFEST_SOURCES {
        for &test in pointers {
            match read_manifest(fetch, route, source, test, &key_for_manifests, &mut reads) {
                Ok(release) => {
                    used[test as usize] = true;
                    if release.version > installed.version {
                        if !release.platforms.contains_key(&key) {
                            newer_without_package = true;
                        } else if best.as_ref().is_none_or(|b| preferred(&release, b)) {
                            best = Some(release);
                        }
                    }
                }
                Err(kind) => {
                    let worst = &mut failure[test as usize];
                    if *worst != Some(FailureKind::InvalidCandidate) {
                        *worst = Some(kind);
                    }
                }
            }
        }
    }
    let outcome = match best {
        Some(release) => {
            let asset = release.platforms[&key].clone();
            CheckOutcome::Offer(Box::new(Offer { release, key, asset }))
        }
        None if newer_without_package => CheckOutcome::NoPackage,
        None if used.contains(&true) => CheckOutcome::NoUpdate,
        None if failure.contains(&Some(FailureKind::InvalidCandidate)) => {
            CheckOutcome::Failed(FailureKind::InvalidCandidate)
        }
        None => CheckOutcome::Failed(FailureKind::Fetch),
    };
    let unused = |i: usize| if beta && !used[i] { failure[i] } else { None };
    CheckResult {
        outcome,
        stable_failure: unused(0),
        beta_failure: unused(1),
        reads,
    }
}

/// Whether `release` goes before `other` of the releases a check may offer.
fn preferred(release: &Release, other: &Release) -> bool {
    release.version > other.version || (release.version == other.version && other.prerelease && !release.prerelease)
}

/// Uses the first authenticated response for the expected pointer and records every attempt.
fn read_manifest(
    fetch: &dyn Fetch,
    route: &DownloadRoute,
    source: &ManifestSource,
    test: bool,
    key: &ManifestKey,
    reads: &mut Vec<ManifestRead>,
) -> Result<Release, FailureKind> {
    let (pointer, url) = if test {
        (BETA_POINTER, source.beta)
    } else {
        (STABLE_POINTER, source.stable)
    };
    let mut failure = FailureKind::Fetch;
    for url in route.candidates(url, &[]) {
        let result = fetch_text(fetch, &url)
            .map_err(|e| (FailureKind::Fetch, format!("unreachable: {e}")))
            .and_then(|text| {
                key.open(&text).map_err(|e| (FailureKind::InvalidCandidate, format!("invalid manifest: {e}")))
            })
            .and_then(|release| {
                if release.prerelease == test {
                    return Ok(release);
                }
                let label = if release.prerelease { "a test release" } else { "not a test release" };
                Err((FailureKind::InvalidCandidate, format!("{} is {label}", release.version)))
            });
        let rejected = match result {
            Ok(release) => {
                reads.push(ManifestRead { source: source.name, pointer, url, result: Ok(release.version.clone()) });
                return Ok(release);
            }
            Err((kind, why)) => {
                if kind == FailureKind::InvalidCandidate {
                    failure = kind;
                }
                why
            }
        };
        reads.push(ManifestRead { source: source.name, pointer, url, result: Err(rejected) });
    }
    Err(failure)
}
