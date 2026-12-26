//! 检查更新 (Java `featurecat.lizzie.update`): the saved update preferences, which installation
//! this client is, and the discovery of a newer release from the project's update manifests.
//!
//! The program verifies the signed manifest before using its channel, release sequence, version,
//! package entries or release link. Platform entries are keyed `{os}-{arch}-{form}` (for example
//! `windows-x86_64-nsis`). The shell checks each package's separate, version-bound signature
//! after downloading and again before installing.
//!
//! A check reads the manifests of every channel it needs from every source ([`discover`]), then
//! judges them against what this installation accepted before ([`Discovery::settle`],
//! [`AcceptedReleases`]): each channel's current manifest is the one with its highest 发布序号,
//! which can withdraw a release by naming an earlier version.
//!
//! Manifests are read through a caller-owned [`crate::resources::Fetch`], each from the candidates
//! of a [`DownloadRoute`] (下载源, saved with the network settings rather than here).

mod accepted;
pub mod deb;
mod manifest;
pub mod portable;

pub use accepted::{AcceptedRelease, AcceptedReleases};
use crate::resources::{DownloadRoute, Fetch};
use manifest::ManifestKey;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::io::Read;
use std::sync::mpsc;
use std::time::{Duration, Instant};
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

impl ManifestSource {
    /// The pointer release of 正式 (`test` false) or 测试, and the address of its manifest.
    fn pointer(&self, test: bool) -> (&'static str, &'static str) {
        if test {
            (BETA_POINTER, self.beta)
        } else {
            (STABLE_POINTER, self.stable)
        }
    }
}

/// Every source a check reads, in the order of the log. A source is added here alone:
/// [`discover`] and its callers read whatever this lists. Every source of a channel distributes
/// the same signed manifests, so the order decides nothing else.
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

/// How the log names the project's website mirror ([`crate::resources::ProjectMirror`]), which
/// carries the 正式 channel's manifest when it is approved.
pub const MIRROR_SOURCE: &str = "website mirror";

/// Java `UpdateManifestClient.MAX_ENVELOPE_BYTES`.
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// 更新通道 (`update-channel`): 正式 or 测试. Switching it changes no installed file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum UpdateChannel {
    #[default]
    Stable,
    Beta,
}

/// The saved update preferences (Java `ui.auto-check-update`, `ui.auto-download-update`,
/// `ui.update-channel`; all off and 正式 by default). The automatic ones take effect at the next
/// start; turning one off takes effect at once. Java's 更新源 is not one of them: where updates
/// come from is 下载源 ([`crate::settings::DownloadSource`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdateSettings {
    /// 启动时自动检查更新.
    pub auto_check: bool,
    /// 自动下载更新: only with 启动时自动检查更新 (`UpdatePreferences.autoDownload`).
    pub auto_download: bool,
    pub channel: UpdateChannel,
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
    /// SHA-256 (lowercase hex) of the signed manifest text: what tells two manifests of one
    /// release sequence apart.
    pub digest: String,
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
    /// No newer release, and GitHub directly supplied every current manifest.
    NoUpdate,
    /// No newer release was found, but the check cannot say this is the latest one.
    Unconfirmed(Unconfirmed),
    /// A newer release has no package for this installation.
    NoPackage,
    Offer(Box<Offer>),
    Failed(FailureKind),
    /// Two signed manifests of one channel have the same release sequence but different contents,
    /// or one differs from the manifest accepted with that sequence. The check used neither and
    /// accepted nothing.
    Conflict,
}

impl fmt::Display for CheckOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CheckOutcome::Offer(o) => write!(f, "offer {} #{} ({})", o.release.version, o.release.sequence, o.key),
            other => write!(f, "{other:?}"),
        }
    }
}

/// Why a check that found no newer release cannot say this is the latest one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Unconfirmed {
    /// A channel's current manifest came only through third-party accelerators: a signature
    /// proves who published it, not that no newer one exists.
    ThirdPartyOnly,
    /// The website mirror supplied the current stable manifest, but GitHub did not confirm it.
    WebsiteMirror,
    /// The sources gave only manifests older than the ones this installation already accepted.
    Outdated,
}

