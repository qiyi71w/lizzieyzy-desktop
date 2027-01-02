//! 存放位置: changing where the 引擎与棋谱文件夹 is while the program runs, and working without it.
//!
//! A change is planned first ([`Workbench::begin_folder_plan`]); the user confirms what it would do
//! and [`Workbench::begin_folder_switch`] begins it. The adapter then asks for its steps
//! ([`Workbench::folder_step`]): records being saved are waited for, what stands in the way is looked
//! at, this process takes the data for itself ([`ProcessLock`]), the local engines stop, and off the
//! lock ([`FolderJob`]) their processes are waited for and the new folder is made ready.
//! [`Workbench::complete_folder_switch`] writes the location record — from then on the new folder is
//! the one — and everything in memory that names the old one follows. However it ends, the engines
//! run again as they did before (after an unavailable folder, as at a start), and a change that
//! did not happen has taken back what it made.
//!
//! Where a folder with content gets a new place, it goes there whole ([`moving`]). What is then left
//! to remove takes time, and is done off the lock too ([`FolderCleanup`]): the copy of a move that
//! was taken back, before the engines run again; the old folder after the switch, while they do.
//!
//! While the folder cannot be used ([`FolderProblem`]) no local engine starts and nothing that
//! reads or writes the folder begins ([`Workbench::folder_gate`]); remote engines go on. Nothing is
//! made where the folder should be, whatever asks for it: folders in it are only made through
//! [`FolderGuard`] and [`Folder::make_dir`], which look for it at that moment.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, TryLockError, Weak};
use std::time::Duration;

use super::quick::AnalysisPurpose;
use super::selection::Selection;
use super::{OpenOrigin, SaveJob, Workbench};
use crate::api::{
    Command, CommandResult, ContributionCommand, EditCommand, FolderChoice, FolderEnd, FolderOutcome, FolderPhase,
    FolderPlanView, FolderRefusal, FolderSetting, FolderTask, FolderTaskView, FolderView, GameCommand, HumanSlCommand,
    LeftFolderView, MatchCommand, ResourceCommand, StrengthCommand, TuningCommand,
};
use crate::api::{BatchCommand, FoxCommand, ResourceOperation};
use crate::engine::command_line::{named_file, CommandFile};
use crate::engine::process::LocalEndings;
use crate::engine::runtime::InstanceId;
use crate::engine::ssh::is_external_ssh;
use crate::settings::resource_paths::{PathForm, Paths};
use crate::storage::arrangement::inside;
use crate::storage::disk;
use crate::storage::folder::ResourcesFolder;
use crate::storage::games;
use crate::storage::location::{self, Folder, FolderPlace, FolderProblem, Location};
use crate::storage::migration::{Files, SystemFiles};
use crate::storage::moving::{self, Ended, Moved, Removal, Resumed};
use crate::storage::place::{self, InUse, Surroundings};
use crate::storage::process_lock::{NotAlone, ProcessLock};
use crate::storage::same_folder;

/// Refused, or not saved: the 引擎与棋谱文件夹 cannot be used.
pub const FOLDER_UNAVAILABLE: &str = "product.folderUnavailable";
/// Refused, or not saved: the folder's location is being changed.
pub const FOLDER_SWITCHING: &str = "product.folderSwitching";

/// What the program's start found out about the folder ([`Workbench::set_folder`]).
pub struct FolderStart {
    pub location: Location,
    pub around: Surroundings,
    pub lock: ProcessLock,
    pub data_move_unfinished: bool,
    pub arrangement_unfinished: bool,
}

#[derive(Default)]
pub(super) struct FolderFlow {
    left: Vec<PathBuf>,
    unreadable: Option<String>,
    problem: Option<FolderProblem>,
    around: Surroundings,
    /// None until [`Workbench::set_folder`].
    lock: Option<ProcessLock>,
    data_move_unfinished: bool,
    arrangement_unfinished: bool,
    next: u64,
    measuring: Option<u64>,
    facts: Option<Facts>,
    plan: Option<Plan>,
    active: Option<Active>,
    outcome: Option<FolderOutcome>,
}

/// What a folder holds and the earlier ones, as last measured.
#[derive(Clone, Debug)]
struct Facts {
    folder: PathBuf,
    empty: Option<bool>,
    used: Option<u64>,
    free: Option<u64>,
    left: Vec<(PathBuf, LeftFolderView)>,
}

#[derive(Clone, Debug)]
struct Plan {
    id: u64,
    folder: PathBuf,
    existing: bool,
    /// The folder in use goes there with everything in it.
    moves: bool,
}

struct Active {
    id: u64,
    plan: Plan,
    cancel: Arc<AtomicBool>,
    view: FolderTaskView,
    /// The engines that were stopped for it, once it has its hold: from then on the old folder
    /// takes no files.
    stopped: Option<Stopped>,
    /// This process is the only one that uses the data.
    alone: bool,
    /// The new folder is in use, and the old one is being removed.
    removing: bool,
    /// The folder before could not be used.
    recovers: bool,
}

/// What closing the program means for a change under way ([`Workbench::folder_exit`]).
#[derive(Debug, PartialEq, Eq)]
pub enum FolderExit {
    /// There is none.
    Free,
    /// The folder is being moved: the user says whether to stop that.
    Ask,
    /// It stops now; the program closes after its end.
    Wait,
}

/// The local engines a change stopped.
struct Stopped {
    foreground: Option<(InstanceId, String, Selection)>,
    secondary: Option<String>,
    /// Kept or preloaded.
    others: Vec<String>,
    quick: bool,
    warm: bool,
}

/// Whether a file in the 引擎与棋谱文件夹 may be written, for the writers off the workbench lock.
#[derive(Clone, Debug)]
pub struct FolderGuard {
    folder: Folder,
    switching: bool,
}

impl FolderGuard {
    /// Whether the folder can be used at this moment.
    pub fn is_usable(&self) -> bool {
        !self.switching && self.folder.problem().is_none()
    }

    /// Makes `dir` with its missing parents, unless it is in the folder and that takes no files
    /// ([`Self::refusal`]).
    pub fn make_dir(&self, dir: &Path) -> std::io::Result<()> {
        if let Some(refusal) = self.refusal(dir) {
            return Err(std::io::Error::other(refusal));
        }
        self.folder.make_dir(dir)
    }

    /// Why `path` may not be written: it is in the folder, which is being changed or cannot be
    /// used at this moment. The second line names the folder.
    pub fn refusal(&self, path: &Path) -> Option<String> {
        if !self.folder.holds(path) {
            return None;
        }
        let key = if self.switching {
            FOLDER_SWITCHING
        } else if self.folder.problem().is_some() {
            FOLDER_UNAVAILABLE
        } else {
            return None;
        };
        Some(match self.folder.place {
            FolderPlace::Unknown => key.into(),
            _ => format!("{key}\n{}", self.folder.path.display()),
        })
    }
}

impl SaveJob {
    /// Writes the record. The error's text is for the user, or a message key with its detail.
    pub fn write(&self, guard: &FolderGuard) -> Result<(), String> {
        if let Some(refusal) = guard.refusal(&self.path) {
            return Err(refusal);
        }
        let parent = self.path.parent().filter(|_| self.create_parent);
        parent
            .map_or(Ok(()), |parent| guard.make_dir(parent))
            .and_then(|()| crate::formats::write_record_file(&self.path, &self.text))
            .map_err(|e| guard.refusal(&self.path).unwrap_or_else(|| e.to_string()))
    }
}

// ------------------------------------------------------------------------ measuring

/// [`FolderCommand::Measure`](crate::api::FolderCommand::Measure), off the workbench lock.
pub struct FolderMeasure {
    id: u64,
    folder: PathBuf,
    usable: bool,
    left: Vec<PathBuf>,
}

