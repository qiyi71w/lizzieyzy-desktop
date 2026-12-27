//! Engine resources, independent of Tauri and the application-state writer.
//!
//! Wave 2 uses [`Catalog::embedded`], [`detect_machine`] with a [`Probe`], and [`recommend`]
//! for read-only discovery. [`download`] accepts a caller-owned HTTP [`Fetch`] adapter,
//! cancellation token and progress callback. [`ResourceStore`] stages package/runtime installs,
//! imports weights, maintains receipts and inventories only its resource directory.
//! [`verify_engine`] and [`verify_cuda`] are explicit process operations; [`plan_setup`]
//! returns a profile change without mutating profiles or starting an engine. The caller owns
//! confirmation, task identity, stale-result rejection and committing the returned plan.

mod adaptive;
mod catalog;
mod download;
mod machine;
mod mirror;
mod probe;
mod recommendation;
mod route_cache;
mod runtime;
mod setup;
mod store;
mod verification;
mod weights;

pub use adaptive::*;
pub use catalog::*;
pub use download::*;
pub use machine::*;
pub use mirror::*;
pub use probe::*;
pub use recommendation::*;
pub use route_cache::*;
pub use runtime::*;
pub use setup::*;
pub use store::*;
pub use verification::*;
pub use weights::*;

use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// Java `BundledKataGoProfile`: ownership survives only while the command is unchanged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct ManagedProfile {
    pub command: String,
    pub asset_id: String,
    pub weight_path: String,
    pub config_path: String,
}

#[derive(Debug)]
pub enum ResourceError {
    Io(std::io::Error),
    Invalid(String),
    Integrity {
        expected: String,
        actual: String,
    },
    Cancelled,
    Http(u16),
    /// Import did not match a trusted asset; no installed resource was changed.
    ImportMismatch,
    /// No response came: the connection could not be made (refused, reset, name not resolved).
    Unreachable(String),
    /// An HTTPS connection was answered with data that is not TLS: software on this computer that
    /// filters HTTPS (an ad blocker, security software) or the network intercepted it.
    Intercepted(String),
    /// A TLS handshake or certificate verification failed.
    Tls(String),
    /// An accelerator redirected to an address that [`redirect_allowed`] refuses.
    RedirectRefused(String),
    /// A 206 Partial Content response lacked a valid or matching `Content-Range`.
    InvalidRange(String),
    /// Response was not the expected binary file (HTML/JSON/XML error page or unexpected length).
    UnexpectedContent(String),
    /// Saved manual proxy configuration is invalid (local configuration error; do not try next source).
    InvalidProxy(String),
    /// The response stopped before the whole file arrived: the connection broke, or nothing came
    /// for [`STALL_TIMEOUT`].
    Interrupted(String),
    /// No answer to the request came within [`STALL_TIMEOUT`].
    TimedOut(String),
    /// A weight import of a file that is not a `.bin.gz`, `.txt.gz` or `.onnx` file; nothing was
    /// copied. The interface names the accepted formats in its own language.
    UnsupportedWeight,
    /// A catalog experimental-backend package imported through the default entry without selecting
    /// and confirming its experimental backend; nothing was installed.
    ExperimentalPackage,
    /// An engine package's config file location holds something that is not a regular file (a
    /// folder, a link): it was left as it is and the package was not installed.
    ConfigBlocked(std::path::PathBuf),
    /// Rollback left these config files in place. The cause still determines the task outcome.
    KeptConfigs { cause: Box<ResourceError>, names: Vec<String> },
}
impl ResourceError {
    /// A request that failed before any response, which another attempt may not meet.
    pub fn before_response(&self) -> bool {
        matches!(self, Self::Unreachable(_) | Self::Intercepted(_))
    }
}

impl fmt::Display for ResourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => e.fmt(f),
            Self::Invalid(s) => f.write_str(s),
            Self::Integrity { expected, actual } => {
                write!(f, "Integrity failure: expected {expected}; actual {actual}")
            }
            Self::Cancelled => f.write_str("Cancelled"),
            Self::KeptConfigs { cause, names } => write!(f, "{cause}; kept: {}", names.join(", ")),
            Self::Http(status) => write!(f, "HTTP {status}"),
            Self::ImportMismatch => {
                f.write_str("Archive does not match a catalog package for this platform; nothing changed")
            }
            Self::Unreachable(s) => f.write_str(s),
            Self::Intercepted(s) => write!(f, "HTTPS connection intercepted: {s}"),
            Self::Tls(s) => write!(f, "TLS error: {s}"),
            Self::RedirectRefused(s) => write!(f, "Redirect to another site refused: {s}"),
            Self::InvalidRange(s) => write!(f, "Invalid range response: {s}"),
            Self::UnexpectedContent(s) => write!(f, "Unexpected response content: {s}"),
            Self::InvalidProxy(s) => write!(f, "Invalid manual proxy: {s}"),
            Self::Interrupted(s) => write!(f, "Download interrupted: {s}"),
            Self::TimedOut(s) => write!(f, "No answer in time: {s}"),
            Self::UnsupportedWeight => f.write_str("Unsupported weight file; expected .bin.gz, .txt.gz or .onnx"),
            Self::ExperimentalPackage => f.write_str(
                "Experimental backend package requires selecting and confirming its experimental backend before importing",
            ),
            Self::ConfigBlocked(path) => {
                write!(f, "The config file location is not a regular file: {}", path.display())
            }
        }
    }
}
impl std::error::Error for ResourceError {}
impl From<std::io::Error> for ResourceError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<serde_json::Error> for ResourceError {
    fn from(e: serde_json::Error) -> Self {
        Self::Invalid(e.to_string())
    }
}
impl From<zip::result::ZipError> for ResourceError {
    fn from(e: zip::result::ZipError) -> Self {
        Self::Invalid(e.to_string())
    }
}
pub type ResourceResult<T> = Result<T, ResourceError>;

pub(crate) fn check_cancel(cancel: &std::sync::atomic::AtomicBool) -> ResourceResult<()> {
    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
        Err(ResourceError::Cancelled)
    } else {
        Ok(())
    }
}
pub(crate) fn invalid(message: impl Into<String>) -> ResourceError {
    ResourceError::Invalid(message.into())
}
pub(crate) fn matches_pattern(pattern: &str, text: &str) -> bool {
    fancy_regex::Regex::new(pattern)
        .expect("static resource pattern")
        .is_match(text)
        .unwrap_or(false)
}
