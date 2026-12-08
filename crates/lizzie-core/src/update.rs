//! 检查更新 (Java `featurecat.lizzie.update`): the saved update preferences, which installation
//! this client is, and the discovery of a newer release from the project's update manifests.
//!
//! A release is described by one update manifest, the static manifest of the Tauri updater with
//! a few additions: `prerelease` (the release's channel), `notesUrl` (查看 Release) and, per
//! platform entry, the package `size` and optional download `mirrors`. Platform entries are keyed
//! `{os}-{arch}-{form}` (for example `windows-x86_64-nsis`), so the current installation form is
//! chosen exactly and a portable or package-managed client is never offered an installer.
//! Every package carries the Tauri updater signature, which binds the package bytes and its
//! version to the project's update key; it is checked by the platform adapter before a package
//! counts as prepared and again before it is installed. The manifest itself is not signed, so
//! reading it from several [`MANIFEST_SOURCES`] trusts no package more.
//!
//! This module does no I/O of its own: manifests are read through a caller-owned
//! [`crate::resources::Fetch`], each from the candidates of a [`DownloadRoute`].

pub mod deb;
pub mod portable;

use crate::resources::{DownloadRoute, Fetch};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::io::Read;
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub url: String,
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

/// A parsed update manifest.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: semver::Version,
    pub prerelease: bool,
    pub notes_url: Option<String>,
    pub platforms: BTreeMap<String, ReleaseAsset>,
    /// The manifest as received: the Tauri updater reads its own fields from it at installation.
    pub raw: serde_json::Value,
}

fn http_url(value: &str) -> bool {
    url::Url::parse(value)
        .is_ok_and(|u| matches!(u.scheme(), "https" | "http") && u.host_str().is_some_and(|h| !h.is_empty()))
}