/// Java `UpdateCheckResult.FailureKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum FailureKind {
    /// No manifest could be read.
    Fetch,
    /// A manifest could not be authenticated or did not describe the expected channel.
    InvalidCandidate,
    Unexpected,
    /// (A 测试 check's channel) the sources gave only manifests older than the one accepted.
    Outdated,
    /// The record of accepted releases ([`AcceptedReleases`]) could not be read or saved.
    Record,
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
    /// [`ManifestSource::name`], or [`MIRROR_SOURCE`].
    pub source: &'static str,
    /// [`STABLE_POINTER`] or [`BETA_POINTER`]: the channel's pointer, whose manifest the website
    /// mirror copies too.
    pub pointer: &'static str,
    /// The address read: the manifest's own, or its accelerated address.
    pub url: String,
    /// The version and release sequence of the manifest, or why it was not used.
    pub result: Result<(semver::Version, u64), String>,
}

impl fmt::Display for ManifestRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (source, pointer, url) = (self.source, self.pointer, &self.url);
        match &self.result {
            Ok((version, sequence)) => write!(f, "{source} {pointer} from {url}: {version} #{sequence}"),
            Err(why) => write!(f, "{source} {pointer} from {url}: not used: {why}"),
        }
    }
}

/// The result of one check: the outcome, the 测试 channel's incomplete-candidate warnings and
/// every manifest read.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckResult {
    pub outcome: CheckOutcome,
    /// 测试 channel: no source gave a usable [`STABLE_POINTER`] manifest.
    pub stable_failure: Option<FailureKind>,
    /// 测试 channel: no source gave a usable [`BETA_POINTER`] manifest.
    pub beta_failure: Option<FailureKind>,
    /// The official reads in [`MANIFEST_SOURCES`] order (a manifest's accelerated address before
    /// its own), then the website mirror's, then the third-party ones; empty when the check read
    /// nothing.
    pub reads: Vec<ManifestRead>,
}

impl CheckResult {
    /// A result with no read behind it.
    pub fn of(outcome: CheckOutcome) -> Self {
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

/// How long 自动 waits for an official address to give a channel a usable manifest before it also
/// reads that channel through the third-party accelerators ([`ManifestCheck::fallback`]).
pub const OFFICIAL_WAIT: Duration = Duration::from_secs(5);

/// 正式 and 测试, in the order of the arrays a check keeps per channel.
const CHANNELS: [UpdateChannel; 2] = [UpdateChannel::Stable, UpdateChannel::Beta];

/// One check to run off the state lock: what [`discover`] reads and what it judges by.
#[derive(Clone, Debug)]
pub struct ManifestCheck {
    pub installed: InstalledApp,
    /// 更新检查选择快照: the channel when the check started.
    pub channel: UpdateChannel,
    /// 下载源 when the check started.
    pub route: DownloadRoute,
    /// 自动's third-party accelerators (prefixes ending in `/`, put before a whole GitHub
    /// address): a channel's manifests are also read through each of them when no official
    /// address gave a usable one in time. Empty for the other 下载源 choices.
    pub fallback: Vec<String>,
    /// 自动 with the website mirror's releases approved: its copy of the 正式 manifest
    /// ([`crate::resources::ProjectMirror::stable_manifest`]), another official address of that
    /// channel. `None` otherwise.
    pub mirror: Option<String>,
    /// The releases accepted when the check started. A manifest older than its channel's is not
    /// usable, so an accelerator's older copy gives way to the manifest's own address.
    pub accepted: AcceptedReleases,
}

/// For identical signed copies only: a direct GitHub read confirms the sequence, while a
/// mirror copy takes precedence over an accelerator when explaining a lack of confirmation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ManifestOrigin {
    Accelerator,
    WebsiteMirror,
    Github,
}

/// A signed manifest of the expected channel that a check read.
#[derive(Clone, Debug)]
struct Found {
    release: Release,
    origin: ManifestOrigin,
}

/// What one check read ([`discover`]), to be judged against the releases accepted when it is
/// used ([`Discovery::settle`]).
#[derive(Clone, Debug)]
pub struct Discovery {
    /// The answer of a check that counts no manifest: the build cannot check, or no read could
    /// be made.
    answer: Option<CheckOutcome>,
    version: semver::Version,
    /// The manifest entry of this installation.
    key: String,
    beta: bool,
    /// Per channel (正式, 测试): every signed manifest of that channel the check read.
    found: [Vec<Found>; 2],
    /// Per channel: the worst reason a read gave no signed manifest of that channel.
    failure: [Option<FailureKind>; 2],
    /// Every manifest address read, as [`CheckResult::reads`].
    pub reads: Vec<ManifestRead>,
}

impl Discovery {
    fn answered(outcome: CheckOutcome) -> Self {
        Discovery {
            answer: Some(outcome),
            version: semver::Version::new(0, 0, 0),
            key: String::new(),
            beta: false,
            found: Default::default(),
            failure: [None; 2],
            reads: Vec::new(),
        }
    }

