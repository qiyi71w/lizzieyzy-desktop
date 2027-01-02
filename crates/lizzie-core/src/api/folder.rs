//! 存放位置: where the 引擎与棋谱文件夹 is, and changing it while the program runs.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use crate::storage::disk::Attachment as FolderAttachment;
pub use crate::storage::location::{FolderPlace, FolderProblem};
pub use crate::storage::place::PlaceRefusal;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum FolderCommand {
    /// Measures the folder again: what it holds, the space left and the earlier folders.
    Measure,
    /// The system's folder chooser, titled `title`. Answers `FolderChosen`.
    Pick { title: String },
    /// What a change to `choice` would do; nothing changes. Answers [`FolderResult::Plan`].
    Plan { choice: FolderChoice },
    /// Carries out the plan the user confirmed.
    Switch { plan: u64 },
    /// Stops the change under way before the new folder is in use: the old one stays in use, and
    /// [`FolderView::outcome`] says what could not be removed or was kept in the new place. Later
    /// it does nothing.
    Cancel,
    /// 重试: looks for the unavailable folder again.
    Retry,
    /// Opens one of [`FolderView::left`].
    OpenLeft { path: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum FolderChoice {
    /// A new folder in the folder `path`.
    New { path: String },
    /// 选用已有文件夹: the folder at `path`, or in it.
    Existing { path: String },
    /// 改用默认位置.
    Default,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum FolderResult {
    Plan { plan: FolderPlanView },
    /// The change began; its progress and end arrive in [`FolderView`].
    Started,
    Refused { refusal: FolderRefusal },
}

/// What a change would do, for the user to confirm.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct FolderPlanView {
    pub id: u64,
    /// The folder's full path.
    pub path: String,
    /// It is an engines-and-games folder already, which is used as it is.
    pub existing: bool,
    /// The folder in use goes there with everything in it, and is removed where it is.
    pub moves: bool,
    /// It is the default place.
    pub default: bool,
    /// The disk it is on may be disconnected.
    pub attachment: Option<FolderAttachment>,
    /// The space it takes there: for the whole folder on another disk, or the saved games copied.
    pub needed: u64,
    pub free: Option<u64>,
    /// How many files of the saved games are copied into it.
    pub games: u64,
    /// The engine entries whose files are not in it.
    pub missing_engines: Vec<String>,
    /// The same of 精析设置, 跑谱贡献 and the HumanSL model.
    pub missing_settings: Vec<FolderSetting>,
    /// The engine configurations that name a place in the folder in use by its whole path. They
    /// are not rewritten.
    pub old_paths: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum FolderSetting {
    Analysis,
    Contribution,
    HumanSl,
}

/// Something under way that uses the folder or the engines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum FolderTask {
    Game,
    EngineMatch,
    Coach,
    Batch,
    AutoAnalysis,
    DeepAnalysis,
    Tuning,
    Strength,
    Contribution,
    Download,
    Install,
    Import,
    EngineCheck,
    FoxAi,
    WebTrial,
    BoardSync,
    SetupMode,
}

/// Why the folder's location is not changed. Nothing was.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum FolderRefusal {
    /// A portable program's folder moves with the program folder only.
    Portable,
    /// The local data folder takes no file locks.
    NoLocks { detail: String },
    /// These have to end first.
    Busy { tasks: Vec<FolderTask> },
    OtherProcess,
    /// Version 0.1.0's data is not all moved yet.
    DataMoveUnfinished,
    /// The start-up arrangement is not finished.
    ArrangementUnfinished,
    /// Content came into the folder in use, which this change would leave behind.
    NotEmpty,
    Place { refusal: PlaceRefusal, path: String },
    /// These links are among the saved games to copy.
    Links { paths: Vec<String> },
    /// These links are in the folder to move.
    LinksInside { paths: Vec<String> },
    /// The folder in use is itself a link, to `target`.
    FolderIsLink { target: String },
    /// The folder in use cannot be reached any more.
    SourceGone { path: String },
    NoSpace { needed: u64, free: u64 },
    /// Engines share a configuration, and the disk gives a file one name only.
    NoHardLinks,
    /// The plan is not the latest one, or a change is under way.
    Stale,
    Failed { detail: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct FolderView {
    pub place: FolderPlace,
    /// The folder's path; none while nobody knows it.
    pub path: Option<String>,
    /// Why it cannot be used now.
    pub problem: Option<FolderProblem>,
    /// The location record that cannot be read.
    pub record: Option<String>,
    /// Why this program cannot change the location at all ([`FolderRefusal::NoLocks`]).
    pub no_locks: Option<String>,
    /// Nothing of the user's is in it; none until it is measured.
    pub empty: Option<bool>,
    pub used: Option<u64>,
    pub free: Option<u64>,
    /// The folders used before that are still there. The program uses nothing in them.
    pub left: Vec<LeftFolderView>,
    pub task: Option<FolderTaskView>,
    /// How the latest change ended.
    pub outcome: Option<FolderOutcome>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct LeftFolderView {
    pub path: String,
    pub size: Option<u64>,
    /// It cannot be reached now.
    pub missing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum FolderPhase {
    /// Waiting for records being saved.
    Saving,
    Checking,
    /// Copying the saved games: `done` of `total` files.
    Copying,
    /// Moving the folder: `done` of `total` bytes.
    Moving,
    Cancelling,
    /// The new place is in use, and the old folder is removed: `done` of `total` files. This
    /// cannot be taken back.
    Removing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub struct FolderTaskView {
    pub phase: FolderPhase,
    pub done: u64,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct FolderOutcome {
    /// Another one for each change.
    pub id: u64,
    pub end: FolderEnd,
    /// What could not be removed: of the old folder after [`FolderEnd::Switched`], otherwise
    /// copies this change made.
    pub remaining: Vec<String>,
    /// What was left alone, in the same place: it is not known to be this change's, or was changed
    /// since. It may be the user's.
    pub kept: Vec<String>,
    /// The next start goes on.
    pub again: bool,
    /// After [`FolderEnd::Switched`]: the folder in use is not known to be the one that was moved
    /// (another disk may be in its place), so the old one, in `kept`, was not removed.
    pub unconfirmed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum FolderEnd {
    /// `left`: the folder used before, when it is still there.
    Switched { path: String, left: Option<String> },
    Cancelled,
    /// The program ended during the move, before the switch; this start took it back.
    Interrupted,
    Refused { refusal: FolderRefusal },
}
