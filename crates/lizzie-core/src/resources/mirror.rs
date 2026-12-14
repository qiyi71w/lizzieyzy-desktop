//! The project's website mirror (Cloudflare R2): the second official source of the 正式 channel's
//! update manifest and of its current release's packages, and of the HumanSL model that
//! LizzieYzy Next (Java) keeps there. Objects sit at the paths the publishing side writes
//! (`tools/r2-release.mjs`), under one root.
//!
//! Each part needs the project owner's approval before this program reads it: until then no
//! request goes to the mirror. Approved or not, the mirror adds addresses under 自动 only: 仅 GitHub,
//! a chosen accelerator and a custom address never reach it for a file on GitHub. Whatever comes
//! from it is checked like the same file from GitHub or KataGo: manifests by their signature and
//! release sequence, packages by their signature, HumanSL by its pinned size and SHA-256.
use crate::update::MANIFEST_NAME;
use crate::version::display_version;

/// The mirror's public address in this version.
pub const PROJECT_MIRROR_ROOT: &str = "https://download.goagent.top/";

/// Where the mirror is and which of its parts this program may read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectMirror {
    /// The public address, ending in `/`. An acceptance build puts a local server here; the paths
    /// under it stay the same.
    pub root: String,
    /// The 正式 channel's signed manifest and its release's installers, portable zip and update
    /// packages.
    pub releases: bool,
    /// The HumanSL model, the same file as at its KataGo address.
    pub human_sl: bool,
}

impl ProjectMirror {
    /// This version's mirror: neither part is approved yet, so nothing is read from it.
    pub fn builtin() -> Self {
        ProjectMirror { root: PROJECT_MIRROR_ROOT.into(), releases: false, human_sl: false }
    }

    /// The 正式 channel's signed manifest: the same file as on the `tauri-stable` pointers.
    pub fn stable_manifest(&self) -> Option<String> {
        self.releases.then(|| format!("{}tauri/channels/stable/{MANIFEST_NAME}", self.root))
    }

    /// The mirror's copy of a package of release `version` whose address is `url`: the file of
    /// that name in the release's folder (`tauri/releases/<tag>/<file>`), where `<tag>` is the
    /// release tag `tauri-next-YYYY-MM-DD.N` of `version`. Only a dated version has one, and only a
    /// package on a GitHub release is mirrored. The mirror carries 正式 releases alone: a test
    /// release has dated versions too, so the caller asks only for a release's packages.
    pub fn release_package(&self, version: &semver::Version, url: &str) -> Option<String> {
        if !self.releases {
            return None;
        }
        let display = display_version(version);
        if !display.starts_with("next-") {
            return None;
        }
        let url = url::Url::parse(url).ok()?;
        if url.scheme() != "https" || url.host_str() != Some("github.com") || url.query().is_some() {
            return None;
        }
        let segments: Vec<&str> = url.path_segments()?.collect();
        let [_, _, "releases", "download", _, file] = segments.as_slice() else {
            return None;
        };
        if file.is_empty() || matches!(*file, "." | "..") {
            return None;
        }
        Some(format!("{}tauri/releases/tauri-{display}/{file}", self.root))
    }

    /// The mirror's copy of the HumanSL model `file_name` (`models/humansl/<file>`).
    pub fn human_sl_model(&self, file_name: &str) -> Option<String> {
        self.human_sl.then(|| format!("{}models/humansl/{file_name}", self.root))
    }
}