pub struct FolderMeasured {
    id: u64,
    facts: Facts,
}

impl FolderMeasure {
    pub fn run(self) -> FolderMeasured {
        let size = |folder: &Path| place::size(folder, &|| false).ok().flatten();
        let free = |folder: &Path| disk::free_space(place::nearest(folder).ok()?).ok();
        let facts = Facts {
            empty: self.usable.then(|| place::is_empty(&self.folder, &SystemFiles).ok()).flatten(),
            used: self.usable.then(|| if self.folder.exists() { size(&self.folder) } else { Some(0) }).flatten(),
            free: self.usable.then(|| free(&self.folder)).flatten(),
            left: self
                .left
                .into_iter()
                .filter_map(|folder| {
                    let missing = match (folder.is_dir(), folder.parent().is_some_and(Path::is_dir)) {
                        (true, _) => false,
                        // Removed: there is nothing to tell about.
                        (false, true) => return None,
                        (false, false) => true,
                    };
                    let view = LeftFolderView {
                        path: folder.to_string_lossy().into_owned(),
                        size: (!missing).then(|| size(&folder)).flatten(),
                        missing,
                    };
                    Some((folder, view))
                })
                .collect(),
            folder: self.folder,
        };
        FolderMeasured { id: self.id, facts }
    }
}

// ------------------------------------------------------------------------ planning

/// What the settings name in the folder, by who names it.
struct Named {
    engines: Vec<(String, Vec<PathBuf>)>,
    settings: Vec<(FolderSetting, Vec<PathBuf>)>,
    /// The engines' configurations, in the folder or not.
    configs: Vec<PathBuf>,
}

impl Named {
    /// The engine entries and settings with a file that is not in `folder`.
    fn missing(self, folder: &Path) -> (Vec<String>, Vec<FolderSetting>) {
        let gone = |files: &[PathBuf]| {
            files.iter().any(|file| {
                let file = folder.join(file);
                // Windows starts a program named without its extension.
                !file.exists() && !(cfg!(windows) && file.extension().is_none() && file.with_extension("exe").exists())
            })
        };
        (
            self.engines.into_iter().filter(|(_, files)| gone(files)).map(|(name, _)| name).collect(),
            self.settings.into_iter().filter(|(_, files)| gone(files)).map(|(setting, _)| setting).collect(),
        )
    }
}

/// A plan being made, off the workbench lock.
pub struct FolderPlanning {
    choice: FolderChoice,
    at: Places,
    named: Named,
}

/// The places a change is judged by.
#[derive(Clone)]
struct Places {
    data_dir: PathBuf,
    place: FolderPlace,
    /// The folder in use, unless it cannot be used.
    current: Option<PathBuf>,
    /// Where it should be when it cannot be used, as far as that is known.
    missing: Option<PathBuf>,
    default: PathBuf,
    around: Surroundings,
}

pub struct FolderPlanned(Result<(Plan, FolderPlanView), FolderRefusal>);

fn failed(e: impl std::fmt::Display) -> FolderRefusal {
    FolderRefusal::Failed { detail: e.to_string() }
}

fn texts(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().map(|path| path.to_string_lossy().into_owned()).collect()
}

fn outcome(id: u64, end: FolderEnd, ended: Ended) -> FolderOutcome {
    FolderOutcome {
        id,
        end,
        remaining: texts(&ended.remaining),
        kept: texts(&ended.kept),
        again: ended.pending.is_some(),
        unconfirmed: ended.unconfirmed,
    }
}

fn obstacle(obstacle: moving::Obstacle) -> FolderRefusal {
    match obstacle {
        moving::Obstacle::Space { needed, free } => FolderRefusal::NoSpace { needed, free },
        moving::Obstacle::HardLinks => FolderRefusal::NoHardLinks,
    }
}

impl Places {
    fn found(&self, choice: &FolderChoice, files: &dyn Files) -> Result<Plan, FolderRefusal> {
        let refused = |path: &Path| {
            let path = path.to_string_lossy().into_owned();
            move |refusal| FolderRefusal::Place { refusal, path }
        };
        let found = match choice {
            FolderChoice::New { path } => place::find(Path::new(path), false).map_err(refused(Path::new(path)))?,
            FolderChoice::Existing { path } => place::find(Path::new(path), true).map_err(refused(Path::new(path)))?,
            // Whatever is in the default folder is this program's. Without the marker it may be
            // the rest of a folder that moved away, which cannot take over from one with content.
            FolderChoice::Default => {
                let existing = !place::vacant(&self.default).map_err(refused(&self.default))?;
                if existing && location::marked(&self.default).is_err() && !self.current_is_empty(files)? {
                    let path = self.default.to_string_lossy().into_owned();
                    return Err(refused(&self.default)(place::PlaceRefusal::Taken { path }));
                }
                place::Found { existing, folder: self.default.clone() }
            }
        };
        let place::Found { folder, existing } = found;
        let plan = Plan { id: 0, moves: !existing && !self.current_is_empty(files)?, folder, existing };
        self.check(&plan, files)?;
        Ok(plan)
    }

    /// Whether a change leaves nothing behind in the folder in use; true without one.
    fn current_is_empty(&self, files: &dyn Files) -> Result<bool, FolderRefusal> {
        self.current.as_deref().map_or(Ok(true), |current| place::is_empty(current, files).map_err(failed))
    }

    /// The folder in use, which has to be there still: its disk may have gone since.
    fn source(&self) -> Result<(), FolderRefusal> {
        let gone = |current: &&PathBuf| location::problem(self.place, current).is_some();
        match self.current.as_ref().filter(gone) {
            Some(current) => Err(FolderRefusal::SourceGone { path: current.to_string_lossy().into_owned() }),
            None => Ok(()),
        }
    }

    /// The `error` at `path`, unless the folder in use went.
    fn failed(&self, path: &Path, error: std::io::Error) -> FolderRefusal {
        self.source().err().unwrap_or_else(|| failed(format_args!("{}: {error}", path.display())))
    }

    /// What a move of the folder in use to `to` takes, and everything in it.
    fn move_costs(&self, to: &Path, files: &dyn Files) -> Result<(moving::Survey, moving::Costs), FolderRefusal> {
        let current = self.current.as_deref().ok_or(FolderRefusal::Stale)?;
        if current.symlink_metadata().map_err(failed)?.is_symlink() {
            let target = std::fs::canonicalize(current).map_err(failed)?;
            let target = crate::engine::tuning::display_path(&target.to_string_lossy());
            return Err(FolderRefusal::FolderIsLink { target });
        }
        let survey = moving::survey(current, files).map_err(failed)?;
        if !survey.links.is_empty() {
            return Err(FolderRefusal::LinksInside { paths: texts(&survey.links) });
        }
        let costs = moving::costs(current, to, &survey, files).map_err(failed)?.map_err(obstacle)?;
        Ok((survey, costs))
    }

    /// The folder in use, unless it is `folder` by way of a link.
    fn other_than(&self, folder: &Path) -> Option<&Path> {
        self.current.as_deref().filter(|current| !same_place(current, folder))
    }

    /// The number of saved games in the folder in use, and the space their copies in `into` take.
    fn game_costs(&self, into: &Path, files: &dyn Files) -> Result<(u64, moving::Costs), FolderRefusal> {
        let free = files.free_space(place::nearest(into).map_err(failed)?).ok();
        let Some(current) = self.other_than(into) else { return Ok((0, moving::Costs { needed: 0, free })) };
        let (from, into) = (ResourcesFolder::new(current).games(), ResourcesFolder::new(into).games());
        let (games, needed) = games::measure(&from, &into, files).map_err(failed)?;
        match free {
            Some(free) if free < needed => Err(FolderRefusal::NoSpace { needed, free }),
            _ => Ok((games, moving::Costs { needed, free })),
        }
    }