    /// A check that could not read: it fails with `kind`, and `reads` notes each address.
    pub fn failed(kind: FailureKind, reads: Vec<ManifestRead>) -> Self {
        Discovery {
            reads,
            ..Self::answered(CheckOutcome::Failed(kind))
        }
    }

    /// Judges what the check read against `accepted`, the releases accepted now. Returns the
    /// result, and the accepted releases it leaves, to be saved before the result is used.
    ///
    /// Two signed manifests of one channel with the same release sequence but different contents
    /// (one of them may be the accepted one) stop the whole check: [`CheckOutcome::Conflict`],
    /// nothing accepted. Otherwise each channel's current manifest is the one with its highest
    /// sequence that is not below the accepted one, accepted from now on. Of the current
    /// manifests, the newest version above the installed one with a package for this installation
    /// is offered, a release before a test release of the same version. A release withdrawn by a
    /// higher sequence naming an earlier version is not offered, and nothing older is downloaded
    /// in its place. With no newer version, only a direct GitHub read of each channel's
    /// current sequence can confirm that this is the latest version.
    pub fn settle(self, accepted: &AcceptedReleases) -> (CheckResult, AcceptedReleases) {
        let mut next = accepted.clone();
        let Discovery { answer, version, key, beta, found, failure, reads } = self;
        let result = |outcome, missing: [Option<FailureKind>; 2], reads| CheckResult {
            outcome,
            stable_failure: missing[0].filter(|_| beta),
            beta_failure: missing[1].filter(|_| beta),
            reads,
        };
        if let Some(outcome) = answer {
            return (result(outcome, [None; 2], reads), next);
        }
        let channels = if beta { 2 } else { 1 };
        let conflict = (0..channels).any(|c| {
            let mut seen: BTreeMap<u64, &str> =
                accepted.get(CHANNELS[c]).map(|a| (a.sequence, a.sha256.as_str())).into_iter().collect();
            found[c]
                .iter()
                .any(|f| *seen.entry(f.release.sequence).or_insert(&f.release.digest) != f.release.digest)
        });
        if conflict {
            return (result(CheckOutcome::Conflict, [None; 2], reads), next);
        }
        let mut current = Vec::new();
        let mut unconfirmed = None;
        let mut missing = [None; 2];
        for c in 0..channels {
            let floor = accepted.get(CHANNELS[c]).map_or(0, |a| a.sequence);
            let usable = found[c].iter().filter(|f| f.release.sequence >= floor);
            match usable.max_by_key(|f| (f.release.sequence, f.origin)) {
                Some(top) => {
                    if top.release.sequence > floor {
                        let release = AcceptedRelease { sequence: top.release.sequence, sha256: top.release.digest.clone() };
                        next.set(CHANNELS[c], release);
                    }
                    match top.origin {
                        ManifestOrigin::Github => {}
                        ManifestOrigin::WebsiteMirror => unconfirmed = Some(Unconfirmed::WebsiteMirror),
                        ManifestOrigin::Accelerator => {
                            unconfirmed.get_or_insert(Unconfirmed::ThirdPartyOnly);
                        }
                    }
                    current.push(&top.release);
                }
                None if found[c].is_empty() => missing[c] = Some(failure[c].unwrap_or(FailureKind::Fetch)),
                None => missing[c] = Some(FailureKind::Outdated),
            }
        }
        let newer = || current.iter().copied().filter(|r| r.version > version);
        let best = newer()
            .filter(|r| r.platforms.contains_key(&key))
            .fold(None, |best: Option<&Release>, r| match best {
                Some(b) if !preferred(r, b) => Some(b),
                _ => Some(r),
            });
        let outcome = if let Some(release) = best {
            let asset = release.platforms[&key].clone();
            CheckOutcome::Offer(Box::new(Offer { release: release.clone(), key, asset }))
        } else if newer().next().is_some() {
            CheckOutcome::NoPackage
        } else if !current.is_empty() {
            unconfirmed.map_or(CheckOutcome::NoUpdate, CheckOutcome::Unconfirmed)
        } else if missing.contains(&Some(FailureKind::Outdated)) {
            CheckOutcome::Unconfirmed(Unconfirmed::Outdated)
        } else if missing.contains(&Some(FailureKind::InvalidCandidate)) {
            CheckOutcome::Failed(FailureKind::InvalidCandidate)
        } else {
            CheckOutcome::Failed(FailureKind::Fetch)
        };
        (result(outcome, missing, reads), next)
    }
}

/// Java `UpdateDiscovery.discover`: one check of `check.channel`, run off the state lock.
///
/// 正式 reads every source's [`STABLE_POINTER`] manifest, and `check.mirror` when there is one; 测试
/// also every source's [`BETA_POINTER`] manifest. All of them are read at once, each from its
/// `check.route` candidates: through a chosen accelerator first and at the manifest's own address
/// only when that gives no usable manifest; otherwise at its own address, and under 自动 also
/// through each of `check.fallback` for a channel no official address (the mirror's included) gave
/// a usable manifest within `official_wait` (or at all). A usable manifest is signed with `pubkey`,
/// for that channel, and not older than the one the channel accepted. The check waits for every
/// read it started, however early another one answers.
pub fn discover(check: &ManifestCheck, pubkey: &str, official_wait: Duration, fetch: &(dyn Fetch + Sync)) -> Discovery {
    let installed = &check.installed;
    if installed.form == InstallForm::Unpackaged {
        return Discovery::answered(CheckOutcome::UnavailableBuild);
    }
    if !installed.signing_configured {
        return Discovery::answered(CheckOutcome::SigningNotConfigured);
    }
    let Ok(manifest_key) = ManifestKey::new(pubkey) else {
        return Discovery::answered(CheckOutcome::SigningNotConfigured);
    };
    let Some(key) = installed.asset_key().filter(|_| installed.form.hands_over()) else {
        return Discovery::answered(CheckOutcome::UnsupportedForm);
    };
    let beta = check.channel == UpdateChannel::Beta;
    let tests: &[bool] = if beta { &[false, true] } else { &[false] };
    let floor = CHANNELS.map(|c| check.accepted.get(c).map_or(0, |a| a.sequence));
    let mut chains = Vec::new();
    for source in MANIFEST_SOURCES {
        for &test in tests {
            let own = source.pointer(test).1;
            let candidates = check.route.candidates(own, &[]);
            let chain = |urls| Chain { name: source.name, test, github: Some(own), urls };
            if matches!(check.route, DownloadRoute::Accelerated(_)) {
                chains.push(chain(candidates));
            } else {
                chains.extend(candidates.into_iter().map(|url| chain(vec![url])));
            }
        }
    }
    if let Some(url) = &check.mirror {
        chains.push(Chain { name: MIRROR_SOURCE, test: false, github: None, urls: vec![url.clone()] });
    }
    let official = chains.len();
    for source in MANIFEST_SOURCES {
        for &test in tests {
            let own = source.pointer(test).1;
            chains.extend(check.fallback.iter().map(|prefix| Chain {
                name: source.name,
                test,
                github: Some(own),
                urls: vec![format!("{prefix}{own}")],
            }));
        }
    }
    let done = read_all(&chains, official, official_wait, fetch, &manifest_key, floor);
    let mut found: [Vec<Found>; 2] = Default::default();
    let mut failure = [None; 2];
    let mut reads = Vec::new();
    for (chain, attempts) in chains.iter().zip(done) {
        let pointer = if chain.test { BETA_POINTER } else { STABLE_POINTER };
        let c = chain.test as usize;
        for Attempt { url, result } in attempts {
            let result = match result {
                Ok(release) => {
                    let used = if release.sequence < floor[c] {
                        Err(format!(
                            "release #{} is older than release #{} this program accepted",
                            release.sequence, floor[c]
                        ))
                    } else {
                        Ok((release.version.clone(), release.sequence))
                    };
                    let origin = match chain.github {
                        None => ManifestOrigin::WebsiteMirror,
                        Some(address) if url == address => ManifestOrigin::Github,
                        Some(_) => ManifestOrigin::Accelerator,
                    };
                    found[c].push(Found { release, origin });
                    used
                }
                Err((kind, why)) => {
                    if failure[c] != Some(FailureKind::InvalidCandidate) {
                        failure[c] = Some(kind);
                    }
                    Err(why)
                }
            };
            reads.push(ManifestRead { source: chain.name, pointer, url, result });
        }
    }
    Discovery { answer: None, version: installed.version.clone(), key, beta, found, failure, reads }
}

/// The addresses of one manifest a check reads, in turn until one gives a usable manifest.
struct Chain {
    /// [`ManifestRead::source`].
    name: &'static str,
    test: bool,
    /// The direct GitHub address for a repository pointer; absent for the website mirror.
    github: Option<&'static str>,
    urls: Vec<String>,
}

/// One read of a manifest address: the signed manifest of the expected channel, or why not.
struct Attempt {
    url: String,
    result: Result<Release, (FailureKind, String)>,
}

impl Attempt {
    fn usable(&self, floor: u64) -> bool {
        self.result.as_ref().is_ok_and(|r| r.sequence >= floor)
    }
}

/// Reads `chains` on threads of their own: `chains[..official]` at once, and each of the
/// third-party ones after them once its channel needs it: when that channel's official reads have
/// all ended, or `official_wait` has passed, without a usable manifest (one not below the
/// channel's `floor`). Returns every chain's reads, none for one never started; it ends when every
/// started chain has.
fn read_all(
    chains: &[Chain],
    official: usize,
    official_wait: Duration,
    fetch: &(dyn Fetch + Sync),
    key: &ManifestKey,
    floor: [u64; 2],
) -> Vec<Vec<Attempt>> {
    read_all_with(chains, official, official_wait, floor, |chain, ch_floor| read_chain(fetch, key, chain, ch_floor), || {})
}

fn read_all_with<F, P>(
    chains: &[Chain],
    official: usize,
    official_wait: Duration,
    floor: [u64; 2],
    read_one: F,
    mut before_check: P,
) -> Vec<Vec<Attempt>>
where
    F: Fn(&Chain, u64) -> Vec<Attempt> + Sync,
    P: FnMut(),
{
    let mut done: Vec<Vec<Attempt>> = chains.iter().map(|_| Vec::new()).collect();
    let deadline = Instant::now() + official_wait;
    std::thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        let start = |i: usize| {
            let (tx, chain) = (tx.clone(), &chains[i]);
            let read_one = &read_one;
            scope.spawn(move || {
                let _ = tx.send((i, read_one(chain, floor[chain.test as usize])));
            });
        };
        (0..official).for_each(start);
        let mut running = official;
        // Per channel: the official reads still running, whether one gave a usable manifest, and
        // the third-party reads not started.
        let mut left = [0; 2];
        chains[..official].iter().for_each(|c| left[c.test as usize] += 1);
        let mut answered = [false; 2];
        let mut waiting: [Vec<usize>; 2] = Default::default();
        (official..chains.len()).for_each(|i| waiting[chains[i].test as usize].push(i));
        loop {
            before_check();
            while let Ok((i, attempts)) = rx.try_recv() {
                running -= 1;
                if i < official {
                    let c = chains[i].test as usize;
                    left[c] -= 1;
                    answered[c] |= attempts.iter().any(|a| a.usable(floor[c]));
                }
                done[i] = attempts;
            }
            let expired = Instant::now() >= deadline;
            for c in 0..2 {
                if answered[c] {
                    waiting[c].clear();
                } else if left[c] == 0 || expired {
                    running += waiting[c].len();
                    waiting[c].drain(..).for_each(start);
                }
            }
            if running == 0 {
                break;
            }
            let next = if waiting.iter().any(|w| !w.is_empty()) {
                rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            } else {
                rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
            };
            let (i, attempts) = match next {
                Ok(read) => read,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            running -= 1;
            if i < official {
                let c = chains[i].test as usize;
                left[c] -= 1;
                answered[c] |= attempts.iter().any(|a| a.usable(floor[c]));
            }
            done[i] = attempts;
        }
    });
    done
}

