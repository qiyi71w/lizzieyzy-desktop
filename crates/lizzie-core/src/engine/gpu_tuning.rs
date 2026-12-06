//! Whether a KataGo start will first tune for the GPU when the engine does not say so on stderr.
//!
//! A TensorRT KataGo builds its network for the GPU at start-up and keeps the result in
//! `<homeDataDir>/trtcache` (trtbackend.cpp: a timing cache, or a plan cache in builds with
//! `CACHE_TENSORRT_PLAN`); without one that takes minutes. It announces this only through its log
//! ("Creating new timing cache" / "Creating new plan cache"), which reaches stderr only with
//! `logToStderr = true` — the packaged `gtp.cfg` keeps it off, and turning it on would send the
//! whole log and GTP traffic to stderr and the console. So the cache folder is looked at before
//! the launch: no cache file at all means the first run tunes. A cache made for another GPU or
//! network still leaves a file there; that start tunes too but is not announced (the notice errs
//! towards silence, never claims a wait that does not come).

use std::path::{Path, PathBuf};

use super::gtp::LaunchSpec;
use super::profile::EngineProfile;

/// The managed TensorRT package (`resources` asset id; its install folder carries the same name).
const TENSORRT_ASSET: &str = "windows-tensorrt";

/// `profile` launches a TensorRT KataGo (the managed package) whose tuning cache folder holds no
/// cache file yet.
pub(crate) fn tensorrt_without_cache(profile: &EngineProfile, spec: &LaunchSpec) -> bool {
    let tensorrt = profile.managed.as_ref().is_some_and(|m| m.asset_id == TENSORRT_ASSET)
        || spec.program.to_ascii_lowercase().contains(TENSORRT_ASSET);
    if !tensorrt {
        return false;
    }
    let Some(home) = home_data_dir(spec) else { return false };
    let cached = std::fs::read_dir(home.join("trtcache"))
        .map(|entries| entries.flatten().any(|e| e.file_name().to_string_lossy().starts_with("trt-")))
        .unwrap_or(false);
    !cached
}

/// KataGo's `homeDataDir`: as the launch sets it ([`LaunchSpec::katago_setting`]), else its
/// default (`KataGoData` beside the executable on Windows, `~/.katago` elsewhere; homedata.cpp).
/// A relative folder is taken from the engine's working directory, as KataGo does.
fn home_data_dir(spec: &LaunchSpec) -> Option<PathBuf> {
    if let Some(dir) = spec.katago_setting("homeDataDir") {
        return Some(spec.resolve(Path::new(&dir)));
    }
    if cfg!(windows) {
        Some(Path::new(&spec.program).parent()?.join("KataGoData"))
    } else {
        Some(PathBuf::from(std::env::var_os("HOME")?).join(".katago"))
    }
}
