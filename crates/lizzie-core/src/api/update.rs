use crate::resources::{DownloadSourceInfo, DownloadSwitchNotice};
use crate::update::{FailureKind, InstallForm, Unconfirmed, UpdateChannel, UpdateSettings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 检查更新 (Menu.java:5274-5277, `CheckUpdateDialog`, `WindowsUpdateDialog`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum UpdateCommand {
    /// The page's 更新通道 and the two automatic options, saved at once (下载源 is saved with
    /// [`crate::api::ResourceCommand::SetDownloadSource`]).
    Settings { settings: UpdateSettings },
    /// 检查更新: a manual check with the saved channel and 下载源.
    Check,
    /// 立即更新 on the offer `offer`: prepares its package if needed, then installs it.
    Update { offer: u64 },
    /// 暂停 / 继续 of a running download.
    TogglePause,
    /// 取消: stops the download; what was downloaded is kept for the next try.
    Cancel,
    /// 继续 after a cancelled or failed download.
    Retry,
}

/// Who started the current check (Java `UpdateCheckCoordinator.Origin`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum UpdateOrigin {
    Automatic,
    Manual,
}

/// Java `UpdateCheckResult.Reason`, with the outcomes of comparing signed manifests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum UpdateOutcome {
    UnavailableBuild,
    SigningNotConfigured,
    UnsupportedForm,
    NoUpdate,
    /// No newer release was found, but this may not be the latest one
    /// ([`UpdateResultView::unconfirmed`] says why).
    Unconfirmed,
    NoPackage,
    Offer,
    Failed,
    /// Two signed manifests of one channel and release sequence differ: nothing was used.
    Conflict,
}

/// Java `UpdateCheckCoordinator.DownloadPhase`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, TS)]
pub enum UpdateDownloadPhase {
    #[default]
    None,
    Downloading,
    Paused,
    Cancelled,
    Failed,
    /// Downloaded and its signature verified; waiting for 立即更新.
    Ready,
}

/// Why preparing or installing failed (`UpdateText.userFacingError`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum UpdateError {
    /// The package's signature, version or size did not match; nothing was installed.
    Integrity,
    /// No download source could deliver the package.
    Sources,
    /// Installing the verified package failed; the installed program is unchanged.
    Install,
    /// Portable zip: the program folder cannot be written, so nothing was changed.
    Permission,
    /// Portable zip: a program file was in use and could not be replaced; the old files were put
    /// back.
    InUse,
    /// Portable zip: a folder on the way to a program file, or the file itself, is a link or a
    /// junction ([`UpdateView::handover_location`]); the update stopped there so that nothing
    /// outside the program folder changed, and the old files were put back.
    Link,
    /// Portable zip: the replacement was interrupted (the computer stopped, say); the old files
    /// were put back at start.
    Interrupted,
    /// Portable zip: the old files could not all be put back yet; it is tried again at the next
    /// start. With [`UpdateView::handover_location`], the link or junction a file is not put back
    /// through.
    Unrecovered,
    /// Portable zip: as [`UpdateError::Unrecovered`], but the link or junction
    /// ([`UpdateView::handover_location`]) is the update's work folder itself, which holds what
    /// putting the old files back needs: an empty folder in its place does not bring them back.
    UnrecoveredWorkFolder,
    /// Deb: the system's authorization prompt was dismissed; nothing was installed.
    AuthorizationDismissed,
    /// Deb: the system did not grant authorization, or could not ask for it; nothing was
    /// installed.
    Unauthorized,
    /// Deb: the system package manager refused or failed; the installed program is unchanged.
    PackageManager,
    /// Deb: the installation stopped part-way and the package is not in an installed state; the
    /// package manager has to finish it or the package be installed again.
    PackageUnfinished,
    /// This computer could not write the package: its disk is full, the folder is not writable,
    /// or another local write failed ([`UpdateDownloadView::local_failure`]). No download address
    /// is to blame, so none is tried after it.
    Local,
    Generic,
}

/// With [`UpdateError::Sources`]: why the last of the package's download addresses failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "type")]
pub enum SourceFailure {
    /// No connection could be made (refused, reset, name not resolved).
    Unreachable,
    /// No answer came in time.
    TimedOut,
    /// The address answered with this HTTP status.
    Http { status: u16 },
    /// The transfer stopped part-way: the connection broke, or no data came in time.
    Interrupted,
    /// The HTTPS connection was answered with data that is not TLS.
    Intercepted,
    /// The TLS handshake or the certificate check failed.
    Tls,
    /// The address redirected to a site downloads may not be sent to.
    RedirectRefused,
    /// A resumed transfer's answer did not match the part asked for.
    InvalidRange,
    /// The address answered with something that is not the file (an error page).
    UnexpectedContent,
    Other,
}
impl SourceFailure {
    pub fn of(error: &crate::resources::ResourceError) -> Self {
        use crate::resources::ResourceError as E;
        match error {
            E::Unreachable(_) => Self::Unreachable,
            E::TimedOut(_) => Self::TimedOut,
            E::Http(status) => Self::Http { status: *status },
            E::Interrupted(_) => Self::Interrupted,
            E::Intercepted(_) => Self::Intercepted,
            E::Tls(_) => Self::Tls,
            E::RedirectRefused(_) => Self::RedirectRefused,
            E::InvalidRange(_) => Self::InvalidRange,
            E::UnexpectedContent(_) => Self::UnexpectedContent,
            _ => Self::Other,
        }
    }
}