    /// What keeps the folder of `plan` from taking the current one's place.
    fn check(&self, plan: &Plan, files: &dyn Files) -> Result<(), FolderRefusal> {
        let folder = plan.folder.as_path();
        let in_use = self.current.as_deref().map(|folder| InUse { folder, usable: true });
        let in_use = in_use.or(self.missing.as_deref().map(|folder| InUse { folder, usable: false }));
        if let Some(refusal) = place::refusal(folder, in_use, &self.default, &self.around) {
            return Err(FolderRefusal::Place { refusal, path: folder.to_string_lossy().into_owned() });
        }
        if !plan.existing {
            return if plan.moves || self.current_is_empty(files)? { Ok(()) } else { Err(FolderRefusal::NotEmpty) };
        }
        let Some(current) = self.other_than(folder) else { return Ok(()) };
        let (from, into) = (ResourcesFolder::new(current).games(), ResourcesFolder::new(folder).games());
        let links = games::links(&from, &into, files).map_err(failed)?;
        if !links.is_empty() {
            return Err(FolderRefusal::Links { paths: texts(&links) });
        }
        Ok(())
    }
}

impl FolderPlanning {
    pub fn run(self) -> FolderPlanned {
        self.run_with(&SystemFiles)
    }

    pub fn run_with(self, files: &dyn Files) -> FolderPlanned {
        FolderPlanned(self.at.found(&self.choice, files).and_then(|found| {
            let mut old_paths = Vec::new();
            let (games, costs) = if found.moves {
                let (survey, costs) = self.at.move_costs(&found.folder, files)?;
                if let Some(current) = &self.at.current {
                    old_paths = texts(&survey.old_paths(current, &self.named.configs));
                }
                (0, costs)
            } else {
                self.at.game_costs(&found.folder, files)?
            };
            // A new folder has none of them, and neither had the old one.
            let (missing_engines, missing_settings) =
                if found.existing || self.at.current.is_none() { self.named.missing(&found.folder) } else { Default::default() };
            let disk = place::nearest(&found.folder).map_err(failed)?;
            let view = FolderPlanView {
                id: 0,
                path: found.folder.to_string_lossy().into_owned(),
                existing: found.existing,
                moves: found.moves,
                default: is_default(&found.folder, &self.at.default),
                attachment: disk::attachment(disk),
                needed: costs.needed,
                free: costs.free,
                games,
                missing_engines,
                missing_settings,
                old_paths,
            };
            Ok((found, view))
        }))
    }
}

fn same_place(a: &Path, b: &Path) -> bool {
    a == b || same_folder(a, b).unwrap_or(false)
}

/// Whether `folder` is the default place. What a link there points to is a place of its own.
fn is_default(folder: &Path, default: &Path) -> bool {
    same_place(folder, default) && !place::is_target(folder, default)
}

// ------------------------------------------------------------------------ switching

/// What the adapter does next for a change under way.
pub enum FolderStep {
    /// Records are being saved: ask again shortly.
    Wait,
    Run(Box<FolderJob>),
    /// It ended.
    Ended,
}

/// Making the new folder ready, off the workbench lock.
pub struct FolderJob {
    pub id: u64,
    plan: Plan,
    at: Places,
    cancel: Arc<AtomicBool>,
    endings: Endings,
}

/// What was told to end and may still run in the old folder.
struct Endings {
    engines: LocalEndings,
    /// The look at the installed engines, which runs their programs.
    inspection: Weak<AtomicBool>,
    /// Held while 棋力评估's policy engine is prepared.
    strength: Arc<Mutex<()>>,
}