/// Reads an update manifest. Unknown fields are ignored; a malformed entry rejects the whole
/// manifest, as Java's `UpdateManifest.parse` does.
pub fn parse_release(text: &str) -> Result<Release, String> {
    let raw: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let object = raw.as_object().ok_or("the manifest is not an object")?;
    let version = object
        .get("version")
        .and_then(|v| v.as_str())
        .ok_or("the manifest has no version")?;
    let version = semver::Version::parse(version.trim().trim_start_matches('v')).map_err(|e| e.to_string())?;
    let prerelease = match object.get("prerelease") {
        None | Some(serde_json::Value::Null) => false,
        Some(v) => v.as_bool().ok_or("prerelease is not a boolean")?,
    };
    let notes_url = match object.get("notesUrl") {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => {
            let url = v
                .as_str()
                .filter(|u| http_url(u))
                .ok_or("notesUrl is not a web address")?;
            Some(url.to_string())
        }
    };
    let entries = object
        .get("platforms")
        .and_then(|v| v.as_object())
        .ok_or("the manifest has no platforms")?;
    let mut platforms = BTreeMap::new();
    for (key, entry) in entries {
        let text = |name: &str| entry.get(name).and_then(|v| v.as_str()).map(str::trim).unwrap_or("");
        let url = text("url");
        if !http_url(url) {
            return Err(format!("{key} has no valid url"));
        }
        let signature = text("signature");
        if signature.is_empty() {
            return Err(format!("{key} has no signature"));
        }
        let size = entry
            .get("size")
            .and_then(|v| v.as_u64())
            .filter(|n| *n > 0)
            .ok_or(format!("{key} has no size"))?;
        let mut mirrors = Vec::new();
        if let Some(list) = entry.get("mirrors") {
            for mirror in list.as_array().ok_or(format!("{key} mirrors is not a list"))? {
                let mirror = mirror.as_str().map(str::trim).unwrap_or("");
                if !http_url(mirror) {
                    return Err(format!("{key} has an invalid mirror"));
                }
                mirrors.push(mirror.to_string());
            }
        }
        platforms.insert(
            key.clone(),
            ReleaseAsset {
                url: url.into(),
                mirrors,
                signature: signature.into(),
                size,
            },
        );
    }
    if platforms.is_empty() {
        return Err("the manifest has no platforms".into());
    }
    Ok(Release {
        version,
        prerelease,
        notes_url,
        platforms,
        raw,
    })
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
    /// A 测试-channel candidate was unreadable or announced the wrong channel.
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
/// [`STABLE_POINTER`] and [`BETA_POINTER`] manifests. Each manifest is read from the first of its
/// `route` candidates (the accelerated address, then its own) that gives one announcing the
/// channel of its pointer; a candidate that gives anything else is passed over for the next. Of
/// the manifests used, the newest release newer than this client with a package for this
/// installation is offered; between equal versions a release goes before a test release, then the
/// earlier source before the later. Without such a release the check finds
/// [`CheckOutcome::NoPackage`] when a newer release lacks this installation's package, else
/// [`CheckOutcome::NoUpdate`] (also when 正式's last candidate read only a test release); it fails
/// only when no source gave a manifest it could use.
pub fn discover(
    installed: &InstalledApp,
    channel: UpdateChannel,
    route: &DownloadRoute,
    fetch: &dyn Fetch,
) -> CheckResult {
    if installed.form == InstallForm::Unpackaged {
        return CheckResult::of(CheckOutcome::UnavailableBuild);
    }
    if !installed.signing_configured {
        return CheckResult::of(CheckOutcome::SigningNotConfigured);
    }
    let Some(key) = installed.asset_key().filter(|_| installed.form.hands_over()) else {
        return CheckResult::of(CheckOutcome::UnsupportedForm);
    };
    let beta = channel == UpdateChannel::Beta;
    let pointers: &[bool] = if beta { &[false, true] } else { &[false] };
    let mut reads = Vec::new();
    let mut answered = false;
    // Per pointer (正式, 测试): whether any source's manifest was used, else the worst failure.
    let mut used = [false; 2];
    let mut failure: [Option<FailureKind>; 2] = [None; 2];
    let mut best: Option<Release> = None;
    let mut newer_without_package = false;
    for source in MANIFEST_SOURCES {
        for &test in pointers {
            let (pointer, url) = if test {
                (BETA_POINTER, source.beta)
            } else {
                (STABLE_POINTER, source.stable)
            };
            let (url, read) = read_manifest(fetch, route, source, pointer, url, test, &mut reads);
            // 正式 never offers a test release, and finds no update in it; for 测试 a pointer that
            // announces the other channel is an invalid candidate.
            let read = read.map_err(|(kind, why, other_channel)| {
                answered |= other_channel && !beta;
                (kind, why)
            });
            let result = match read {
                Ok(release) => {
                    answered = true;
                    used[test as usize] = true;
                    let version = release.version.clone();
                    if release.version > installed.version {
                        if !release.platforms.contains_key(&key) {
                            newer_without_package = true;
                        } else if best.as_ref().is_none_or(|b| preferred(&release, b)) {
                            best = Some(release);
                        }
                    }
                    Ok(version)
                }
                Err((kind, why)) => {
                    let worst = &mut failure[test as usize];
                    if *worst != Some(FailureKind::InvalidCandidate) {
                        *worst = Some(kind);
                    }
                    Err(why)
                }
            };
            reads.push(ManifestRead {
                source: source.name,
                pointer,
                url,
                result,
            });
        }
    }
    let outcome = match best {
        Some(release) => {
            let asset = release.platforms[&key].clone();
            CheckOutcome::Offer(Box::new(Offer { release, key, asset }))
        }
        None if newer_without_package => CheckOutcome::NoPackage,
        None if answered => CheckOutcome::NoUpdate,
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

/// One manifest from the first of its `route` candidates that gives one announcing the channel of
/// its pointer (`test`), with the address it came from (else the last one tried); the candidates
/// before it are noted in `reads`. [`FailureKind::Fetch`] when it could not be read,
/// [`FailureKind::InvalidCandidate`] when what was read is not a manifest or announces the other
/// channel (then the flag is set).
fn read_manifest(
    fetch: &dyn Fetch,
    route: &DownloadRoute,
    source: &ManifestSource,
    pointer: &'static str,
    url: &str,
    test: bool,
    reads: &mut Vec<ManifestRead>,
) -> (String, Result<Release, (FailureKind, String, bool)>) {
    let mut candidates = route.candidates(url, &[]).into_iter().peekable();
    loop {
        let candidate = candidates.next().expect("a manifest has its own address");
        let read = fetch_text(fetch, &candidate)
            .map_err(|e| (FailureKind::Fetch, format!("unreachable: {e}"), false))
            .and_then(|text| {
                parse_release(&text).map_err(|e| (FailureKind::InvalidCandidate, format!("invalid manifest: {e}"), false))
            })
            .and_then(|release| {
                if release.prerelease == test {
                    return Ok(release);
                }
                let label = if release.prerelease { "a test release" } else { "not a test release" };
                Err((FailureKind::InvalidCandidate, format!("{} is {label}", release.version), true))
            });
        match read {
            Err((_, why, _)) if candidates.peek().is_some() => reads.push(ManifestRead {
                source: source.name,
                pointer,
                url: candidate,
                result: Err(why),
            }),
            read => return (candidate, read),
        }
    }
}