/// A download that this computer could not write ([`UpdateError::Local`] and a resource task's
/// [`super::ResourceOutcome::local_failure`]): a cause the user fixes here, not by retrying another
/// address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum LocalFailure {
    /// No room is left on the disk.
    Space,
    /// The folder or file may not be written (also a read-only file system).
    Permission,
    Other,
}
impl LocalFailure {
    pub fn of(error: &std::io::Error) -> Self {
        use std::io::ErrorKind as K;
        match error.kind() {
            K::StorageFull | K::QuotaExceeded => Self::Space,
            K::PermissionDenied | K::ReadOnlyFilesystem => Self::Permission,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct UpdateOfferView {
    /// Identifies this offer for [`UpdateCommand::Update`].
    pub id: u64,
    pub version: String,
    pub current_version: String,
    pub form: InstallForm,
    pub asset_name: String,
    pub size: u64,
    /// 查看 Release.
    pub notes_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct UpdateResultView {
    pub outcome: UpdateOutcome,
    pub failure: Option<FailureKind>,
    /// With [`UpdateOutcome::Unconfirmed`]: why the check cannot say this is the latest version.
    pub unconfirmed: Option<Unconfirmed>,
    /// The channel the check used.
    pub channel: UpdateChannel,
    /// 测试 channel: one channel gave no usable manifest (`UpdateCheckFeedback.warning`).
    pub stable_candidate_failed: bool,
    pub beta_candidate_failed: bool,
    pub offer: Option<UpdateOfferView>,
}

/// The package transfer as Java's dialogs show it (`UpdateDownloadText.status`): the phase, the
/// bytes against the total, and the signature check once the bytes are in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
pub struct UpdateDownloadView {
    pub phase: UpdateDownloadPhase,
    /// No progress reported yet (`准备下载...`).
    pub started: bool,
    pub bytes: u64,
    pub total: u64,
    /// Downloaded; checking the signature.
    pub verifying: bool,
    pub error: Option<UpdateError>,
    /// With `error`, what the system itself said (the package manager's reasons), or the command
    /// that installs the prepared package by hand. Not translated.
    pub detail: Option<String>,
    /// With [`UpdateError::Sources`], why the last address failed.
    pub source_failure: Option<SourceFailure>,
    /// With [`UpdateError::Local`], what kept this computer from writing the package.
    pub local_failure: Option<LocalFailure>,
    /// Active download source, when downloading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source: Option<DownloadSourceInfo>,
    /// Recent download throughput in bytes/sec (`None` when insufficient data).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bytes_per_sec: Option<u64>,
    /// Estimated remaining time in seconds (`None` when total or speed is unknown).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub eta_secs: Option<u64>,
    /// Latest source switch notice during this download.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub switched: Option<DownloadSwitchNotice>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct UpdateView {
    /// 当前版本.
    pub current_version: String,
    pub settings: UpdateSettings,
    /// This run's automatic check: a checked option without it shows (下次启动生效).
    pub auto_check_active: bool,
    pub auto_download_active: bool,
    pub checking: bool,
    /// A check, download or installation is under way: 检查更新 and 立即更新 wait.
    pub busy: bool,
    pub origin: Option<UpdateOrigin>,
    pub result: Option<UpdateResultView>,
    pub download: UpdateDownloadView,
    /// Increases when the offer should be shown: after a manual check, or once for an automatic
    /// check or download (`origin` tells which; an automatic one does not take focus).
    pub remind: u64,
    /// The installation was handed over: the program closes (and restarts) now.
    pub installing: bool,
    /// The previous run closed to install an update, which did not happen: why (`Install` when
    /// the installer did not start). Shown once at start.
    pub handover_failed: Option<UpdateError>,
    /// With [`UpdateError::Link`], [`UpdateError::Unrecovered`] or
    /// [`UpdateError::UnrecoveredWorkFolder`]: the full path of the link or junction in the program
    /// folder where the update stopped. Not translated.
    pub handover_location: Option<String>,
}