impl Endings {
    /// Waits until all of it is over; false when `cancel` came first. An engine has a few seconds
    /// to quit before it is killed.
    fn wait(&self, cancel: &AtomicBool) -> bool {
        loop {
            if cancel.load(Ordering::Acquire) {
                return false;
            }
            if self.engines.is_over()
                && self.inspection.strong_count() == 0
                && !matches!(self.strength.try_lock(), Err(TryLockError::WouldBlock))
            {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The new folder, ready for [`Workbench::complete_folder_switch`].
#[derive(Default)]
pub struct FolderReady {
    /// Where the games of the old folder are in it.
    places: HashMap<PathBuf, PathBuf>,
    made: Vec<place::Made>,
    /// The folder in use, brought there.
    moved: Option<Moved>,
    /// The earlier folders, when an earlier move had to be ended first.
    left: Option<Vec<PathBuf>>,
}

/// Why it did not get ready, and what of it is still there.
pub struct FolderStopped {
    end: FolderEnd,
    ended: Ended,
    left: Option<Vec<PathBuf>>,
}

impl FolderStopped {
    fn new(end: FolderEnd) -> FolderStopped {
        FolderStopped { end, ended: Ended::default(), left: None }
    }

    fn refused(refusal: FolderRefusal) -> FolderStopped {
        FolderStopped::new(FolderEnd::Refused { refusal })
    }
}

impl FolderJob {
    /// First waits for the processes that were stopped: on Windows a folder with a running program
    /// cannot be moved or removed. `progress` is told the games copied and their number, or the
    /// bytes of a move.
    pub fn run(self, files: &dyn Files, progress: &mut dyn FnMut(u64, u64)) -> Result<FolderReady, FolderStopped> {
        if !self.endings.wait(&self.cancel) {
            return Err(FolderStopped::new(FolderEnd::Cancelled));
        }
        self.at.source().map_err(FolderStopped::refused)?;
        let found = location::read(&self.at.data_dir, self.at.place);
        let settled = (found.moving.is_some())
            .then(|| moving::settle(&self.at.data_dir, &found, files))
            .transpose()
            .map_err(|e| FolderStopped::refused(failed(e)))?;
        let left = settled.clone().unwrap_or(found.left);
        let moves = self.plan.moves;
        let result = if moves { self.bring(left, files, progress) } else { self.prepare(files, progress) };
        match result {
            Ok(ready) => Ok(FolderReady { left: settled, ..ready }),
            // One that could not be taken back is an earlier folder until the next start.
            Err(stopped) if moves => {
                Err(FolderStopped { left: Some(location::read(&self.at.data_dir, self.at.place).left), ..stopped })
            }
            Err(stopped) => Err(FolderStopped { left: settled, ..stopped }),
        }
    }

    /// Moves the folder in use to the new place.
    fn bring(&self, left: Vec<PathBuf>, files: &dyn Files, progress: &mut dyn FnMut(u64, u64)) -> Result<FolderReady, FolderStopped> {
        let (at, to) = (&self.at, &self.plan.folder);
        let (survey, _) = at
            .check(&self.plan, files)
            .and_then(|()| if place::vacant(to).unwrap_or(false) { Ok(()) } else { Err(FolderRefusal::Stale) })
            .and_then(|()| at.move_costs(to, files))
            .map_err(FolderStopped::refused)?;
        let current = at.current.as_deref().ok_or_else(|| FolderStopped::refused(FolderRefusal::Stale))?;
        let record = moving::Record {
            local_data: at.data_dir.clone(),
            named: (at.place == FolderPlace::Chosen).then(|| current.to_path_buf()),
            left,
        };
        let moved = moving::begin(current, to, &survey, record, files, &mut |done, total| {
            progress(done, total);
            !self.cancel.load(Ordering::Acquire)
        });
        match moved {
            Ok(moved) => Ok(FolderReady { moved: Some(moved), ..FolderReady::default() }),
            Err((end, ended)) => {
                let end = match end {
                    moving::End::Cancelled => FolderEnd::Cancelled,
                    moving::End::Refused(what) => FolderEnd::Refused { refusal: obstacle(what) },
                    moving::End::Failed { path, error } => FolderEnd::Refused { refusal: at.failed(&path, error) },
                };
                Err(FolderStopped { ended, ..FolderStopped::new(end) })
            }
        }
    }

    /// Makes a new folder, or takes the saved games to an existing one.
    fn prepare(&self, files: &dyn Files, progress: &mut dyn FnMut(u64, u64)) -> Result<FolderReady, FolderStopped> {
        let refused = FolderStopped::refused;
        let Plan { folder, existing, .. } = &self.plan;
        self.at.check(&self.plan, files).map_err(refused)?;
        self.at.game_costs(folder, files).map_err(refused)?;
        let same = if *existing {
            same_place(folder, &self.at.default) || location::marked(folder).is_ok()
        } else {
            place::vacant(folder).unwrap_or(false)
        };
        if !same {
            return Err(refused(FolderRefusal::Stale));
        }
        let current = self.at.other_than(folder);
        let mut made = place::make(folder, current.filter(|_| !existing), files)
            .map_err(|(made, e)| FolderStopped { ended: place::unmake(&made, files), ..refused(failed(e)) })?;
        let mut places = HashMap::new();
        if let Some(current) = current.filter(|_| *existing) {
            let (from, into) = (ResourcesFolder::new(current).games(), ResourcesFolder::new(folder).games());
            let copied = games::copy(&from, &into, files, &mut |done, total| {
                progress(done, total);
                !self.cancel.load(Ordering::Acquire)
            });
            match copied {
                Ok(copied) => {
                    places = copied.places;
                    made.extend(copied.made);
                }
                Err((end, ended)) => {
                    let ended = ended.and(place::unmake(&made, files));
                    let end = match end {
                        games::CopyEnd::Cancelled => FolderEnd::Cancelled,
                        games::CopyEnd::Failed { path, error } => {
                            FolderEnd::Refused { refusal: self.at.failed(&path, error) }
                        }
                    };
                    return Err(FolderStopped { ended, ..FolderStopped::new(end) });
                }
            }
        }
        // What was copied of a folder that went meanwhile is not known to be all of it.
        if let Err(refusal) = self.at.source() {
            return Err(FolderStopped { ended: place::unmake(&made, files), ..refused(refusal) });
        }
        Ok(FolderReady { places, made, ..FolderReady::default() })
    }
}

/// What a change leaves to remove, off the workbench lock; then
/// [`Workbench::complete_folder_cleanup`].
pub struct FolderCleanup {
    id: u64,
    cancel: Arc<AtomicBool>,
    what: Leftover,
}

enum Leftover {
    /// The old folder, which held nothing.
    Empty(PathBuf),
    /// What was moved, in the old folder. Whether the settings say what the new place changed.
    Old(Removal, bool),
    /// The new place, of a move that ended so.
    New(Box<Moved>, FolderEnd),
}

/// How that went.
pub struct FolderCleaned {
    id: u64,
    /// How the change ends; none when it did already.
    end: Option<FolderEnd>,
    ended: Ended,
    left: Option<Vec<PathBuf>>,
}

impl FolderCleanup {
    /// `progress` is told the files looked at in the old folder and their number.
    pub fn run(self, files: &dyn Files, progress: &mut dyn FnMut(u64, u64)) -> FolderCleaned {
        let id = self.id;
        match self.what {
            Leftover::Empty(folder) => {
                place::clear_empty(&folder, files);
                FolderCleaned { id, end: None, ended: Default::default(), left: None }
            }
            Leftover::Old(removal, settled) => {
                let path = removal.to().to_string_lossy().into_owned();
                let (ended, left) = removal.run(settled, files, &mut |done, total| {
                    progress(done, total);
                    !self.cancel.load(Ordering::Acquire)
                });
                FolderCleaned { id, end: Some(FolderEnd::Switched { path, left: None }), ended, left: Some(left) }
            }
            Leftover::New(moved, end) => {
                let ended = moved.undo(files);
                let left = Some(moved.left(&ended));
                FolderCleaned { id, end: Some(end), ended, left }
            }
        }
    }
}

/// [`FolderCommand::Retry`](crate::api::FolderCommand::Retry), off the workbench lock.
pub struct FolderRetry {
    data_dir: PathBuf,
    place: FolderPlace,
}

pub struct FolderRetried(Location, Option<FolderProblem>);

impl FolderRetry {
    pub fn run(self) -> FolderRetried {
        let location = location::read(&self.data_dir, self.place);
        let problem = location.problem();
        FolderRetried(location, problem)
    }
}

impl Workbench {
    /// What the program's start found; before any engine starts.
    pub fn set_folder(&mut self, start: FolderStart) {
        let problem = start.location.problem();
        self.folder.left = start.location.left;
        self.folder.unreadable = start.location.unreadable;
        self.folder.around = start.around;
        self.folder.lock = Some(start.lock);
        self.folder.data_move_unfinished = start.data_move_unfinished;
        self.folder.arrangement_unfinished = start.arrangement_unfinished;
        self.folder_problem(problem);
    }

    /// Tells the user how this start found a move that was not finished ([`moving::resume`]).
    pub fn report_folder_move(&mut self, resumed: Resumed) {
        let (end, ended) = match resumed {
            Resumed::Undone(ended) => (FolderEnd::Interrupted, ended),
            Resumed::Done(ended) => {
                let path = self.storage.resources_dir.to_string_lossy().into_owned();
                (FolderEnd::Switched { path, left: None }, ended)
            }
        };
        self.folder.next += 1;
        self.folder.outcome = Some(outcome(self.folder.next, end, ended));
    }

    fn folder_problem(&mut self, problem: Option<FolderProblem>) {
        self.engines.set_local_off(problem.as_ref().map(|_| FOLDER_UNAVAILABLE));
        self.folder.problem = problem;
    }

    /// Looks whether the folder the location record names is still there.
    fn folder_check(&mut self) {
        if self.folder.problem.is_none() {
            let problem = location::problem(self.storage.folder_place, &self.storage.resources_dir);
            if problem.is_some() {
                self.folder_problem(problem);
            }
        }
    }

    pub fn folder_guard(&self) -> FolderGuard {
        FolderGuard { folder: self.storage.folder(), switching: self.folder_moving() }
    }

    /// A save ended with `detail`: one the folder's absence stopped tells that it is gone.
    pub(super) fn folder_save_failed(&mut self, detail: &str) {
        if folder_stopped(detail) {
            self.folder_check();
        }
    }

    /// A change has begun: what it waited for is over, and the folder in use takes no files.
    fn folder_moving(&self) -> bool {
        self.folder.active.as_ref().is_some_and(|active| active.stopped.is_some())
    }

    /// The folder is there and stays where it is.
    pub(super) fn folder_usable(&self) -> bool {
        self.folder.problem.is_none() && !self.folder_moving()
    }

    /// Refuses what needs the folder while it cannot be used, and while its location changes also
    /// what would take an engine or begin another task. Everything else goes on.
    pub(super) fn folder_gate(&mut self, command: &Command) -> Option<CommandResult> {
        let refused = |key: &str| Some(CommandResult::Refused { message_key: key.into() });
        if self.folder.active.as_ref().is_some_and(|active| !active.removing) {
            return (self.uses_folder(command) || begins_task(command)).then(|| refused(FOLDER_SWITCHING)).flatten();
        }
        if self.folder.problem.is_none() && self.storage.folder_place != FolderPlace::Chosen || !self.uses_folder(command) {
            return None;
        }
        self.folder_check();
        self.folder.problem.as_ref().and_then(|_| refused(FOLDER_UNAVAILABLE))
    }

    /// Whether `command` starts a local engine, or reads or writes the folder.
    fn uses_folder(&self, command: &Command) -> bool {
        let engines = &self.config.engine.engines;
        let local_at = |index: &u32| engines.get(*index as usize).is_some_and(|p| !p.is_remote_managed());
        let local = |id: &str| engines.iter().any(|p| p.id == id && !p.is_remote_managed());
        match command {
            Command::SwitchEngine { index } | Command::SwitchSecondaryEngine { index } => local_at(index),
            Command::RestartEngine => self
                .engines
                .foreground()
                .and_then(|id| self.engines.profile_of(id))
                .or(self.engines.foreground_failure())
                .is_some_and(|p| !p.is_remote_managed()),
            Command::RestartSecondaryEngine => self
                .engines
                .secondary()
                .and_then(|id| self.engines.profile_of(id))
                .is_some_and(|p| !p.is_remote_managed()),
            Command::StartFlashAnalysis { .. }
            | Command::RedoFlashAnalysis
            | Command::StartWholeGameAnalysis { .. }
            | Command::Batch { op: BatchCommand::StartFlash { .. } } => self.analysis_runs_here(AnalysisPurpose::Manual),
            Command::Game { op: GameCommand::Start { engine: Some(id), .. } } => local(id),
            Command::Match { op: MatchCommand::Start { first_engine, second_engine, .. } } => {
                local(first_engine) || local(second_engine)
            }
            Command::Resource { op } => !matches!(
                op,
                ResourceCommand::Inspect { .. }
                    | ResourceCommand::CancelTask { .. }
                    | ResourceCommand::RefreshRemoteWeights
                    | ResourceCommand::OpenWeightSource { .. }
                    | ResourceCommand::SetNetworkProxy { .. }
                    | ResourceCommand::SetDownloadSource { .. }
                    | ResourceCommand::StartDownloadSpeedTest { .. }
                    | ResourceCommand::CancelDownloadSpeedTest { .. }
            ),
            Command::Tuning { op } => matches!(op, TuningCommand::StartBenchmark { .. }),
            Command::OpenGamesFolder
            | Command::GenerateAnalysisCommand { .. }
            | Command::Contribution { op: ContributionCommand::Start }
            | Command::HumanSl { op: HumanSlCommand::Start { .. } }
            | Command::Strength { op: StrengthCommand::ImportModel { .. } | StrengthCommand::RunHumanSl { .. } }
            | Command::PreviewJavaImport { .. }
            | Command::PreviewJavaEngines { .. }
            | Command::RepairJavaEngines { .. }
            | Command::PlanJavaEngines { .. }
            | Command::PlanJavaImportFiles { .. }
            | Command::AppendJavaEngines { .. }
            | Command::ApplyJavaImport { .. } => true,
            _ => false,
        }
    }

    /// Whether an analysis for `purpose` would start a process on this computer.
    pub(super) fn analysis_runs_here(&self, purpose: AnalysisPurpose) -> bool {
        self.analysis_ssh().is_none()
            && !is_external_ssh(&self.config.analysis_engine.command)
            && (self.engines.foreground().is_none() || self.analysis_borrow(purpose).is_none())
    }

    // -------------------------------------------------------------------- view

    pub(super) fn folder_view(&self) -> FolderView {
        let flow = &self.folder;
        let folder = &self.storage.resources_dir;
        let facts = flow.facts.as_ref();
        let current = facts.filter(|facts| facts.folder == *folder && flow.problem.is_none());
        let known = self.storage.folder_place != FolderPlace::Unknown;
        FolderView {
            place: self.storage.folder_place,
            path: known.then(|| folder.to_string_lossy().into_owned()),
            problem: match &flow.problem {
                Some(FolderProblem::Record { .. }) => {
                    Some(FolderProblem::Record { detail: flow.unreadable.clone().unwrap_or_default() })
                }
                problem => problem.clone(),
            },
            record: (!known).then(|| location::record_file(&self.storage.data_dir).to_string_lossy().into_owned()),
            no_locks: flow.lock.as_ref().and_then(|lock| lock.unsupported()).map(str::to_owned),
            empty: current.and_then(|facts| facts.empty),
            used: current.and_then(|facts| facts.used),
            free: current.and_then(|facts| facts.free),
            left: flow
                .left
                .iter()
                .filter_map(|left| facts?.left.iter().find(|(path, _)| path == left).map(|(_, view)| view.clone()))
                .collect(),
            task: flow.active.as_ref().map(|active| active.view),
            outcome: flow.outcome.clone(),
        }
    }

    /// The path of one of the earlier folders, when `path` names one.
    pub fn left_folder(&self, path: &str) -> Option<PathBuf> {
        self.folder.left.iter().find(|left| left.to_string_lossy() == path).cloned()
    }

    pub fn begin_folder_measure(&mut self) -> Option<FolderMeasure> {
        if self.folder.active.is_some() || self.folder.measuring.is_some() {
            return None;
        }
        self.folder_check();
        self.folder.next += 1;
        self.folder.measuring = Some(self.folder.next);
        Some(FolderMeasure {
            id: self.folder.next,
            folder: self.storage.resources_dir.clone(),
            usable: self.folder.problem.is_none(),
            left: self.folder.left.clone(),
        })
    }

    pub fn complete_folder_measure(&mut self, measured: FolderMeasured) -> bool {
        if self.folder.measuring != Some(measured.id) {
            return false;
        }
        self.folder.measuring = None;
        self.folder.facts = Some(measured.facts);
        true
    }

    // -------------------------------------------------------------------- planning

    pub fn begin_folder_plan(&mut self, choice: FolderChoice) -> Result<FolderPlanning, FolderRefusal> {
        if self.folder.active.is_some() {
            return Err(FolderRefusal::Stale);
        }
        self.folder_check();
        self.folder_obstacle()?;
        Ok(FolderPlanning { choice, at: self.folder_places(), named: self.folder_named() })
    }

    /// Keeps the plan for the user to confirm; the latest one replaces any other.
    pub fn complete_folder_plan(&mut self, planned: FolderPlanned) -> Result<FolderPlanView, FolderRefusal> {
        let (mut plan, mut view) = planned.0?;
        self.folder.next += 1;
        plan.id = self.folder.next;
        view.id = plan.id;
        self.folder.plan = Some(plan);
        Ok(view)
    }

    fn folder_places(&self) -> Places {
        let usable = self.folder.problem.is_none();
        let known = self.storage.folder_place != FolderPlace::Unknown;
        Places {
            data_dir: self.storage.data_dir.clone(),
            place: self.storage.folder_place,
            current: usable.then(|| self.storage.resources_dir.clone()),
            missing: (!usable && known).then(|| self.storage.resources_dir.clone()),
            default: self.storage.default_resources(),
            around: self.folder.around.clone(),
        }
    }

    fn folder_named(&self) -> Named {
        let paths = Paths::new(&self.storage.resources_dir, PathForm::Stored);
        let config = &self.config;
        let engines = config.engine.engines.iter().filter(|p| !p.is_remote_managed());
        let local = |command: &str| if is_external_ssh(command) { Vec::new() } else { paths.named(command) };
        let analysis = &config.analysis_engine;
        let contribution = &config.contribution;
        let mut own = paths.named(&contribution.engine_path);
        own.extend(paths.named(&contribution.config_path));
        if !contribution.remote {
            own.extend(local(&contribution.command));
        }
        let mut analysed = if analysis.use_ssh { Vec::new() } else { local(&analysis.command) };
        if !analysis.command_customized {
            // The command is made again from an engine entry, and its configuration with it.
            let generated = crate::resources::ResourceStore::new("").analysis_config();
            analysed.retain(|file| *file != generated);
        }
        let settings = vec![
            (FolderSetting::Analysis, analysed),
            (FolderSetting::Contribution, own),
            (FolderSetting::HumanSl, config.human_sl.model_path.as_deref().and_then(|model| paths.inside(model)).into_iter().collect()),
        ];
        let config = |command: &str| named_file(command, CommandFile::Config).map(|file| self.storage.resources_dir.join(file.path));
        let others = [(&analysis.command, analysis.use_ssh), (&contribution.command, contribution.remote)];
        let others = others.into_iter().filter(|(command, remote)| !remote && !is_external_ssh(command)).map(|(command, _)| command);
        let configs = engines.clone().map(|p| &p.command).chain(others).filter_map(|command| config(command)).collect();
        Named {
            engines: engines.map(|p| (p.name.clone(), paths.named(&p.command))).collect(),
            settings,
            configs,
        }
    }

    /// What keeps the location from being changed now, apart from the place itself.
    fn folder_obstacle(&self) -> Result<(), FolderRefusal> {
        if self.storage.folder_place == FolderPlace::Portable {
            return Err(FolderRefusal::Portable);
        }
        if let Some(detail) = self.folder.lock.as_ref().and_then(|lock| lock.unsupported()) {
            return Err(FolderRefusal::NoLocks { detail: detail.into() });
        }
        if self.folder.data_move_unfinished {
            return Err(FolderRefusal::DataMoveUnfinished);
        }
        if self.folder.arrangement_unfinished {
            return Err(FolderRefusal::ArrangementUnfinished);
        }
        let tasks = self.folder_tasks();
        if !tasks.is_empty() {
            return Err(FolderRefusal::Busy { tasks });
        }
        Ok(())
    }

    fn folder_tasks(&self) -> Vec<FolderTask> {
        let resource = match self.resource_operation() {
            None | Some((ResourceOperation::Inspect, _)) => None,
            Some((ResourceOperation::Download, "installing")) => Some(FolderTask::Install),
            Some((ResourceOperation::Download, _)) => Some(FolderTask::Download),
            Some((ResourceOperation::Verify | ResourceOperation::ChooseLocalEngine, _)) => Some(FolderTask::EngineCheck),
            Some((
                ResourceOperation::ImportPackage | ResourceOperation::ImportWeight | ResourceOperation::ImportHumanSlModel,
                _,
            )) => Some(FolderTask::Import),
            Some(_) => Some(FolderTask::Install),
        };
        [
            (self.game_active() && !self.human_sl_active(), FolderTask::Game),
            (self.match_active(), FolderTask::EngineMatch),
            (self.coach_starting(), FolderTask::Coach),
            (self.batch_engaged(), FolderTask::Batch),
            (self.auto_analysis_active() && !self.auto_analysis_batch(), FolderTask::AutoAnalysis),
            (self.flash_active() || self.flash_releasing() || self.whole_game_active(), FolderTask::DeepAnalysis),
            (self.benchmark_running(), FolderTask::Tuning),
            (self.strength_manual_running(), FolderTask::Strength),
            (self.contribution_session_exists(), FolderTask::Contribution),
            (self.java_copy.is_some(), FolderTask::Import),
            (self.fox_owns_board() || self.fox_holds_engine(), FolderTask::FoxAi),
            (self.web_trial_active(), FolderTask::WebTrial),
            (self.readboard.gma.reserved(), FolderTask::BoardSync),
            (self.setup_mode(), FolderTask::SetupMode),
        ]
        .into_iter()
        .filter_map(|(running, task)| running.then_some(task))
        .chain(resource)
        .collect()
    }

    // -------------------------------------------------------------------- switching

    /// Begins the change the user confirmed. Its steps follow ([`Self::folder_step`]) under the
    /// returned number.
    pub fn begin_folder_switch(&mut self, plan: u64) -> Result<u64, FolderRefusal> {
        if self.folder.active.is_some() {
            return Err(FolderRefusal::Stale);
        }
        let plan = self.folder.plan.take_if(|p| p.id == plan).ok_or(FolderRefusal::Stale)?;
        self.folder_obstacle()?;
        self.folder.next += 1;
        self.folder.outcome = None;
        self.folder.active = Some(Active {
            id: self.folder.next,
            plan,
            cancel: Arc::new(AtomicBool::new(false)),
            view: FolderTaskView { phase: FolderPhase::Saving, done: 0, total: 0 },
            stopped: None,
            alone: false,
            removing: false,
            recovers: false,
        });
        Ok(self.folder.next)
    }

    /// The next step of the change `id`.
    pub fn folder_step(&mut self, id: u64) -> FolderStep {
        let Some(active) = self.folder.active.as_ref().filter(|active| active.id == id) else {
            return FolderStep::Ended;
        };
        if active.cancel.load(Ordering::Acquire) {
            self.folder_ended(FolderEnd::Cancelled, Ended::default());
            return FolderStep::Ended;
        }
        if self.has_pending_saves() {
            return FolderStep::Wait;
        }
        // The saves may have taken a while: what runs now counts.
        let hold = self.folder_obstacle().and_then(|()| match self.folder.lock.as_mut().map(ProcessLock::alone) {
            None | Some(Ok(())) => Ok(()),
            Some(Err(NotAlone::OtherProcess)) => Err(FolderRefusal::OtherProcess),
            Some(Err(NotAlone::Unsupported(detail))) => Err(FolderRefusal::NoLocks { detail }),
        });
        if let Err(refusal) = hold {
            self.folder_ended(FolderEnd::Refused { refusal }, Ended::default());
            return FolderStep::Ended;
        }
        let inspection = self.cancel_inspection();
        let stopped = self.stop_local_engines();
        self.engines.set_local_off(Some(FOLDER_SWITCHING));
        let endings = Endings { engines: self.engines.local_endings(), inspection, strength: self.strength_preparing() };
        let (at, recovers) = (self.folder_places(), self.folder.problem.is_some());
        let active = self.folder.active.as_mut().expect("the change under way");
        active.stopped = Some(stopped);
        active.alone = true;
        active.recovers = recovers;
        active.view.phase = FolderPhase::Checking;
        FolderStep::Run(Box::new(FolderJob { id, plan: active.plan.clone(), at, cancel: active.cancel.clone(), endings }))
    }

    pub fn folder_progress(&mut self, id: u64, done: u64, total: u64) -> bool {
        let Some(active) = self.folder.active.as_mut().filter(|active| active.id == id) else { return false };
        if active.view.phase != FolderPhase::Cancelling && !active.removing {
            active.view.phase = if active.plan.moves { FolderPhase::Moving } else { FolderPhase::Copying };
        }
        (active.view.done, active.view.total) = (done, total);
        true
    }

    /// Stops the change under way; true when there is one that can be taken back.
    pub fn cancel_folder_switch(&mut self) -> bool {
        let Some(active) = self.folder.active.as_mut().filter(|active| !active.removing) else { return false };
        active.cancel.store(true, Ordering::Release);
        active.view.phase = FolderPhase::Cancelling;
        true
    }

    /// The program is to close. A change under way is taken back first, after the user agreed when
    /// it is a move; once the new folder is in use only the removal of the old one stops, and the
    /// next start goes on with it.
    pub fn folder_exit(&mut self, agreed: bool) -> FolderExit {
        let Some(active) = &self.folder.active else { return FolderExit::Free };
        if active.plan.moves && !active.removing && !agreed && !active.cancel.load(Ordering::Acquire) {
            return FolderExit::Ask;
        }
        active.cancel.store(true, Ordering::Release);
        self.cancel_folder_switch();
        FolderExit::Wait
    }

    /// Ends the change `id`: with the new folder ready, the location record names it from now on,
    /// unless the change was stopped meanwhile or the record cannot be written.
    pub fn complete_folder_switch(
        &mut self,
        id: u64,
        ready: Result<FolderReady, FolderStopped>,
        files: &dyn Files,
    ) -> Option<FolderCleanup> {
        let active = self.folder.active.as_ref().filter(|active| active.id == id)?;
        let (plan, cancel) = (active.plan.clone(), active.cancel.clone());
        let cancelled = cancel.load(Ordering::Acquire);
        let mut ready = match ready {
            Ok(ready) => ready,
            Err(FolderStopped { end, ended, left }) => {
                self.folder.left = left.unwrap_or(std::mem::take(&mut self.folder.left));
                self.folder_ended(end, ended);
                return None;
            }
        };
        self.folder.left = ready.left.take().unwrap_or(std::mem::take(&mut self.folder.left));
        let usable = self.folder.problem.is_none();
        let old = self.storage.resources_dir.clone();
        let known = self.storage.folder_place != FolderPlace::Unknown;
        let switched = if cancelled { Err(FolderEnd::Cancelled) } else { self.adopt_folder(&plan, &mut ready, files) };
        let path = plan.folder.to_string_lossy().into_owned();
        match (switched, ready.moved) {
            (Err(end), Some(moved)) => {
                let active = self.folder.active.as_mut()?;
                active.view.phase = FolderPhase::Cancelling;
                Some(FolderCleanup { id, cancel, what: Leftover::New(Box::new(moved), end) })
            }
            (Err(end), None) => {
                self.folder_ended(end, place::unmake(&ready.made, files));
                None
            }
            (Ok(Some((removal, settled))), _) => {
                let active = self.folder.active.as_mut()?;
                active.removing = true;
                active.view = FolderTaskView { phase: FolderPhase::Removing, done: 0, total: 0 };
                let stopped = active.stopped.take();
                self.folder_engines_back(stopped, false);
                Some(FolderCleanup { id, cancel, what: Leftover::Old(removal, settled) })
            }
            (Ok(None), Some(_)) => {
                self.folder_ended(FolderEnd::Switched { path, left: None }, Ended::default());
                None
            }
            (Ok(None), None) => {
                let emptied = usable && !plan.existing;
                let left = (known && !emptied && !same_place(&old, &plan.folder)).then(|| old.to_string_lossy().into_owned());
                self.folder_ended(FolderEnd::Switched { path, left }, Ended::default());
                emptied.then(|| FolderCleanup { id, cancel, what: Leftover::Empty(old) })
            }
        }
    }

    /// What a change left to remove is gone, or stays: the change ends, unless it did already.
    pub fn complete_folder_cleanup(&mut self, cleaned: FolderCleaned) {
        let Some(end) = cleaned.end.filter(|_| self.folder.active.as_ref().is_some_and(|active| active.id == cleaned.id)) else {
            return;
        };
        self.folder.left = cleaned.left.unwrap_or_default();
        self.folder_ended(end, cleaned.ended);
    }

    /// The change under way is over: the other processes may start again, and so do the engines.
    fn folder_ended(&mut self, end: FolderEnd, ended: Ended) {
        let Some(active) = self.folder.active.take() else { return };
        if let Some(lock) = self.folder.lock.as_mut().filter(|_| active.alone) {
            lock.share();
        }
        let switched = matches!(end, FolderEnd::Switched { .. });
        self.folder.outcome = Some(outcome(active.id, end, ended));
        self.folder.facts = self.folder.facts.take().filter(|_| !switched);
        self.folder.measuring = None;
        if !switched {
            // Its disk may be what ended it.
            self.folder_check();
        }
        self.folder_engines_back(active.stopped, switched && active.recovers);
    }

    /// The engines `stopped` for a change run again, after an unavailable folder (`recovers`) those
    /// of a start too.
    fn folder_engines_back(&mut self, stopped: Option<Stopped>, recovers: bool) {
        self.engines.set_local_off(self.folder.problem.as_ref().map(|_| FOLDER_UNAVAILABLE));
        if let Some(stopped) = stopped {
            self.start_stopped_engines(stopped);
            if recovers {
                self.start_engines_here();
            }
        }
    }

    /// Writes the location record for `plan` and makes everything in memory follow. On an error
    /// nothing changed. What a move has to remove then, and whether the settings are saved as the
    /// new place changed them.
    fn adopt_folder(
        &mut self,
        plan: &Plan,
        ready: &mut FolderReady,
        files: &dyn Files,
    ) -> Result<Option<(Removal, bool)>, FolderEnd> {
        let (places, moved) = (&ready.places, &mut ready.moved);
        let before = (self.storage.resources_dir.clone(), self.storage.folder_place);
        let (old, old_place) = (&before.0, before.1);
        let default = is_default(&plan.folder, &self.storage.default_resources());
        let usable = self.folder.problem.is_none();
        let stays = old_place != FolderPlace::Unknown && (plan.existing || !usable);
        // Also of the folder a link was used for, every file is where it was in it.
        let at = |path: &str| match plan.moves || same_place(old, &plan.folder) {
            true => inside(path, old).map(|path| plan.folder.join(path).to_string_lossy().into_owned()),
            false => followed(path, old, &plan.folder, places),
        };
        let config = {
            let mut config = self.config.clone();
            // Of a folder that cannot be reached nothing was copied: most likely it is the same
            // one in another place, with each record where it was. Of one that stays, a record
            // that is no saved game stays too.
            let recent = (usable && plan.existing).then(|| {
                let recent = std::mem::take(&mut config.recent_files);
                recent.into_iter().map(|path| at(&path).unwrap_or(path)).collect()
            });
            config.convert_resource_paths(old, PathForm::Stored);
            config.convert_resource_paths(&plan.folder, PathForm::Actual);
            config.recent_files = recent.unwrap_or(config.recent_files);
            if let Some(moved) = moved {
                moved.follow.settings(&mut config, old, &plan.folder);
            }
            config
        };
        let stored = |paths: &[String], folder: &Path| {
            let paths_in = Paths::new(folder, PathForm::Stored);
            paths.iter().cloned().map(|mut path| { paths_in.path(&mut path); path }).collect::<Vec<_>>()
        };
        let rewrite = self.settings_file_fault.is_none()
            && stored(&config.recent_files, &plan.folder) != stored(&self.config.recent_files, old);
        self.storage.resources_dir = plan.folder.clone();
        self.storage.folder_place = if default { FolderPlace::Default } else { FolderPlace::Chosen };
        let mut left: Vec<PathBuf> = self.folder.left.iter().filter(|left| !same_place(left, &plan.folder)).cloned().collect();
        if stays && !same_place(old, &plan.folder) {
            left.retain(|left| left != old);
            left.insert(0, old.clone());
        }
        let written = if rewrite { self.write_config(&config).map_err(|e| e.message) } else { Ok(()) };
        let recorded = written.and_then(|()| {
            let folder = (!default).then_some(plan.folder.as_path());
            match moved {
                Some(moved) => moved.switch(folder.map(Path::to_path_buf), left.clone(), files),
                None => location::write(&self.storage.data_dir, folder, &left, self.folder.unreadable.is_some(), files).map(|()| None),
            }
            .map_err(|e| e.to_string())
        });
        let removal = match recorded {
            Ok(removal) => removal,
            Err(detail) => {
                (self.storage.resources_dir, self.storage.folder_place) = before;
                if rewrite {
                    // The recent records are the old folder's again.
                    let _ = self.write_config(&self.config);
                }
                return Err(FolderEnd::Refused { refusal: FolderRefusal::Failed { detail } });
            }
        };
        self.folder.left = left;
        self.folder.unreadable = None;
        self.follow_folder(config, old, &at);
        // Settings that cannot be read are not written, and name nothing of the folder.
        let settled = !plan.moves || self.settings_file_fault.is_some() || self.write_config(&self.config).is_ok();
        Ok(removal.map(|removal| (removal, settled)))
    }

    /// Everything in memory that named the folder `old` names the one in use. `at` tells where a
    /// record of the old one is now.
    fn follow_folder(&mut self, config: crate::settings::Config, old: &Path, at: &dyn Fn(&str) -> Option<String>) {
        let new = self.storage.resources_dir.clone();
        self.config = config;
        for persisted in [Some(&mut self.persisted), self.persist_reset.as_mut()].into_iter().flatten() {
            persisted.convert_resource_paths(old, PathForm::Stored);
            persisted.convert_resource_paths(&new, PathForm::Actual);
        }
        let follow = |path: &mut String| {
            if let Some(now) = at(path) {
                *path = now;
            }
        };
        if let Some(path) = &mut self.doc.path {
            follow(path);
        }
        self.tsumego_paths_aside().for_each(follow);
        if let Some(OpenOrigin::File { path, .. }) = self.pending.as_mut().map(|pending| &mut pending.origin) {
            follow(path);
        }
        self.batch_paths().for_each(follow);
        self.folder_problem(None);
        // A preview made for the old folder is not applied to this one.
        self.stop_java_import_for_exit();
        self.java_engine_files = None;
        self.resources_follow();
        self.strength_reload_models();
    }

    // -------------------------------------------------------------------- trying again

    /// Looks for the unavailable folder again; `None` when it is not unavailable.
    pub fn begin_folder_retry(&mut self) -> Option<FolderRetry> {
        (self.folder.problem.is_some() && self.folder.active.is_none())
            .then(|| FolderRetry { data_dir: self.storage.data_dir.clone(), place: self.storage.folder_place })
    }

    /// With the folder back, the engines start as at the program's start.
    pub fn complete_folder_retry(&mut self, retried: FolderRetried) -> bool {
        if self.folder.problem.is_none() || self.folder.active.is_some() {
            return false;
        }
        let FolderRetried(location, problem) = retried;
        self.folder.left = location.left;
        self.folder.unreadable = location.unreadable;
        if location.folder != self.storage.resources_dir {
            // The record can be read again.
            let old = std::mem::replace(&mut self.storage.resources_dir, location.folder);
            self.storage.folder_place = location.place;
            let mut config = self.config.clone();
            config.convert_resource_paths(&old, PathForm::Stored);
            config.convert_resource_paths(&self.storage.resources_dir, PathForm::Actual);
            let new = self.storage.resources_dir.clone();
            self.follow_folder(config, &old, &|path| followed(path, &old, &new, &HashMap::new()));
        }
        self.folder_problem(problem);
        if self.folder.problem.is_none() {
            self.resources_follow();
            self.strength_reload_models();
            self.start_engines_here();
        }
        true
    }

    // -------------------------------------------------------------------- engines

    /// The engines of the start-up settings, now that the folder is there; an engine in front stays.
    fn start_engines_here(&mut self) {
        if self.engines.foreground().is_none() {
            self.start_engines_outside_guide();
        } else {
            self.start_preloaded_engines(None);
        }
        self.preload_analysis_engine();
        self.quick_start();
    }

    fn stop_local_engines(&mut self) -> Stopped {
        let secondary = self.engines.secondary();
        let front = self.engines.foreground();
        let local: Vec<(InstanceId, String)> = self
            .engines
            .running_profiles()
            .filter(|(_, profile, _)| !profile.is_remote_managed())
            .map(|(id, profile, _)| (id, profile.id.clone()))
            .collect();
        let named = |id: Option<InstanceId>| local.iter().find(|(at, _)| Some(*at) == id).cloned();
        let foreground = named(front).map(|(id, profile)| (id, profile, self.take_selection(id)));
        let (quick, warm) = self.quick_stop_here(foreground.is_some());
        self.strength_stop();
        for (id, _) in &local {
            self.engines.terminate(*id);
        }
        self.engines.terminate_local_workers();
        self.drain_engine_events();
        Stopped {
            foreground,
            secondary: named(secondary).map(|(_, profile)| profile),
            others: local.into_iter().filter(|(id, _)| Some(*id) != front && Some(*id) != secondary).map(|(_, profile)| profile).collect(),
            quick,
            warm,
        }
    }

    /// Starts the engines a change stopped, each where it was: in front (with the board, komi and
    /// rules of the game, analysing unless paused), beside it, or kept ready.
    fn start_stopped_engines(&mut self, stopped: Stopped) {
        if let Some((previous, profile, choice)) = stopped.foreground {
            self.restart_foreground(&profile, None, Some((previous, choice)));
        }
        if let Some(index) = stopped.secondary.and_then(|profile| self.config.engine.index_of(&profile)) {
            self.seat_secondary(index as u32);
            self.sync_engine();
        }
        for profile in stopped.others {
            self.start_kept_engine(&profile);
        }
        if stopped.warm {
            self.preload_analysis_engine();
        }
        if stopped.quick {
            self.quick_start();
        }
    }
}

/// Where the saved game `path` of the folder `old` is in the folder `new`: its copy, or the same
/// place when there is none, under a free name when that one is another game's. `None` for any
/// other file.
fn followed(path: &str, old: &Path, new: &Path, places: &HashMap<PathBuf, PathBuf>) -> Option<String> {
    let games = ResourcesFolder::new(old).games();
    let relative = inside(path, &games)?;
    let now = places.get(&games.join(&relative)).cloned().unwrap_or_else(|| {
        let wanted = ResourcesFolder::new(new).games().join(&relative);
        let stem = wanted.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let extension = wanted.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        std::iter::once(wanted.clone())
            .chain((2..).map(|n| wanted.with_file_name(format!("{stem} ({n}){extension}"))))
            .find(|free| free.symlink_metadata().is_err())
            .expect("a free name")
    });
    Some(now.to_string_lossy().into_owned())
}

/// What a process says before it ends because another one changes the folder's location, and the
/// name of the button that closes it.
pub fn folder_changing_text(language: crate::settings::Language) -> (String, String) {
    let text = |key| super::exporting::product_text(language, key);
    (text("FolderChange.otherWindow"), text("FolderChange.close"))
}

/// Whether a save failed with `detail` because the folder was not there ([`SaveJob::write`]).
pub(super) fn folder_stopped(detail: &str) -> bool {
    detail.starts_with(FOLDER_UNAVAILABLE)
}

/// The notice of a save that failed with `detail`.
pub(super) fn save_failure(detail: &str) -> &'static str {
    if folder_stopped(detail) { FOLDER_UNAVAILABLE } else { super::SAVE_FILE_FAILED }
}

/// A command that would take an engine or begin a task of its own.
fn begins_task(command: &Command) -> bool {
    matches!(
        command,
        Command::SwitchEngine { .. }
            | Command::RestartEngine
            | Command::SwitchSecondaryEngine { .. }
            | Command::RestartSecondaryEngine
            | Command::CloudActivate { .. }
            | Command::CloudLocal
            | Command::SaveEngineSettings { .. }
            | Command::StartFlashAnalysis { .. }
            | Command::RedoFlashAnalysis
            | Command::StartAutoAnalysis { .. }
            | Command::StartWholeGameAnalysis { .. }
            | Command::Batch { .. }
            | Command::Game { op: GameCommand::Start { .. } | GameCommand::Continue { .. } | GameCommand::EngineMove }
            | Command::Match { op: MatchCommand::Start { .. } | MatchCommand::StartToolbar }
            | Command::Fox { op: FoxCommand::Start { .. } }
            | Command::Resource { op: ResourceCommand::Inspect { .. } }
            | Command::Edit { op: EditCommand::SetSetupMode { enabled: true, .. } }
            | Command::SetOnboarding { .. }
    )
}