/// Reads `chain`'s addresses in turn until one gives a usable manifest (not below `floor`).
fn read_chain(fetch: &dyn Fetch, key: &ManifestKey, chain: &Chain, floor: u64) -> Vec<Attempt> {
    let mut attempts = Vec::new();
    for url in &chain.urls {
        let result = fetch_text(fetch, url)
            .map_err(|e| (FailureKind::Fetch, format!("unreachable: {e}")))
            .and_then(|text| key.open(&text).map_err(|e| (FailureKind::InvalidCandidate, format!("invalid manifest: {e}"))))
            .and_then(|release| {
                if release.prerelease == chain.test {
                    return Ok(release);
                }
                let label = if release.prerelease { "a test release" } else { "not a test release" };
                Err((FailureKind::InvalidCandidate, format!("{} is {label}", release.version)))
            });
        let attempt = Attempt { url: url.clone(), result };
        let usable = attempt.usable(floor);
        attempts.push(attempt);
        if usable {
            break;
        }
    }
    attempts
}

/// Whether `release` goes before `other` of the releases a check may offer.
fn preferred(release: &Release, other: &Release) -> bool {
    release.version > other.version || (release.version == other.version && other.prerelease && !release.prerelease)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Condvar, Mutex};

    fn dummy_release(prerelease: bool, sequence: u64) -> Release {
        Release {
            version: semver::Version::new(1, 0, 0),
            prerelease,
            sequence,
            notes_url: None,
            platforms: BTreeMap::new(),
            digest: format!("digest-{sequence}"),
        }
    }

    #[test]
    fn queued_timely_official_result_prevents_third_party_fallback_after_deadline() {
        let chain = |test, url: &str| Chain { name: MANIFEST_SOURCES[0].name, test, github: Some(""), urls: vec![url.into()] };
        let chains = vec![
            // Official: stable repo A fails first, stable repo B succeeds, beta stalls past deadline.
            chain(false, "https://official/stable-fail"),
            chain(false, "https://official/stable-ok"),
            chain(true, "https://official/beta-slow"),
            // Third-party fallbacks: one per channel.
            chain(false, "https://acc.test/stable"),
            chain(true, "https://acc.test/beta"),
        ];
        let stable_done = (Mutex::new(0usize), Condvar::new());
        let release_beta = (Mutex::new(false), Condvar::new());
        let stable_fallback_calls = AtomicUsize::new(0);
        let beta_fallback_calls = AtomicUsize::new(0);
        let paused_once = AtomicBool::new(false);

        let done = read_all_with(
            &chains,
            3,
            Duration::from_millis(10),
            [1, 1],
            |chain, _| {
                let url = &chain.urls[0];
                match url.as_str() {
                    "https://official/stable-fail" => {
                        let (lock, cv) = &stable_done;
                        *lock.lock().unwrap() += 1;
                        cv.notify_all();
                        vec![Attempt { url: url.clone(), result: Err((FailureKind::Fetch, "fail".into())) }]
                    }
                    "https://official/stable-ok" => {
                        let (lock, cv) = &stable_done;
                        *lock.lock().unwrap() += 1;
                        cv.notify_all();
                        vec![Attempt { url: url.clone(), result: Ok(dummy_release(false, 2)) }]
                    }
                    "https://official/beta-slow" => {
                        let (lock, cv) = &release_beta;
                        let mut go = lock.lock().unwrap();
                        while !*go {
                            go = cv.wait(go).unwrap();
                        }
                        vec![Attempt { url: url.clone(), result: Err((FailureKind::Fetch, "slow fail".into())) }]
                    }
                    "https://acc.test/stable" => {
                        stable_fallback_calls.fetch_add(1, Ordering::SeqCst);
                        vec![Attempt { url: url.clone(), result: Ok(dummy_release(false, 2)) }]
                    }
                    "https://acc.test/beta" => {
                        beta_fallback_calls.fetch_add(1, Ordering::SeqCst);
                        let (lock, cv) = &release_beta;
                        *lock.lock().unwrap() = true;
                        cv.notify_all();
                        vec![Attempt { url: url.clone(), result: Ok(dummy_release(true, 2)) }]
                    }
                    other => panic!("unexpected url {other}"),
                }
            },
            || {
                if !paused_once.swap(true, Ordering::SeqCst) {
                    let (lock, cv) = &stable_done;
                    let mut count = lock.lock().unwrap();
                    while *count < 2 {
                        count = cv.wait(count).unwrap();
                    }
                    // Let both official sends land in rx AND cross the 10 ms deadline before
                    // the coordinator evaluates `expired`.
                    std::thread::sleep(Duration::from_millis(30));
                }
            },
        );

        assert_eq!(stable_fallback_calls.load(Ordering::SeqCst), 0, "timely queued stable official result must suppress third-party fallback");
        assert_eq!(beta_fallback_calls.load(Ordering::SeqCst), 1, "timed-out beta channel must still fall back to third-party");
        assert!(done[3].is_empty());
        assert_eq!(done[4].len(), 1);
    }
}
