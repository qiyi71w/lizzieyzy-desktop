//! Tauri platform adapter. Owns windows, native dialogs, the clipboard, threads and event
//! delivery; every state change goes through the core [`Workbench`].

#[cfg(feature = "acceptance")]
mod acceptance;
mod appearance;
mod big_winrate;
mod commentary;
mod cloud;
mod cloud_dispatch;
mod cloud_import;
mod contribution;
mod control_panel;
mod diagnostics;
mod floatboard;
mod folder;
mod fox_kifu;
mod gtp_console;
mod window_frame;
#[cfg(windows)]
mod window_frame_snap;
mod ikatago;
mod java_passwords;
mod java_submission;
mod independent;
mod interfaces;
mod kifu_web;
mod logging;
mod matches;
mod network_env;
mod normal_bounds;
mod ogs_kifu;
mod on_top;
mod online;
mod openings;
mod online_kifu;
mod owned;
mod output;
mod portable_start;
#[cfg(windows)]
mod quiet_show;
mod readboard;
mod resources;
mod screen;
mod secrets;
mod ssh;
mod startup;
mod stone_sound;
mod storage;
mod tencent_kifu;
#[cfg(test)]
mod test_https;
mod tsumego_capture;
mod tsumego_image;
mod tsumego_tool;
mod tuning;
mod uninstall;
mod update;
mod web_board;
mod yike_browser;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use lizzie_core::diagnostics::journal::Notice;
use lizzie_core::api::{
    ApiError, BatchCommand, BatchMode, Command, CommandReply, CommandResult, ConsoleLineView, ContributionCommand,
    ErrorKind, LogsStatus, OpenSource, SshCredentialCommand, TsumegoCommand, WebBoardCommand, WorkbenchView,
};
use lizzie_core::engine::process::{ProcessLauncher, ProcessWaiter};
use lizzie_core::formats;
use lizzie_core::java_import::{self, JavaSource};
use lizzie_core::settings::{FramePlacement, Persisted, WindowPlacement};
use lizzie_core::storage::migration as storage_migration;
use lizzie_core::storage::portable;
use lizzie_core::storage::arrangement::{self, Arrangement};
use lizzie_core::storage::location;
use lizzie_core::storage::place::Surroundings;
use lizzie_core::storage::process_lock::{self, ProcessLock};
use lizzie_core::storage::StorageRoots;
use lizzie_core::workbench::{FolderExit, FolderStart, OpenOrigin, SaveJob, SavePlan, Workbench, IMPORT_COPY_STOPPED};
use tauri::ipc::Channel;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, RunEvent, WebviewEvent, WebviewWindowBuilder,
    WindowEvent,
};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use appearance::Grounded;
use storage::WebviewData;

/// A Java entry whose capability is not implemented yet was used; payload names the capability.
pub const UNAVAILABLE_EVENT: &str = "capability-unavailable";
/// New GTP console lines (`ConsoleLineView[]`).
pub const CONSOLE_EVENT: &str = "engine-console";
/// Engine output is published at most this often; user commands publish at once.
const ENGINE_REFRESH: Duration = Duration::from_millis(50);
/// The 独立选点列表 (`AnalysisFrame`) window.
const SUGGESTIONS_WINDOW: &str = "suggestions";
/// The secondary engine's 独立选点列表 in 双引擎模式 (`AnalysisFrame(2)`, 副引擎).
const SUGGESTIONS_SUB_WINDOW: &str = "suggestions-sub";
/// The 独立选点列表 was closed by its own close box; the main window records it as closed.
pub const SUGGESTIONS_CLOSED_EVENT: &str = "suggestions-frame-closed";
/// 超级鹰眼 (`MoveListFrame(1)`).
const HAWKEYE_WINDOW: &str = "hawkeye";
/// 双引擎模式's secondary engine 超级鹰眼 (`MoveListFrame(2)`).
const HAWKEYE_SUB_WINDOW: &str = "hawkeye-sub";
/// 批量分析进度表 (`AnalysisTable`).
const BATCH_WINDOW: &str = "batch-table";
/// A 超级鹰眼 window was closed by its own close box; the main window toggles it off.
pub const HAWKEYE_CLOSED_EVENT: &str = "hawkeye-closed";

/// A second submission must not consume the first one's staged files or credentials.
struct JavaSubmission<'a> {
    app: &'a AppHandle,
    shared: &'a Shared,
    preview: u64,
}

impl Drop for JavaSubmission<'_> {
    fn drop(&mut self) {
        let closing = {
            let mut wb = self.shared.workbench.lock().unwrap();
            wb.discard_java_engine_copy(self.preview);
            self.shared.java_imports.finish()
        };
        if closing {
            if let Some(window) = self.app.get_webview_window("main") { let _ = window.close(); }
        }
    }
}

pub struct Shared {
    java_imports: java_submission::Imports,
    pub workbench: Mutex<Workbench>,
    pub log: Arc<logging::Log>,
    /// Engine-caused view change, console lines, and a timer the refresher must re-read.
    refresh: Mutex<(bool, bool, bool)>,
    refresh_cv: Condvar,
    processes: ProcessWaiter,
    /// 棋盘同步工具 helpers being stopped.
    helpers: readboard::HelperWaiter,
    /// The one serial writer of record files (Java `SgfSaveQueue`: a single worker thread).
    saves: Mutex<Sender<SaveJob>>,
    /// An exit was requested during a save; close the main window after all writes finish.
    close_after_saves: AtomicBool,
    /// The same while the 引擎与棋谱文件夹's location changes: that change is taken back first.
    close_after_folder: AtomicBool,
    /// 立即重启 (the language just saved takes effect): the exit that follows starts the program
    /// again once it has ended its work.
    restart_after_exit: AtomicBool,
    /// The exit automatic save (自动存档) of the window being closed.
    exit_save: Mutex<output::ExitSave>,
    exit_games: Mutex<output::ExitGames>,
    views: Mutex<ViewSubscription>,
    tables: Mutex<TableLayout>,
    /// Web 旁观's page and board stream while they run.
    web_board: web_board::WebBoard,
}

impl Shared {
    /// The workbench for a command held to `record` (`Workbench::command_record`): none when
    /// another record is open by now. The lock is the one the command runs in.
    pub(crate) fn open_record(&self, record: Option<u64>) -> Option<std::sync::MutexGuard<'_, Workbench>> {
        let wb = self.workbench.lock().unwrap();
        wb.is_open_record(record).then_some(wb)
    }
}

/// [`Shared::open_record`] in a command's arm: with another record open by now the command is
/// answered `Unchanged` (or with `$otherwise`) and does nothing.
macro_rules! open_record {
    ($shared:expr, $record:expr) => {
        open_record!($shared, $record, Ok(CommandResult::Unchanged))
    };
    ($shared:expr, $record:expr, $otherwise:expr) => {
        match $shared.open_record($record) {
            Some(wb) => wb,
            None => return $otherwise,
        }
    };
}

/// Column widths and the 独立选点列表's bounds as the UI last laid them out; written on exit
/// (`Config.persist`: `main-window-list`, `suggestions-list-position-7/9`).
struct TableLayout {
    /// The main window's 选点列表, `None` while its score column is hidden.
    main_list: Option<Vec<u32>>,
    /// The open frame's column widths (7 or 9).
    frame_columns: Vec<u32>,
    /// Placements per layout as the frame last had them this session (Java rereads the
    /// in-memory `persistedUi` that closing the frame updates).
    frame_7: Option<FramePlacement>,
    frame_9: Option<FramePlacement>,
    /// The frame was opened this session: its last placement is written on exit.
    frame_last: Option<FramePlacement>,
    /// 超级鹰眼's sort column and 详细列表 column widths as its window last reported them
    /// (`badmoves-list-position[0]`, `[5..]`).
    hawkeye: (i32, Vec<u32>),
}

impl TableLayout {
    fn new(persisted: &Persisted) -> TableLayout {
        TableLayout {
            main_list: persisted.main_list_columns.clone(),
            frame_columns: Vec::new(),
            frame_7: persisted.suggestions_frame_7.clone(),
            frame_9: persisted.suggestions_frame_9.clone(),
            frame_last: None,
            hawkeye: persisted
                .hawkeye
                .as_ref()
                .map_or((2, Vec::new()), |p| (p.sort, p.columns.clone())),
        }
    }

    /// Records where the open frame is (closing it, or on exit).
    fn capture_frame(&mut self, window: &tauri::WebviewWindow) {
        let Some(placement) = frame_placement(window, &self.frame_columns) else {
            return;
        };
        if placement.columns.len() == 9 {
            self.frame_9 = Some(placement.clone());
        } else {
            self.frame_7 = Some(placement.clone());
        }
        self.frame_last = Some(placement);
    }
}

/// Logical bounds (Java pixels) with the inner size the frame is created with again.
fn frame_placement(window: &tauri::WebviewWindow, columns: &[u32]) -> Option<FramePlacement> {
    let scale = window.scale_factor().ok()?;
    let pos = window.outer_position().ok()?.to_logical::<i32>(scale);
    let size = window.inner_size().ok()?.to_logical::<u32>(scale);
    Some(FramePlacement {
        x: pos.x,
        y: pos.y,
        width: size.width,
        height: size.height,
        columns: columns.to_vec(),
    })
}

#[derive(Default)]
struct ViewSubscription {
    generation: u64,
    sink: Option<ViewSink>,
}

/// Where workbench views go. A `Channel` fetches every message over 8 KiB back over the IPC
/// protocol, which WebView2 serves through resource interception on its browser thread, ten
/// times a second while an engine analyses; there the view's JSON is posted to the page as a
/// web message instead, which the page parses like the fetched one. Elsewhere the channel
/// carries it.
struct ViewSink {
    #[cfg(windows)]
    webview: tauri::Webview,
    #[cfg(not(windows))]
    channel: Channel<WorkbenchView>,
}

impl ViewSink {
    #[cfg(windows)]
    fn new(webview: tauri::Webview, _channel: Channel<WorkbenchView>) -> ViewSink {
        ViewSink { webview }
    }

    #[cfg(not(windows))]
    fn new(_webview: tauri::Webview, channel: Channel<WorkbenchView>) -> ViewSink {
        ViewSink { channel }
    }

    #[cfg(windows)]
    fn send(&self, view: WorkbenchView) -> tauri::Result<()> {
        let message = windows::core::HSTRING::from(serde_json::to_string(&view)?);
        let app = self.webview.app_handle().clone();
        self.webview.with_webview(move |platform| {
            let posted = unsafe { platform.controller().CoreWebView2().and_then(|core| core.PostWebMessageAsString(&message)) };
            // The view is lost (with any tree or one-shot part it carried); the log says so.
            if posted.is_err() {
                app.state::<State>().log.warn(Notice::ViewFailed);
            }
        })
    }

    #[cfg(not(windows))]
    fn send(&self, view: WorkbenchView) -> tauri::Result<()> {
        self.channel.send(view)
    }
}

pub type State = Arc<Shared>;

fn run_proof(app: &AppHandle, job: lizzie_core::workbench::ProofJob) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let failure = job.failure();
        let worker = app.clone();
        let reply = tauri::async_runtime::spawn_blocking(move || {
            let shared = worker.state::<State>();
            let mut last = std::time::Instant::now();
            job.run(|id, used| {
                if last.elapsed() >= std::time::Duration::from_millis(150) {
                    last = std::time::Instant::now();
                    let changed = shared.workbench.lock().unwrap().proof_progress(id, used);
                    if changed { publish(&worker, &shared); }
                }
            })
        }).await.unwrap_or(failure);
        let shared = app.state::<State>();
        shared.workbench.lock().unwrap().finish_proof(reply);
        publish(&app, &shared);
    });
}

/// Builds and sends each view under the workbench lock, preserving `seq` order. Before the window
/// subscribes no view is built, so one-shot parts (a command-line open's outcome) reach it with
/// its first snapshot.
pub fn publish(app: &AppHandle, shared: &Shared) {
    publish_view(app, shared);
}

/// Only a view successfully handed to the main window can serve as an input barrier.
fn publish_view(app: &AppHandle, shared: &Shared) -> Option<u64> {
    let mut wb = shared.workbench.lock().unwrap();
    let mut views = shared.views.lock().unwrap();
    let mut published = None;
    if let Some(sink) = &views.sink {
        if sink.send(wb.view(false)).is_err() {
            views.sink = None;
        } else {
            published = Some(wb.view_seq());
        }
    }
    drop(views);
    let checks = wb.take_launch_checks();
    let lookups = wb.take_model_lookups();
    let auto_saves = wb.take_background_saves();
    let batch_reads = wb.take_batch_reads();
    let deferred = wb.take_human_sl_deferred();
    let commentary_jobs = wb.take_commentary_jobs();
    let fox_kifu_jobs = wb.take_fox_kifu_jobs();
    let tencent_kifu_jobs = wb.take_tencent_kifu_jobs();
    let ogs_kifu_tasks = wb.take_ogs_kifu_tasks();
    let online_jobs = wb.take_online_jobs();
    let proof = wb.take_proof_job();
    drop(wb);
    if let Some(job) = proof { run_proof(app, job); }
    shared.web_board.changed();
    run_launch_checks(app, checks);
    run_model_lookups(app, lookups);
    commentary::spawn_jobs(app, shared, commentary_jobs);
    fox_kifu::spawn_jobs(app, fox_kifu_jobs);
    tencent_kifu::spawn_jobs(app, tencent_kifu_jobs);
    ogs_kifu::run_tasks(app, ogs_kifu_tasks);
    online::run_jobs(app, shared, online_jobs);
    for job in auto_saves {
        if let Err(mpsc::SendError(job)) = shared.saves.lock().unwrap().send(job) {
            finish_save(app, shared, job.ticket, Err("save worker stopped".into()));
        }
    }
    for (ticket, path) in batch_reads {
        read_batch_record(app, ticket, path);
    }
    if let Some(command) = deferred {
        let app = app.clone();
        let shared = app.state::<State>().inner().clone();
        tauri::async_runtime::spawn_blocking(move || {
            if tauri::async_runtime::block_on(dispatch(app, shared.clone(), command, None, None)).is_err() {
                shared.log.warn(Notice::AnalysisFailed);
            }
        });
    }
    // A command can schedule timed work (quick analysis waits for browsing to settle).
    shared.rearm_timer();
    published
}

/// Engine starts whose overlays need artifact fingerprints (measured or Apple tuning) are hashed
/// on their own thread, never under the workbench lock (Java `requireWorker`).
pub fn check_launches(app: &AppHandle, shared: &Shared) {
    let mut wb = shared.workbench.lock().unwrap();
    let checks = wb.take_launch_checks();
    let lookups = wb.take_model_lookups();
    drop(wb);
    run_launch_checks(app, checks);
    run_model_lookups(app, lookups);
}

fn run_launch_checks(app: &AppHandle, checks: Vec<lizzie_core::engine::runtime::LaunchCheck>) {
    for check in checks {
        let app = app.clone();
        std::thread::spawn(move || {
            let checked = check.run();
            let shared = app.state::<State>().inner().clone();
            shared.workbench.lock().unwrap().finish_launch(checked);
            publish(&app, &shared);
        });
    }
}

/// Reads started engines' model headers for the title's B11 speed notice off the workbench
/// (Java's `model-speed-notice` reader); the title updates once a model is known.
fn run_model_lookups(app: &AppHandle, lookups: Vec<lizzie_core::engine::runtime::ModelLookup>) {
    if lookups.is_empty() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let shared = app.state::<State>().inner().clone();
        for lookup in lookups {
            let found = lookup.run();
            if shared.workbench.lock().unwrap().finish_model_lookup(found) {
                publish(&app, &shared);
            }
        }
    });
}

impl Shared {
    /// Asks the refresher to publish engine-caused changes (view and/or console lines).
    fn request_refresh(&self, view: bool, console: bool) {
        let mut r = self.refresh.lock().unwrap();
        r.0 |= view;
        r.1 |= console;
        self.refresh_cv.notify_one();
    }

    /// Makes the refresher re-read [`Workbench::engine_timer`].
    fn rearm_timer(&self) {
        self.refresh.lock().unwrap().2 = true;
        self.refresh_cv.notify_one();
    }
}

/// Coalesces engine output into at most one view (and one console batch) per
/// [`ENGINE_REFRESH`], so analysis streams do not flood the WebView.
fn run_refresher(app: AppHandle, shared: State) {
    std::thread::Builder::new()
        .name("engine-refresh".into())
        .spawn(move || {
            let mut last = Instant::now() - ENGINE_REFRESH;
            let mut console_seq = 0;
            loop {
                let (mut view, mut console) = {
                    // Taken before the refresh lock: other threads lock the workbench first.
                    let due = shared.workbench.lock().unwrap().engine_timer();
                    let mut r = shared.refresh.lock().unwrap();
                    let mut due_now = false;
                    while !r.0 && !r.1 && !r.2 {
                        match due {
                            None => r = shared.refresh_cv.wait(r).unwrap(),
                            Some(due) => {
                                let wait = due.saturating_duration_since(Instant::now());
                                let (next, timeout) = shared.refresh_cv.wait_timeout(r, wait).unwrap();
                                r = next;
                                if timeout.timed_out() {
                                    due_now = true;
                                    break;
                                }
                            }
                        }
                    }
                    r.2 = false;
                    if !r.0 && !r.1 && !due_now {
                        continue; // only the timer changed: wait for the new one
                    }
                    drop(r);
                    std::thread::sleep(ENGINE_REFRESH.saturating_sub(last.elapsed()));
                    let mut r = shared.refresh.lock().unwrap();
                    (std::mem::take(&mut r.0), std::mem::take(&mut r.1))
                };
                last = Instant::now();
                {
                    // Timed engine work (a pondering probe) shows up as console output; quick
                    // analysis timers can change the view.
                    let mut wb = shared.workbench.lock().unwrap();
                    let before = wb.console_seq();
                    view |= wb.engine_tick(last);
                    console |= wb.console_seq() != before;
                }
                if view {
                    publish(&app, &shared);
                }
                if console {
                    let lines: Vec<ConsoleLineView> = shared.workbench.lock().unwrap().console_since(console_seq);
                    if let Some(l) = lines.last() {
                        console_seq = l.seq;
                        let _ = app.emit(CONSOLE_EVENT, &lines);
                    }
                }
            }
        })
        .expect("engine refresh thread");
}

/// Files dropped on the main window. Before its state exists there is no record to open them
/// into: the drop is ignored.
fn dropped(app: &AppHandle, paths: &[PathBuf]) {
    let Some(shared) = app.try_state::<State>() else { return };
    let shared = shared.inner().clone();
    match paths {
        // A single dropped file opens like the command line (LizzieFrame.java:4048).
        [path] => {
            start_open(app, &shared, path.to_string_lossy().into_owned(), OpenSource::Drop);
        }
        [] => {}
        // Several files start 批量分析 (`openOrdinaryBatchAnalysis(files, true)`).
        _ => {
            let paths = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
            let mut wb = shared.workbench.lock().unwrap();
            let open = BatchCommand::Open { mode: BatchMode::Ordinary, paths, source: OpenSource::Drop };
            // Refused like the other batch entries while a running mode holds the engine.
            if let Ok(Err(key)) = wb.batch_command(open) {
                wb.refuse_batch(&key);
            }
            drop(wb);
            publish(app, &shared);
        }
    }
}

fn start_open(app: &AppHandle, shared: &State, path: String, source: OpenSource) -> u64 {
    let ticket = shared.workbench.lock().unwrap().begin_open(OpenOrigin::File {
        path: path.clone(),
        source,
    });
    read_record(app, shared, ticket, PathBuf::from(path));
    ticket
}

/// Reads record file `path` on its own thread and hands it to the open request `ticket`
/// (files, 存档与读档 slots).
pub(crate) fn read_record(app: &AppHandle, shared: &State, ticket: u64, path: PathBuf) {
    publish(app, shared);
    let app = app.clone();
    let shared = shared.clone();
    std::thread::spawn(move || {
        let result = formats::read_file(&path);
        if result.is_err() {
            shared.log.warn(Notice::OpenFailed);
        }
        let adopted = shared.workbench.lock().unwrap().complete_open(ticket, result);
        if adopted {
            publish(&app, &shared);
        } else {
            shared.log.info(Notice::OpenSuperseded);
        }
    });
}

/// Reads a queued batch record on its own thread and hands it to the batch.
fn read_batch_record(app: &AppHandle, ticket: u64, path: PathBuf) {
    let app = app.clone();
    std::thread::spawn(move || {
        let shared = app.state::<State>().inner().clone();
        let result = formats::read_file(&path);
        if result.is_err() {
            shared.log.warn(Notice::BatchReadFailed);
        }
        if shared.workbench.lock().unwrap().complete_batch_read(ticket, result) {
            publish(&app, &shared);
        }
    });
}

/// The system chooser for several records (`LizzieFrame.chooseKifuFiles(…, true)`): the SGF/GIB
/// filter in the last folder. Empty when cancelled.
async fn choose_records(app: &AppHandle, shared: &State) -> Result<Vec<String>, ApiError> {
    let start_dir = shared.workbench.lock().unwrap().persisted().last_folder.clone();
    let dialog = app.dialog().clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut builder = dialog
            .file()
            .add_filter("SGF/GIB (*.sgf, *.gib)", &["sgf", "gib", "SGF", "GIB"]);
        if let Some(dir) = start_dir.filter(|d| std::path::Path::new(d).is_dir()) {
            builder = builder.set_directory(dir);
        }
        builder.blocking_pick_files()
    })
    .await
    .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
    Ok(picked
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned())
        .collect())
}

fn batch_result(app: &AppHandle, shared: &Shared, result: Result<bool, String>) -> CommandResult {
    match result {
        Ok(done) => changed(app, shared, done),
        Err(message_key) => {
            publish(app, shared);
            CommandResult::Refused { message_key }
        }
    }
}

/// The `AP` value written into saved records (`LizzieYzy Next: <display version>`).
pub(crate) fn application(app: &AppHandle) -> String {
    lizzie_core::version::record_application(&app.package_info().version)
}

/// Captures the current document and hands it to the save lane. `record`: the record the save
/// was asked for; with another one open by now nothing is saved.
fn start_save(app: &AppHandle, shared: &State, selected: &str, record: Option<u64>) -> CommandResult {
    let job = open_record!(shared, record, CommandResult::Unchanged).begin_save(selected, &application(app));
    queue_write(app, shared, job)
}

/// Hands a captured save or export to the serial writer.
pub(crate) fn queue_write(app: &AppHandle, shared: &State, job: SaveJob) -> CommandResult {
    let ticket = job.ticket;
    shared.log.info(Notice::SaveStarted);
    if let Err(mpsc::SendError(job)) = shared.saves.lock().unwrap().send(job) {
        finish_save(app, shared, job.ticket, Err("save worker stopped".into()));
    }
    CommandResult::SaveStarted { ticket }
}

fn finish_save(app: &AppHandle, shared: &Shared, ticket: u64, result: Result<(), String>) {
    match &result {
        Ok(()) => shared.log.info(Notice::Saved),
        Err(_) => shared.log.warn(Notice::SaveFailed),
    }
    let idle = {
        let mut wb = shared.workbench.lock().unwrap();
        wb.complete_save(ticket, result);
        !wb.has_pending_saves()
    };
    publish(app, shared);
    if idle && shared.close_after_saves.swap(false, Ordering::SeqCst) {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.close();
        }
    }
}

fn spawn_save_lane(app: AppHandle) -> Sender<SaveJob> {
    let (tx, rx) = mpsc::channel::<SaveJob>();
    std::thread::Builder::new()
        .name("lizzie-sgf-save".into())
        .spawn(move || {
            for job in rx {
                let shared = app.state::<State>().inner().clone();
                let folder = shared.workbench.lock().unwrap().folder_guard();
                let result = job.write(&folder);
                finish_save(&app, &shared, job.ticket, result);
            }
        })
        .expect("save worker thread");
    tx
}

/// "另存为": the system save chooser in the last folder with the suggested name. The chooser
/// confirms replacing the file the user picked; Java's own prompt remains for the case where
/// `.sgf` is appended and that file exists (`SgfSaveCoordinator.chooseAndSave`).
async fn choose_and_save(
    app: &AppHandle,
    shared: &State,
    suggested_name: String,
    record: Option<u64>,
) -> Result<CommandResult, ApiError> {
    let last_folder = shared.workbench.lock().unwrap().persisted().last_folder.clone();
    let Some(selected) = choose_sgf(app, last_folder, suggested_name).await? else {
        return Ok(CommandResult::Unchanged);
    };
    let target = formats::save_target(&selected);
    if target != selected && std::path::Path::new(&target).exists() {
        return Ok(CommandResult::NeedsOverwriteConfirmation { path: target });
    }
    Ok(start_save(app, shared, &target, record))
}

/// The system save chooser for a record: starting in `last_folder` ([`chooser_start`]), with
/// `suggested_name`; the path as it was chosen, `None` when cancelled.
pub(crate) async fn choose_sgf(app: &AppHandle, last_folder: Option<String>, suggested_name: String) -> Result<Option<String>, ApiError> {
    let start_dir = chooser_start(app, last_folder);
    let dialog = app.dialog().clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        // Java filter: FileNameExtensionFilter("*.sgf", "SGF").
        let mut builder = dialog
            .file()
            .add_filter("*.sgf", &["sgf", "SGF"])
            .set_file_name(suggested_name);
        if let Some(dir) = start_dir {
            builder = builder.set_directory(dir);
        }
        builder.blocking_save_file()
    })
    .await
    .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned()))
}

/// Where a save chooser starts: `folder` when it still exists, else Java's `JFileChooser("")`
/// platform default directory: Documents on Windows, the home directory elsewhere.
pub(crate) fn chooser_start(app: &AppHandle, folder: Option<String>) -> Option<PathBuf> {
    folder.map(PathBuf::from).filter(|d| d.is_dir()).or_else(|| {
        if cfg!(windows) {
            app.path().document_dir().ok()
        } else {
            app.path().home_dir().ok()
        }
    })
}

/// Shows the folder `dir` in the system's file manager, making it first when it is missing.
fn open_folder(app: &AppHandle, shared: &Shared, dir: PathBuf) -> Result<CommandResult, ApiError> {
    let folder = shared.workbench.lock().unwrap().folder_guard();
    folder.make_dir(&dir).map_err(|e| ApiError::new(ErrorKind::Io, format!("{}: {e}", dir.display())))?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
    Ok(CommandResult::Done)
}

fn changed(app: &AppHandle, shared: &Shared, changed: bool) -> CommandResult {
    if changed {
        publish(app, shared);
        CommandResult::Done
    } else {
        CommandResult::Unchanged
    }
}

/// The one entry for every command, used by the UI and by acceptance automation.
/// `document`: the record the sender meant, the one a dialog was opened on or the one the page
/// showed (none from automation or the shell). A command that acts on the open record does
/// nothing when another one is open by now (`Workbench::record_gate`).
/// `chooser_owner`: the window that sent it (none from automation or the shell); the native
/// choosers it opens are owned by that window.
pub async fn dispatch(
    app: AppHandle,
    shared: State,
    command: Command,
    document: Option<u64>,
    chooser_owner: Option<tauri::Window>,
) -> Result<CommandReply, ApiError> {
    dispatch_at(app, shared, command, document, chooser_owner, None, &mut ViewReceipt::default()).await
}

#[derive(Clone, Copy, serde::Deserialize)]
struct ToolPosition {
    revision: u64,
    node: u32,
}

impl ToolPosition {
    fn matches(self, wb: &Workbench) -> bool {
        wb.tsumego_active() && wb.document().revision == self.revision && wb.cursor() == self.node
    }
}

async fn dispatch_at(
    app: AppHandle,
    shared: State,
    command: Command,
    document: Option<u64>,
    chooser_owner: Option<tauri::Window>,
    position: Option<ToolPosition>,
    receipt: &mut ViewReceipt,
) -> Result<CommandReply, ApiError> {
    // A selected-engine stop is plan-scoped, not record-scoped. Signal it before
    // the workbench gate: the credential store may be waiting for the OS there.
    if let Command::CancelJavaEngineCopy { plan } = &command {
        if shared.java_imports.stop(*plan) {
            return Ok(CommandReply { result: CommandResult::Unchanged, replaced: None, other_record: false });
        }
    }
    // 粘贴 reads the clipboard once, before the gates. Text that does not read as a record opens
    // nothing and, during 死活分析, asks nothing (outside a session a damaged record still opens to
    // report why it could not be read).
    let mut pasted = None;
    if let Command::PasteRecord { .. } = command {
        let text = app.clipboard().read_text().unwrap_or_default();
        let read = Workbench::is_record_text(&text).then(|| Workbench::read_clipboard_record(&text));
        let in_session = shared.workbench.lock().unwrap().tsumego_active();
        match read {
            Some(read) if read.is_ok() || !in_session => pasted = Some((text, read)),
            _ => return Ok(CommandReply { result: CommandResult::Unchanged, replaced: None, other_record: false }),
        }
    }
    let record = Workbench::command_record(&command, document);
    let (open, gate) = {
        let mut wb = shared.workbench.lock().unwrap();
        // The record the command was sent for decides before anything else.
        if let Some(result) = wb.record_gate(&command, document) {
            return Ok(CommandReply { result, replaced: None, other_record: true });
        }
        if position.is_some_and(|p| !p.matches(&wb)) {
            return Ok(CommandReply { result: CommandResult::Unchanged, replaced: None, other_record: true });
        }
        // A running game or 死活分析 session decides next what conflicting commands do.
        (wb.document().id, wb.game_gate(&command))
    };
    let result = match gate {
        Some(result) => {
            publish(&app, &shared);
            result
        }
        None => {
            let result = run_command(app.clone(), shared.clone(), command, record, chooser_owner, position, pasted, receipt).await;
            // A command may start an engine without changing the view.
            check_launches(&app, &shared);
            result?
        }
    };
    let reply = shared.workbench.lock().unwrap().reply(result, record, open);
    Ok(reply)
}

/// Clipboard text 粘贴 read and what it reads as.
type Pasted = (
    String,
    Result<(lizzie_core::record::RecordFormat, lizzie_core::record::GameRecord), formats::ReadError>,
);

/// `record`: the record the command is held to (`Workbench::command_record`). The arms of the
/// commands that act on the open record take the workbench through `open_record!`, which asks
/// again under the lock the command runs in: a record adopted since `dispatch` asked is not the
/// one the command was sent for. `pasted`: for 粘贴, the clipboard text `dispatch` read and what
/// it reads as.
async fn run_command(
    app: AppHandle,
    shared: State,
    command: Command,
    record: Option<u64>,
    chooser_owner: Option<tauri::Window>,
    position: Option<ToolPosition>,
    pasted: Option<Pasted>,
    receipt: &mut ViewReceipt,
) -> Result<CommandResult, ApiError> {
    match command {
        Command::CloudAccount { op, owner } => cloud_dispatch::account_scoped(app, shared, op, owner).await,
        Command::CloudActivate { settings, confirmed } => cloud_dispatch::activate(app, shared, settings, confirmed).await,
        Command::CloudLocal => {
            let mut wb = shared.workbench.lock().unwrap();
            let profile = wb.cloud_local()?;
            // Read under the commit's lock: every later view shows the switch's outcome.
            let after = wb.view_seq();
            drop(wb);
            publish(&app, &shared);
            Ok(CommandResult::CloudSwitch { profile, after })
        }
        Command::CloudCancel => {
            let applied = shared.workbench.lock().unwrap().cancel_cloud_start();
            Ok(changed(&app, &shared, applied))
        }
        Command::CloudCancelRequest { owner } => {
            cloud_dispatch::cancel_request(&app, owner);
            Ok(CommandResult::Done)
        }
        Command::CloudImportQr => cloud_dispatch::import_qr(&app).await,
        Command::OpenCloudLink { custom } => {
            let url = if custom { "https://github.com/wimi321/katago-remote-one-click" } else { "http://www.zhizigo.cn/" };
            app.opener().open_url(url, None::<&str>)
                .map_err(|_| ApiError::new(ErrorKind::Unavailable, "RemoteCompute.error.browserUnsupported"))?;
            Ok(CommandResult::Done)
        }
        Command::ChooseAndOpenRecord => {
            let start_dir = shared.workbench.lock().unwrap().persisted().last_folder.clone();
            let dialog = app.dialog().clone();
            let picked = tauri::async_runtime::spawn_blocking(move || {
                // Java filter: "SGF/GIB (*.sgf, *.gib)" (LizzieFrame.java:4628, 4642).
                let mut builder = dialog
                    .file()
                    .add_filter("SGF/GIB (*.sgf, *.gib)", &["sgf", "gib", "SGF", "GIB"]);
                if let Some(dir) = start_dir.filter(|d| std::path::Path::new(d).is_dir()) {
                    builder = builder.set_directory(dir);
                }
                builder.blocking_pick_file()
            })
            .await
            .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
            match picked.and_then(|p| p.into_path().ok()) {
                Some(path) => {
                    let ticket = start_open(&app, &shared, path.to_string_lossy().into_owned(), OpenSource::Chooser);
                    Ok(CommandResult::OpenStarted { ticket })
                }
                None => Ok(CommandResult::Unchanged),
            }
        }
        Command::OpenRecord { path, source } => {
            let ticket = start_open(&app, &shared, path, source);
            Ok(CommandResult::OpenStarted { ticket })
        }
        Command::PasteRecord { confirmed } => {
            let (text, result) = pasted.expect("dispatch reads the clipboard for a paste");
            // Decided and registered under one lock: a record adopted in between would be the
            // one the pasted record replaces.
            let begun = open_record!(shared, record).begin_paste(&text, confirmed);
            let ticket = match begun {
                Ok(ticket) => ticket,
                Err(answer) => return Ok(answer),
            };
            if result.is_err() {
                shared.log.warn(Notice::PasteFailed);
            }
            shared.workbench.lock().unwrap().complete_open(ticket, result);
            publish(&app, &shared);
            Ok(CommandResult::OpenStarted { ticket })
        }
        Command::SaveRecord {
            confirmed,
            suggested_name,
        } => {
            let plan = open_record!(shared, record).save_plan(confirmed);
            match plan {
                SavePlan::Choose => choose_and_save(&app, &shared, suggested_name, record).await,
                SavePlan::Confirm { document, file_name } => {
                    Ok(CommandResult::NeedsReplaceConfirmation { document, file_name })
                }
                SavePlan::Overwrite { path } => Ok(start_save(&app, &shared, &path, record)),
            }
        }
        Command::ChooseAndSaveRecord { suggested_name } => choose_and_save(&app, &shared, suggested_name, record).await,
        Command::SaveRecordTo { path } => Ok(start_save(&app, &shared, &path, record)),
        Command::FailedGame { id, op } => output::failed_game(&app, &shared, id, op).await,
        Command::OpenGamesFolder => {
            let dir = shared.workbench.lock().unwrap().storage().resources().games();
            open_folder(&app, &shared, dir)
        }
        Command::Folder { op } => folder::dispatch(app, shared, op).await,
        Command::SetReplaceFileHint { enabled } => {
            let done = shared.workbench.lock().unwrap().set_replace_file_hint(enabled)?;
            Ok(changed(&app, &shared, done))
        }
        Command::ExportRecord {
            kind,
            suggested_name,
            labels,
        } => output::export_record(&app, &shared, kind, suggested_name, labels, record).await,
        Command::ExportRecordTo { kind, path, labels } => Ok(output::start_export(&app, &shared, kind, &path, &labels, record)),
        Command::CopyRecord => output::copy_record(&app, &shared, record),
        Command::ExportImage { png } => output::export_image(&app, &shared, png).await,
        Command::ExportImageTo { path, png } => output::export_image_to(&shared, path, png).await,
        Command::CopyImage { png } => output::copy_image(&app, &shared, &png),
        Command::Recovery { op } => output::recovery(&app, &shared, op, record),
        Command::Navigate { nav } => {
            let moved = open_record!(shared, record).navigate(nav);
            Ok(changed(&app, &shared, moved))
        }
        Command::GotoNode { node } => {
            let moved = open_record!(shared, record).goto_node(node)?;
            Ok(changed(&app, &shared, moved))
        }
        Command::GotoMoveNumber { number } => {
            let moved = open_record!(shared, record).goto_move_number(number);
            Ok(changed(&app, &shared, moved))
        }
        Command::SetReadKomi { enabled } => {
            let done = shared.workbench.lock().unwrap().set_read_komi(enabled)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetAppendWinrateToComment { enabled } => {
            let done = shared
                .workbench
                .lock()
                .unwrap()
                .set_append_winrate_to_comment(enabled)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetLanguage { language } => {
            let done = shared.workbench.lock().unwrap().set_language(language)?;
            Ok(changed(&app, &shared, done))
        }
        // The language just saved takes effect: the program ends as 退出 does (the main window
        // closes through the exit's save barrier: running saves, the exit automatic save, the
        // windows' placement) and starts again at the end of that exit. Tauri's own restart
        // request would skip the barrier: it ignores `prevent_exit` for its restart exit code.
        Command::Restart => {
            shared.log.info(Notice::Restart);
            shared.restart_after_exit.store(true, Ordering::SeqCst);
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.close();
            }
            Ok(CommandResult::Done)
        }
        Command::SetOnboarding { onboarding } => {
            let done = shared.workbench.lock().unwrap().set_onboarding(onboarding)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetOnboardingReopen { step } => {
            let done = shared.workbench.lock().unwrap().set_onboarding_reopen(step)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetPlaySound { enabled } => {
            let done = shared.workbench.lock().unwrap().set_play_sound(enabled)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetStoneSounds { settings } => {
            let done = shared.workbench.lock().unwrap().set_stone_sounds(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetByoyomiSounds { settings } => {
            let done = shared.workbench.lock().unwrap().set_byoyomi_sounds(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::ClearPersonalData => {
            let done = shared.workbench.lock().unwrap().clear_personal_data()?;
            shared.log.info(Notice::DataCleared);
            Ok(changed(&app, &shared, done))
        }
        Command::ResetUiPosition => {
            shared.workbench.lock().unwrap().reset_ui_position()?;
            shared.log.info(Notice::PositionReset);
            // The re-enabled prompts show in the settings menu.
            Ok(changed(&app, &shared, true))
        }
        Command::OpenLogFolder => {
            let dir = shared.workbench.lock().unwrap().storage().logs_dir.clone();
            open_folder(&app, &shared, dir)
        }
        Command::ClearDiagnosticHistory => {
            let (package, helper) = {
                let wb = shared.workbench.lock().unwrap();
                (diagnostics::Package::collect(&wb), wb.helper_writer())
            };
            Ok(match tauri::async_runtime::spawn_blocking(move || package.clear_previous(helper)).await {
                Ok(Ok(true)) => CommandResult::Done,
                Ok(Ok(false)) => CommandResult::Refused { message_key: "product.textInUse".into() },
                _ => CommandResult::Refused { message_key: "product.textFailed".into() },
            })
        }
        Command::ExportDiagnostics { selection, images } => {
            let unavailable = || CommandResult::Refused { message_key: "product.imageUnavailable".into() };
            // Consume preview rights before opening Save As, even if cancelled.
            let frames = if let Some((id, indices)) = images {
                let Ok(Ok(frames)) = tauri::async_runtime::spawn_blocking(move ||
                    diagnostics::images::take(&id, selection, &indices)).await else { return Ok(unavailable()) };
                if frames.is_empty() { return Ok(unavailable()); }
                frames
            } else { vec![] };
            let dialog = app.dialog().clone();
            let failed = || CommandResult::Refused { message_key: "product.textSave".into() };
            let path = match tauri::async_runtime::spawn_blocking(move || {
                dialog
                    .file()
                    .add_filter("ZIP", &["zip"])
                    .set_file_name(diagnostics::default_file_name())
                    .blocking_save_file()
            }).await {
                Ok(Some(file)) => match file.into_path() {
                    Ok(path) => path,
                    Err(_) => return Ok(failed()),
                },
                Ok(None) => return Ok(CommandResult::Unchanged),
                Err(_) => return Ok(failed()),
            };
            let package = diagnostics::Package::collect(&shared.workbench.lock().unwrap());
            let version = lizzie_core::version::display_version(&app.package_info().version);
            let destination = path.clone();
            let attached = !frames.is_empty();
            match tauri::async_runtime::spawn_blocking(move || package.write(&destination, selection, &version, &frames)).await {
                Ok(Ok(())) => (),
                Ok(Err(e)) if attached && e.kind() == std::io::ErrorKind::InvalidData => return Ok(unavailable()),
                _ => return Ok(failed()),
            }
            shared.log.info(Notice::Exported);
            Ok(CommandResult::Exported {
                path: path.to_string_lossy().into_owned(),
            })
        }
        Command::ToggleAnalysis => {
            let done = shared.workbench.lock().unwrap().toggle_analysis()?;
            Ok(changed(&app, &shared, done))
        }
        Command::HoldAnalysis { held } => {
            let done = shared.workbench.lock().unwrap().hold_analysis(held);
            Ok(changed(&app, &shared, done))
        }
        Command::ClearAnalysisCache { scope } => {
            open_record!(shared, record).clear_analysis_cache(scope);
            Ok(changed(&app, &shared, true))
        }
        Command::ClearAnalysisInfo { scope } => {
            open_record!(shared, record).clear_analysis_info(scope);
            Ok(changed(&app, &shared, true))
        }
        Command::RefreshCurrentMove => {
            open_record!(shared, record).refresh_current_move();
            Ok(changed(&app, &shared, true))
        }
        Command::SwitchEngine { index } => {
            let done = shared.workbench.lock().unwrap().switch_engine(index)?;
            Ok(changed(&app, &shared, done))
        }
        Command::RestartEngine => {
            let done = shared.workbench.lock().unwrap().restart_engine()?;
            Ok(changed(&app, &shared, done))
        }
        Command::ShutdownEngines { scope } => {
            let done = shared.workbench.lock().unwrap().shutdown_engines(scope);
            Ok(changed(&app, &shared, done))
        }
        Command::DisconnectZhizi => {
            let outcome = shared.workbench.lock().unwrap().disconnect_zhizi();
            if outcome == lizzie_core::api::ZhiziConnection::Busy {
                return Ok(CommandResult::Refused { message_key: lizzie_core::workbench::ZHIZI_BUSY.into() });
            }
            Ok(changed(&app, &shared, true))
        }
        Command::ApplyLayout { id } => {
            let done = shared.workbench.lock().unwrap().apply_layout(id)?;
            // Applying a custom layout that restores its windows places them again, also when
            // it was already current; windows that cannot be placed leave it applied (a notice).
            independent::restore(&app, &shared);
            Ok(changed(&app, &shared, done))
        }
        Command::SaveLayouts { draft } => {
            let done = shared.workbench.lock().unwrap().save_layouts(draft)?;
            independent::restore(&app, &shared);
            Ok(changed(&app, &shared, done))
        }
        Command::SaveLayoutAs { name, definition, apply } => {
            let done = shared.workbench.lock().unwrap().save_layout_as(name, definition, apply)?;
            Ok(changed(&app, &shared, done))
        }
        Command::RestoreBuiltInLayout { format } => {
            let done = shared.workbench.lock().unwrap().restore_built_in_layout(format)?;
            Ok(changed(&app, &shared, done))
        }
        Command::ChooseFloatBoardMode { item } => {
            let done = shared.workbench.lock().unwrap().choose_float_board_mode(item)?;
            Ok(changed(&app, &shared, done))
        }
        Command::ToggleIndependentBoard { board } => {
            let done = shared.workbench.lock().unwrap().toggle_independent_board(board)?;
            Ok(changed(&app, &shared, done))
        }
        Command::CloseIndependentBoard { board } => {
            let done = independent::close(&app, &shared, board)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetLayoutPanels { panels } => {
            let done = shared.workbench.lock().unwrap().set_layout_panels(panels)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SwitchSecondaryEngine { index } => {
            let done = shared.workbench.lock().unwrap().switch_secondary_engine(index)?;
            Ok(changed(&app, &shared, done))
        }
        Command::RestartSecondaryEngine => {
            let done = shared.workbench.lock().unwrap().restart_secondary_engine()?;
            Ok(changed(&app, &shared, done))
        }
        Command::ShutdownSecondaryEngine => {
            let done = shared.workbench.lock().unwrap().shutdown_secondary_engine();
            Ok(changed(&app, &shared, done))
        }
        Command::SetEngineCategoryOrder { order } => {
            let done = shared.workbench.lock().unwrap().set_engine_category_order(order)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SaveEngineSettings { engines, startup } => {
            let done = shared
                .workbench
                .lock()
                .unwrap()
                .save_engine_settings(engines, startup)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetAnalysisSettings { settings } => {
            let done = shared.workbench.lock().unwrap().set_analysis_settings(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SaveInitSettings { display, analysis } => {
            let done = shared.workbench.lock().unwrap().save_init_settings(display, analysis)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetKomi { komi } => {
            let result = open_record!(shared, record).set_komi(komi);
            match result {
                Err(error) if error.message == "WholeGameAnalysis.conflict.analysis" =>
                    Ok(changed_refused(&app, &shared, error.message)),
                other => Ok(changed(&app, &shared, other?)),
            }
        }
        Command::SetDrawBias { value } => {
            let done = open_record!(shared, record).set_draw_bias(value);
            Ok(changed(&app, &shared, done))
        }
        Command::SetKataRules { rules, komi, rule_set, auto_load } => {
            let result = open_record!(shared, record).set_kata_rules(&rules, komi, rule_set.as_deref(), auto_load)?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::SaveStartupRules { rule_set } => {
            let result = shared.workbench.lock().unwrap().save_startup_rules(rule_set.as_deref())?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::SetKataParam { param, enabled, value } => {
            let refused = shared.workbench.lock().unwrap().set_kata_param(param, enabled, value)?;
            publish(&app, &shared);
            Ok(refused.map_or(CommandResult::Done, |key| CommandResult::Refused { message_key: key.to_string() }))
        }
        Command::SetKataPdaSide { side } => {
            let refused = shared.workbench.lock().unwrap().set_kata_pda_side(side)?;
            publish(&app, &shared);
            Ok(refused.map_or(CommandResult::Done, |key| CommandResult::Refused { message_key: key.to_string() }))
        }
        Command::SaveKataEngineParams { params } => {
            let refused = shared.workbench.lock().unwrap().save_kata_engine_params(params)?;
            publish(&app, &shared);
            Ok(refused.map_or(CommandResult::Done, |key| CommandResult::Refused { message_key: key.to_string() }))
        }
        Command::SetKataParamShown { param, shown } => {
            let done = shared.workbench.lock().unwrap().set_kata_param_shown(param, shown)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SearchThreads { op } => {
            let result = shared.workbench.lock().unwrap().search_threads(op)?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::SaveLeelaEngineOptions { options } => {
            let refused = shared.workbench.lock().unwrap().save_leela_engine_options(options)?;
            publish(&app, &shared);
            Ok(refused.map_or(CommandResult::Done, |key| CommandResult::Refused { message_key: key.to_string() }))
        }
        Command::SaveCustomPda { settings } => {
            let refused = shared.workbench.lock().unwrap().save_custom_pda(settings)?;
            publish(&app, &shared);
            Ok(refused.map_or(CommandResult::Done, |key| CommandResult::Refused { message_key: key.to_string() }))
        }
        Command::SetPriorityPoint { point } => {
            let done = open_record!(shared, record).set_priority_point(point)?;
            Ok(changed(&app, &shared, done))
        }
        Command::ClearPriorityPoints => {
            let done = open_record!(shared, record).clear_priority_points()?;
            Ok(changed(&app, &shared, done))
        }
        Command::SendGtpCommand { command } => {
            let refused = shared.workbench.lock().unwrap().send_gtp(&command)?;
            publish(&app, &shared);
            Ok(match refused {
                None => CommandResult::Done,
                Some("") => CommandResult::Unchanged,
                Some(key) => CommandResult::Refused {
                    message_key: key.to_string(),
                },
            })
        }
        Command::SetConsoleVisible { visible } => {
            shared.workbench.lock().unwrap().set_console_visible(visible);
            Ok(CommandResult::Done)
        }
        Command::SetFullTrace { enabled, scopes } => {
            let done = shared.workbench.lock().unwrap().set_full_trace(enabled, scopes)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetLogging { settings } => {
            let done = shared.workbench.lock().unwrap().set_logging(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetQuickLinks { settings } => {
            let done = shared.workbench.lock().unwrap().set_quick_links(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::LaunchQuickLink { index } => {
            let result = shared.workbench.lock().unwrap().launch_quick_link(index as usize);
            publish(&app, &shared);
            Ok(result)
        }
        Command::ChooseQuickLinkProgram { title, filter_name } => {
            let dialog = app.dialog().clone();
            let picked = tauri::async_runtime::spawn_blocking(move || {
                let builder = dialog.file().set_title(title);
                // OtherPrograms.getEngineLine: Windows lists programs only; elsewhere any file.
                let builder = if cfg!(windows) { builder.add_filter(filter_name, &["jar", "exe", "bat"]) } else { builder };
                builder.blocking_pick_file()
            })
            .await
            .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
            Ok(match picked.and_then(|p| p.into_path().ok()) {
                Some(path) => CommandResult::QuickLinkProgramChosen { program: lizzie_core::quick_links::QuickLinkProgram::chosen(&path) },
                None => CommandResult::Unchanged,
            })
        }
        Command::SetPonderLimitTips { enabled } => {
            let done = shared.workbench.lock().unwrap().set_ponder_limit_tips(enabled)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetAnalyzeSides { black, white } => {
            let done = shared.workbench.lock().unwrap().set_analyze_sides(black, white);
            Ok(changed(&app, &shared, done))
        }
        Command::AnswerRulesPrompt { prompt, accept } => {
            let done = shared.workbench.lock().unwrap().answer_rules_prompt(prompt, accept);
            Ok(changed(&app, &shared, done))
        }
        Command::ChooseJavaFolder { program } => {
            let dialog = app.dialog().clone();
            let picked = tauri::async_runtime::spawn_blocking(move || {
                let builder = dialog.file();
                let builder = if program {
                    builder
                } else {
                    // Start where Java keeps its settings when one of those folders exists.
                    match java_locations().into_iter().find(|d| d.is_dir()) {
                        Some(dir) => builder.set_directory(dir),
                        None => builder,
                    }
                };
                builder.blocking_pick_folder()
            })
            .await
            .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
            Ok(match picked.and_then(|p| p.into_path().ok()) {
                Some(path) => CommandResult::FolderChosen {
                    path: path.to_string_lossy().into_owned(),
                },
                None => CommandResult::Unchanged,
            })
        }
        Command::PreviewJavaEngines { config_dir, program_dir, previous } => {
            let (request, source) = {
                let mut wb = shared.workbench.lock().unwrap();
                let requested = JavaSource::new(std::path::Path::new(&config_dir), program_dir.as_deref().map(std::path::Path::new))
                    .without_own_program(&own_program_dirs(&app));
                match previous {
                    Some(id) => {
                        let Some(reread) = wb.begin_java_engine_reread(id, &requested) else { return Ok(stale_import()) };
                        reread
                    }
                    None => (wb.begin_java_preview(), requested),
                }
            };
            match read_java_engines(source).await? {
                Ok(batch) => {
                    let mut wb = shared.workbench.lock().unwrap();
                    if !wb.java_preview_current(request) { return Ok(stale_import()); }
                    let preview = wb.refresh_java_engines(batch, previous);
                    Ok(CommandResult::JavaEnginesPreview { preview })
                }
                Err(failure) => Ok(CommandResult::JavaImportFailed { failure }),
            }
        }
        Command::RepairJavaEngines { preview, repair } => {
            let Some(prepare) = shared.workbench.lock().unwrap().java_engine_repair(preview, repair, own_program_dirs(&app)) else {
                return Ok(stale_import());
            };
            let worker = shared.clone();
            tauri::async_runtime::spawn_blocking(move || match prepare() {
                Ok(repair) => worker.workbench.lock().unwrap().finish_java_engine_repair(repair),
                Err(failure) => CommandResult::JavaImportFailed { failure },
            }).await.map_err(|_| ApiError::new(ErrorKind::Unavailable, "Java import worker stopped."))
        }
        Command::PlanJavaEngines { preview, selected, configs } => {
            let Some(plan) = shared.workbench.lock().unwrap().java_engine_selection(preview, &selected, configs) else {
                return Ok(stale_import());
            };
            let prepared = tauri::async_runtime::spawn_blocking(plan).await
                .map_err(|_| ApiError::new(ErrorKind::Unavailable, "Java import worker stopped."))?;
            Ok(shared.workbench.lock().unwrap().finish_java_engine_selection(prepared))
        }
        Command::CancelJavaEngineCopy { plan } => {
            if shared.workbench.lock().unwrap().cancel_selected_engine_copy(plan) { publish(&app, &shared); }
            Ok(CommandResult::Unchanged)
        }
        Command::CheckJavaCredential { preview, choice, kind } => {
            let worker = shared.clone();
            let result = tauri::async_runtime::spawn_blocking(move || worker.workbench.lock().unwrap().check_java_credential(preview, choice, kind))
                .await.map_err(|_| ApiError::new(ErrorKind::Unavailable, "product.jei_store"))?;
            Ok(result.unwrap_or_else(|e| CommandResult::Refused { message_key: e.message }))
        }
        Command::RevokeJavaCredential { preview, token } => {
            shared.workbench.lock().unwrap().revoke_java_credential(preview, token);
            Ok(CommandResult::Unchanged)
        }
        Command::AppendJavaEngines { preview, selected, confirmed, plan, copy_files, credentials } => {
            if !shared.java_imports.begin() {
                return Ok(CommandResult::Refused { message_key: lizzie_core::workbench::IMPORT_STALE.into() });
            }
            let _submission = JavaSubmission { app: &app, shared: &shared, preview };
            let source = {
                let mut wb = shared.workbench.lock().unwrap();
                let Some(stop) = wb.begin_selected_engine_import(preview, plan, &selected) else { return Ok(stale_import()) };
                shared.java_imports.select(plan, stop);
                wb.java_engine_source(preview).expect("reserved preview").clone()
            };
            let copy_plan = copy_files.then_some(plan);
            if copy_files {
                let indices: Vec<_> = selected.iter().map(|choice| choice.index).collect();
                let Some(job) = shared.workbench.lock().unwrap().selected_engine_copy(preview, plan, &indices) else {
                    return Ok(stale_import());
                };
                if !copy_java_files(&app, &shared, job, copy_plan).await? {
                    return Ok(CommandResult::Refused { message_key: IMPORT_COPY_STOPPED.into() });
                }
            }
            let batch = match read_java_engines(source).await? {
                Ok(batch) => batch,
                Err(failure) => return Ok(CommandResult::JavaImportFailed { failure }),
            };
            let worker = shared.clone();
            let result = tauri::async_runtime::spawn_blocking(move || {
                worker.java_imports.publish(&worker.workbench, |wb| {
                    wb.apply_java_engines_with_credentials(preview, &selected, confirmed, copy_plan, batch, &credentials)
                }).unwrap_or(Ok(Err(IMPORT_COPY_STOPPED)))
            }).await.map_err(|_| ApiError::new(ErrorKind::Unavailable, "Java import worker stopped."))??;
            match result {
                Ok(rows) => {
                    publish(&app, &shared);
                    Ok(CommandResult::JavaEnginesAppended { rows })
                }
                Err(key) => Ok(CommandResult::Refused { message_key: key.into() }),
            }
        }
        Command::PreviewJavaImport {
            config_dir,
            program_dir,
        } => {
            let source = JavaSource::new(
                std::path::Path::new(&config_dir),
                program_dir.as_deref().map(std::path::Path::new),
            )
            .without_own_program(&own_program_dirs(&app));
            // Reading stays off the workbench lock and the UI thread.
            let read_app = app.clone();
            let (request, store, inputs) = {
                let mut wb = shared.workbench.lock().unwrap();
                (wb.begin_java_preview(), wb.resource_store(), wb.initial_java_configs())
            };
            let read = tauri::async_runtime::spawn_blocking(move || {
                let mut candidate = java_import::read(&source)?;
                commentary::discover_java_credential(&read_app, &mut candidate);
                cloud_import::discover_java_credentials(&read_app, &mut candidate);
                Ok::<_, lizzie_core::api::ImportFailure>(Workbench::prepare_java_import(candidate, &store, inputs))
            }).await.map_err(|_| ApiError::new(ErrorKind::Unavailable, "Java import worker stopped."))?;
            match read {
                Ok(candidate) => {
                    let mut wb = shared.workbench.lock().unwrap();
                    if !wb.java_preview_current(request) { return Ok(stale_import()); }
                    let preview = wb.preview_prepared_java_import(candidate);
                    Ok(CommandResult::JavaImportPreview { preview })
                }
                Err(failure) => {
                    shared.log.warn(Notice::ImportReadFailed);
                    Ok(CommandResult::JavaImportFailed { failure })
                }
            }
        }
        Command::PlanJavaImportFiles { preview, copy_credentials, configs } => {
            let Some(plan) = shared.workbench.lock().unwrap().java_file_selection(preview, copy_credentials, configs) else {
                return Ok(CommandResult::Refused { message_key: lizzie_core::workbench::IMPORT_STALE.into() });
            };
            let plan = tauri::async_runtime::spawn_blocking(plan).await
                .map_err(|_| ApiError::new(ErrorKind::Unavailable, "Java import worker stopped."))?;
            Ok(shared.workbench.lock().unwrap().finish_java_file_selection(plan))
        }
        Command::ApplyJavaImport {
            preview,
            copy_credentials,
            copy_commentary_key,
            copy_analysis_ssh_password,
            copy_cloud_token,
            copy_cloud_password,
            copy_contribution_credentials,
            copy_quick_link_credentials,
            replace,
            recovery,
            copy_engines,
            file_revision,
        } => {
            if !shared.java_imports.begin() {
                return Ok(CommandResult::Refused { message_key: lizzie_core::workbench::IMPORT_STALE.into() });
            }
            let _submission = JavaSubmission { app: &app, shared: &shared, preview };
            // The engine files are copied first, off the workbench, with progress and a stop;
            // nothing is imported when the copy stops or fails.
            let job = if copy_engines {
                let mut wb = shared.workbench.lock().unwrap();
                if !wb.java_files_current(preview, file_revision, &copy_credentials) { return Ok(stale_import()); }
                wb.java_engine_copy(preview, &copy_credentials)?
            } else { None };
            if let Some(job) = job {
                if !copy_java_files(&app, &shared, job, None).await? {
                    return Ok(CommandResult::Refused { message_key: IMPORT_COPY_STOPPED.into() });
                }
            }
            let (commentary_plan, previous_commentary) = {
                let wb = shared.workbench.lock().unwrap();
                (wb.java_commentary_import(preview), wb.config().commentary.clone())
            };
            // Confirmed SSH and 跑谱贡献 passwords are in place before the imported engines start.
            let ssh_adapter = app.state::<Arc<ssh::Adapter>>().inner().clone();
            let contribution_adapter = app.state::<Arc<contribution::Adapter>>().inner().clone();
            let (staged, contribution_staged) = {
                let (shared, ssh, contribution) = (shared.clone(), ssh_adapter.clone(), contribution_adapter.clone());
                let engines = copy_credentials.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    java_passwords::stage_full_import(&shared.workbench, &ssh, &contribution, preview, &engines,
                        copy_analysis_ssh_password, copy_contribution_credentials)
                })
                .await
                .map_err(|_| ApiError::new(ErrorKind::Unavailable, "Java credential import worker stopped."))??
            };
            let import_app = app.clone();
            let import_shared = shared.clone();
            let result = tauri::async_runtime::spawn_blocking(move || {
                let plan = import_shared.workbench.lock().unwrap().java_cloud_import(preview);
                let cloud_staged = cloud_import::stage(&import_app.state::<Arc<cloud::Adapter>>(), plan, copy_cloud_token, copy_cloud_password)?;
                let mut result = {
                    let mut wb = import_shared.workbench.lock().unwrap();
                    let previous_authenticated = cloud_staged.as_ref().map(|staged| {
                        let s = staged.stage.settings();
                        wb.stage_java_cloud_preferences(preview, s.remember_token, s.remember_password);
                        wb.set_cloud_authenticated(staged.authenticated())
                    });
                    let result = wb.apply_java_import(
                        preview,
                        &copy_credentials,
                        copy_contribution_credentials,
                        copy_quick_link_credentials,
                        replace,
                        recovery.as_ref(),
                    );
                    if !matches!(result, Ok(Ok(_))) {
                        if let Some(previous) = previous_authenticated { wb.set_cloud_authenticated(previous); }
                    }
                    result
                };
                if let Some(staged) = cloud_staged {
                    let adapter = import_app.state::<Arc<cloud::Adapter>>();
                    match &mut result {
                        Ok(Ok(report)) => cloud_import::settle(&adapter, staged, true, Some(report))?,
                        _ => cloud_import::settle(&adapter, staged, false, None)?,
                    }
                }
                result
            }).await.unwrap_or_else(|_| Err(ApiError::new(ErrorKind::Unavailable, "Java cloud import worker stopped.")));
            let mut report = match result {
                Ok(Ok(report)) => report,
                failed => {
                    let (ssh, contribution) = (ssh_adapter.clone(), contribution_adapter.clone());
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        contribution.unstage_import(contribution_staged);
                        ssh.unstage_import(staged);
                    })
                    .await;
                    return match failed {
                        Err(e) => {
                            shared.log.warn(Notice::ImportFailed);
                            Err(e)
                        }
                        Ok(Err(key)) => {
                            publish(&app, &shared);
                            Ok(CommandResult::Refused { message_key: key.to_string() })
                        }
                        Ok(Ok(_)) => unreachable!(),
                    };
                }
            };
            staged.report(&mut report);
            contribution_staged.report(&mut report);
            let commentary_changed = shared.workbench.lock().unwrap().config().commentary != previous_commentary;
            let import_app = app.clone(); let import_shared = shared.clone();
            report = tauri::async_runtime::spawn_blocking(move || {
                if commentary_changed || commentary_plan.is_some() { commentary::imported_settings(&import_app); }
                if copy_commentary_key {
                    if let Some(plan) = commentary_plan { commentary::copy_java_credential(&import_app, &import_shared, &plan, &mut report); }
                }
                commentary::push_facts(&import_app, &import_shared);
                report
            }).await.map_err(|_| ApiError::new(ErrorKind::Unavailable, "Java credential import worker stopped."))?;
            // Every credential copy is settled: the log gets the report the user sees.
            shared.workbench.lock().unwrap().log_java_import(&report);
            publish(&app, &shared);
            Ok(CommandResult::JavaImported { report })
        }
        Command::CancelJavaImportCopy => {
            if shared.workbench.lock().unwrap().cancel_java_engine_copy() {
                publish(&app, &shared);
            }
            Ok(CommandResult::Unchanged)
        }
        Command::Resource { op } => resources::dispatch(app, shared, op).await,
        Command::Tuning { op } => tuning::dispatch(app, shared, op, chooser_owner).await,
        Command::Edit { op } => {
            let result = open_record!(shared, record).edit(op)?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::Fox { op } => {
            let result = shared.workbench.lock().unwrap().fox(op)?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::Game { op } => {
            let result = open_record!(shared, record).game(op)?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::Match { op } => {
            let result = open_record!(shared, record).engine_match(op)?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::OpeningLibrary { op } => {
            let result = shared.workbench.lock().unwrap().opening_library(op)?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::HumanSl { op } => {
            let result = open_record!(shared, record).human_sl(op)?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::Tsumego {
            op: TsumegoCommand::ExportProblemSgf { suggested_name },
        } => output::export_tsumego_problem(&app, &shared, suggested_name, record).await,
        Command::Tsumego {
            op: TsumegoCommand::ExportProblemSgfTo { path },
        } => output::start_export_tsumego_problem(&app, &shared, &path, record),
        Command::Tsumego { op } => {
            let number = position.is_some() && matches!(op,
                TsumegoCommand::SetFrameSettings { .. } | TsumegoCommand::SetProofThreats { .. }
                | TsumegoCommand::SetStudyDepth { .. } | TsumegoCommand::SetStudyKomi { .. }
                | TsumegoCommand::ResetStudyKomi);
            let result = {
                let mut wb = open_record!(shared, record);
                if position.is_some_and(|p| !p.matches(&wb)) {
                    return Ok(CommandResult::Unchanged);
                }
                wb.tsumego(op)?
            };
            let published = publish_view(&app, &shared);
            if number && matches!(result, CommandResult::Done | CommandResult::TsumegoFrameApplied { .. }) {
                receipt.number_view = published;
            }
            Ok(result)
        }
        Command::ReadBoard { op } => {
            // The simplified helper's font follows the main display. Querying the window can
            // wait for the UI thread, so do it before taking the workbench lock.
            let scale = if matches!(op, lizzie_core::api::ReadBoardCommand::Open) {
                app.get_webview_window("main").and_then(|w| w.scale_factor().ok())
            } else {
                None
            };
            let capture = matches!(op, lizzie_core::api::ReadBoardCommand::Capture { .. });
            let (result, install, save) = {
                let mut wb = shared.workbench.lock().unwrap();
                if let Some(scale) = scale {
                    wb.set_readboard_display_scale(scale);
                }
                let result = wb.readboard(op)?;
                let save = if capture && matches!(result, CommandResult::Done) { wb.capture_save() } else { None };
                (result, wb.take_readboard_install(), save)
            };
            if let Some(save) = save {
                let shared = shared.clone();
                let app = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let mut next = Some(save);
                    while let Some(job) = next {
                        let saved = job.write().is_ok();
                        next = shared.workbench.lock().unwrap().finish_capture_save(job, saved);
                    }
                    publish(&app, &shared);
                });
            }
            if let Some(install) = install {
                readboard::install_update(app.clone(), shared.clone(), install);
            }
            let published = publish_view(&app, &shared);
            if capture && matches!(result, CommandResult::Done) {
                receipt.capture_view = published;
            }
            Ok(result)
        }
        Command::Strength { op } => {
            // A phases preview only answers the dialog's draft; it changes nothing to publish.
            let preview = matches!(op, lizzie_core::api::StrengthCommand::PreviewPhases { .. });
            let result = open_record!(shared, record).strength(op)?;
            if !preview {
                publish(&app, &shared);
            }
            Ok(result)
        }
        Command::WebBoard { op: WebBoardCommand::Start } => Ok(web_board::start(&app, &shared)),
        Command::WebBoard { op: WebBoardCommand::Stop } => Ok(web_board::stop(&app, &shared)),
        Command::Update { op } => update::dispatch(&app, &shared, op),
        Command::WebBoard { op } => {
            let result = shared.workbench.lock().unwrap().web_board(op)?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::Online { op } => {
            let result = shared.workbench.lock().unwrap().online(op)?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::Commentary { op } => {
            let opened = matches!(&op, lizzie_core::api::CommentaryCommand::Open);
            let closed = matches!(&op, lizzie_core::api::CommentaryCommand::Close);
            let result = open_record!(shared, record).commentary(op)?;
            publish(&app, &shared);
            if closed { commentary::closed(&app, &shared); }
            if opened {
                tauri::async_runtime::spawn_blocking(move || commentary::opened(&app, &shared))
                    .await.map_err(|_| ApiError::new(ErrorKind::Unavailable, "Teacher.error.generic"))?;
            }
            Ok(result)
        }
        Command::FoxKifu { op } => {
            let result = shared.workbench.lock().unwrap().fox_kifu(op)?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::TencentKifu { op } => {
            let result = shared.workbench.lock().unwrap().tencent_kifu(op)?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::OgsKifu { op } => {
            let result = shared.workbench.lock().unwrap().ogs_kifu(op)?;
            publish(&app, &shared);
            Ok(result)
        }
        Command::CommentaryConnection { op } => {
            tauri::async_runtime::spawn_blocking(move || commentary::dispatch(&app, &shared, op))
                .await.map_err(|_| ApiError::new(ErrorKind::Unavailable, "Teacher.error.generic"))?
        }
        Command::ChooseJavaFile { title } | Command::SshCredential { op: SshCredentialCommand::ChooseKeyFile { title } } => {
            let dialog = app.dialog().clone();
            let picked = tauri::async_runtime::spawn_blocking(move || dialog.file().set_title(title).blocking_pick_file())
                .await
                .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
            Ok(match picked.and_then(|p| p.into_path().ok()) {
                Some(path) => CommandResult::FileChosen { path: path.to_string_lossy().into_owned() },
                None => CommandResult::Unchanged,
            })
        }
        Command::SshCredential { op } => {
            let adapter = app.state::<Arc<ssh::Adapter>>().inner().clone();
            tauri::async_runtime::spawn_blocking(move || ssh::dispatch(&adapter, op))
                .await
                .map_err(|_| ApiError::new(ErrorKind::Unavailable, "SSH credential worker stopped."))?
        }
        Command::Contribution { op: ContributionCommand::ChooseFile { title, .. } } => {
            let dialog = app.dialog().clone();
            let picked = tauri::async_runtime::spawn_blocking(move || {
                dialog.file().set_title(title).blocking_pick_file()
            })
            .await
            .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
            Ok(match picked.and_then(|p| p.into_path().ok()) {
                Some(path) => CommandResult::FileChosen {
                    path: path.to_string_lossy().into_owned(),
                },
                None => CommandResult::Unchanged,
            })
        }
        Command::Contribution { op } => {
            let adapter = app.state::<Arc<contribution::Adapter>>().inner().clone();
            let app = app.clone();
            let shared = shared.clone();
            tauri::async_runtime::spawn_blocking(move || {
                contribution::dispatch(&app, &shared, &adapter, op)
            })
            .await
            .map_err(|_| ApiError::new(ErrorKind::Unavailable, "Contribution worker stopped."))?
        }
        Command::SetEditSettings { settings } => {
            let done = shared.workbench.lock().unwrap().set_edit_settings(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::ClickReview { point } => Ok(CommandResult::ClickReview {
            review: shared.workbench.lock().unwrap().click_review(point),
        }),
        Command::InspectMatchRules => Ok(shared.workbench.lock().unwrap().inspect_match_rules()),
        Command::SetAppearanceSettings { settings, theme } => {
            let done = shared.workbench.lock().unwrap().set_appearance_settings(settings, *theme)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetFrameFontSize { size } => {
            let done = shared.workbench.lock().unwrap().set_frame_font_size(size)?;
            Ok(changed(&app, &shared, done))
        }
        Command::AddTheme { name } => {
            // ConfigDialog2.java:4463-4469: a taken name shows Java's duplicate message.
            Ok(if shared.workbench.lock().unwrap().add_theme(&name)? {
                CommandResult::Done
            } else {
                CommandResult::Refused { message_key: "ConfigDialog2.duplicateThemeName".into() }
            })
        }
        Command::DeleteTheme { name } => {
            // ConfigDialog2.java:4423-4427: keep the dialog open and show Java's failure text.
            Ok(match shared.workbench.lock().unwrap().delete_theme(&name) {
                Ok(()) => CommandResult::Done,
                Err(_) => CommandResult::Refused { message_key: "ConfigDialog2.deleteThemeFailed".into() },
            })
        }
        Command::SetDisplaySettings { settings } => {
            let done = shared.workbench.lock().unwrap().set_display_settings(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::TogglePanel { panel } => {
            let done = shared.workbench.lock().unwrap().toggle_panel(panel)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetPanelSettings { settings } => {
            let done = shared.workbench.lock().unwrap().set_panel_settings(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetBigWinrate { style, on_top } => {
            let done = shared.workbench.lock().unwrap().set_big_winrate(style, on_top)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetPanelSizes { sizes } => {
            let done = shared.workbench.lock().unwrap().set_panel_sizes(sizes)?;
            Ok(changed(&app, &shared, done))
        }
        Command::NudgeBoardPosition { delta } => {
            let done = shared.workbench.lock().unwrap().nudge_board_position(delta)?;
            Ok(changed(&app, &shared, done))
        }
        Command::RestoreDefaultPanelSizes => {
            let done = shared.workbench.lock().unwrap().restore_default_panel_sizes()?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetPanelArrangement { arrangement } => {
            let done = shared.workbench.lock().unwrap().set_panel_arrangement(arrangement)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetBottomToolbar { mode } => {
            let done = shared.workbench.lock().unwrap().set_bottom_toolbar(mode)?;
            Ok(changed(&app, &shared, done))
        }
        Command::ToggleRawNet => {
            let done = shared.workbench.lock().unwrap().toggle_raw_net();
            Ok(changed(&app, &shared, done))
        }
        Command::StopRawNet => {
            let done = shared.workbench.lock().unwrap().stop_raw_net();
            Ok(changed(&app, &shared, done))
        }
        Command::SetKataEstimate { mode } => {
            let done = shared.workbench.lock().unwrap().set_kata_estimate(mode)?;
            Ok(changed(&app, &shared, done))
        }
        Command::ToggleKataEstimate => {
            let done = shared.workbench.lock().unwrap().toggle_kata_estimate()?;
            Ok(changed(&app, &shared, done))
        }
        Command::Score { op } => {
            let done = open_record!(shared, record).score(op)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetAutoQuickAnalyze { enabled } => {
            let done = shared.workbench.lock().unwrap().set_auto_quick_analyze(enabled)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetLoadSgfLast { enabled } => {
            let done = shared.workbench.lock().unwrap().set_load_sgf_last(enabled)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SaveAnalysisEngineSettings {
            settings,
            shown_command,
            edited,
        } => {
            let saved =
                shared
                    .workbench
                    .lock()
                    .unwrap()
                    .save_analysis_engine_settings(settings, &shown_command, edited)?;
            Ok(match saved {
                Ok(done) => changed(&app, &shared, done),
                Err(key) => CommandResult::Refused {
                    message_key: key.to_string(),
                },
            })
        }
        Command::GenerateAnalysisCommand { engine } => {
            let generated = shared.workbench.lock().unwrap().generate_analysis_command(engine.as_deref());
            Ok(match generated {
                Ok(made) => CommandResult::AnalysisCommand {
                    command: made.command,
                    generated_config: made.created_config,
                    unchecked_config: made.unchecked_config,
                },
                Err(key) => CommandResult::Refused {
                    message_key: key.to_string(),
                },
            })
        }
        Command::SetQuickModelEnabled { enabled } => {
            let done = shared.workbench.lock().unwrap().set_quick_model_enabled(enabled)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetProblemList { settings } => {
            let done = shared.workbench.lock().unwrap().set_problem_list(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::JumpToProblemMove { node } => {
            let done = open_record!(shared, record).jump_to_problem_move(node)?;
            Ok(changed(&app, &shared, done))
        }
        Command::StartFlashAnalysis { target } => {
            let started = open_record!(shared, record).start_flash_analysis(target)?;
            Ok(match started {
                Ok(done) => changed(&app, &shared, done),
                Err(message_key) => changed_refused(&app, &shared, message_key),
            })
        }
        Command::CancelFlashAnalysis => {
            let done = shared.workbench.lock().unwrap().cancel_flash_analysis();
            Ok(changed(&app, &shared, done))
        }
        Command::RedoFlashAnalysis => {
            let started = open_record!(shared, record).redo_flash_analysis()?;
            Ok(match started {
                Ok(done) => changed(&app, &shared, done),
                Err(message_key) => changed_refused(&app, &shared, message_key),
            })
        }
        Command::Region { op } => {
            let done = open_record!(shared, record).region(op)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetRegionSettings { settings } => {
            let done = shared.workbench.lock().unwrap().set_region_settings(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::Tracking { op } => {
            let done = open_record!(shared, record).tracking(op)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetTrackingSettings { settings } => {
            let done = shared.workbench.lock().unwrap().set_tracking_settings(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::StartAutoAnalysis { settings } => {
            let result = open_record!(shared, record).start_auto_analysis(settings)?;
            Ok(match result {
                Ok(done) => changed(&app, &shared, done),
                Err(key) => changed_refused(&app, &shared, key.into()),
            })
        }
        Command::StopAutoAnalysis => {
            let done = shared.workbench.lock().unwrap().stop_auto_analysis();
            Ok(changed(&app, &shared, done))
        }
        Command::AnswerAutoAnalysisDiff { accept } => {
            let done = shared.workbench.lock().unwrap().answer_auto_analysis_diff(accept);
            Ok(changed(&app, &shared, done))
        }
        Command::SaveAutoAnalysisSettings { settings } => {
            let refusal = shared.workbench.lock().unwrap().save_auto_analysis_settings(settings)?;
            Ok(match refusal {
                Some(key) => CommandResult::Refused { message_key: key.into() },
                None => changed(&app, &shared, true),
            })
        }
        Command::DismissAutoAnalysisTip { never_again } => {
            let done = shared.workbench.lock().unwrap().dismiss_auto_analysis_tip(never_again)?;
            Ok(changed(&app, &shared, done))
        }
        Command::StartWholeGameAnalysis { visits } => {
            let started = open_record!(shared, record).start_whole_game_analysis(visits)?;
            Ok(match started {
                Ok(done) => changed(&app, &shared, done),
                Err(message_key) => changed_refused(&app, &shared, message_key),
            })
        }
        Command::PauseWholeGameAnalysis => {
            let done = shared.workbench.lock().unwrap().pause_whole_game_analysis();
            Ok(changed(&app, &shared, done))
        }
        Command::ResumeWholeGameAnalysis => {
            let done = shared.workbench.lock().unwrap().resume_whole_game_analysis();
            Ok(changed(&app, &shared, done))
        }
        Command::StopWholeGameAnalysis => {
            let done = shared.workbench.lock().unwrap().stop_whole_game_analysis();
            Ok(changed(&app, &shared, done))
        }
        Command::EstimateWholeGameAnalysis { visits } => {
            let millis = shared.workbench.lock().unwrap().estimate_whole_game_analysis(visits);
            Ok(CommandResult::WholeGameEstimate { millis })
        }
        Command::Hawkeye { op } => {
            let done = shared.workbench.lock().unwrap().hawkeye(op)?;
            Ok(changed(&app, &shared, done))
        }
        Command::Batch { op: BatchCommand::Choose { mode } } => {
            let paths = choose_records(&app, &shared).await?;
            if paths.is_empty() {
                return Ok(CommandResult::Unchanged);
            }
            let open = BatchCommand::Open { mode, paths, source: OpenSource::Chooser };
            let result = shared.workbench.lock().unwrap().batch_command(open)?;
            Ok(batch_result(&app, &shared, result))
        }
        Command::Batch { op: BatchCommand::AddFiles } => {
            let paths = choose_records(&app, &shared).await?;
            let done = shared.workbench.lock().unwrap().add_batch_files(paths);
            Ok(changed(&app, &shared, done))
        }
        Command::Batch { op } => {
            let result = shared.workbench.lock().unwrap().batch_command(op)?;
            Ok(batch_result(&app, &shared, result))
        }
        Command::SetHawkeyeSettings { settings } => {
            let done = shared.workbench.lock().unwrap().set_hawkeye_settings(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetCaptureSettings { settings } => {
            let done = shared.workbench.lock().unwrap().set_capture_settings(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetCaptureSensitivity { sensitivity } => {
            let done = shared.workbench.lock().unwrap().set_capture_sensitivity(sensitivity)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetCaptureHideMainWindow { hide } => {
            let done = shared.workbench.lock().unwrap().set_capture_hide_main_window(hide)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetTsumegoButtonShown { shown } => {
            let done = shared.workbench.lock().unwrap().set_tsumego_button_shown(shown)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetTopToolbarSettings { settings } => {
            let done = shared.workbench.lock().unwrap().set_top_toolbar_settings(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::SetBottomButtons { settings } => {
            let done = shared.workbench.lock().unwrap().set_bottom_buttons(settings)?;
            Ok(changed(&app, &shared, done))
        }
        Command::ExportTable { rows } => export_table(&app, rows).await,
    }
}

/// 导出为xls (`MoveListFrame` export listener, `Utils.exportTable`): Java's chooser has no title
/// and only the `(*.xls)` filter; the file is replaced without asking and a name containing
/// `.xlsx` writes nothing.
async fn export_table(app: &AppHandle, rows: Vec<Vec<String>>) -> Result<CommandResult, ApiError> {
    let dialog = app.dialog().clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        dialog.file().add_filter("(*.xls)", &["xls"]).blocking_save_file()
    })
    .await
    .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?;
    let Some(chosen) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(CommandResult::Unchanged);
    };
    let Some(path) = formats::table::xls_target(&chosen.to_string_lossy()) else {
        return Ok(CommandResult::Unchanged);
    };
    let bytes = formats::table::encode(&rows, formats::table::NEWLINE);
    Ok(match std::fs::write(&path, bytes) {
        Ok(()) => CommandResult::Exported { path },
        Err(e) => CommandResult::ExportFailed {
            path,
            detail: e.to_string(),
        },
    })
}

/// A refusal after which state may still have changed (a quick analysis handed over, a range
/// saved): the view is published and the refusal answered.
fn changed_refused(app: &AppHandle, shared: &State, message_key: String) -> CommandResult {
    changed(app, shared, true);
    CommandResult::Refused { message_key }
}

fn stale_import() -> CommandResult {
    CommandResult::Refused { message_key: lizzie_core::workbench::IMPORT_STALE.into() }
}

async fn copy_java_files(app: &AppHandle, shared: &State, job: lizzie_core::workbench::EngineCopyJob, plan: Option<u64>) -> Result<bool, ApiError> {
    publish(app, shared);
    let preview = job.preview;
    let (copy_app, copy_shared) = (app.clone(), shared.clone());
    let staged = tauri::async_runtime::spawn_blocking(move || {
        let mut last = None;
        job.run_named(|object, done, total| {
            if last.is_none_or(|time: Instant| time.elapsed() >= Duration::from_millis(120)) || done == total {
                if copy_shared.workbench.lock().unwrap().java_engine_copy_progress(preview, plan, object, done) {
                    publish(&copy_app, &copy_shared);
                }
                last = Some(Instant::now());
            }
        })
    }).await.unwrap_or_else(|_| Err(lizzie_core::resources::ResourceError::Invalid("Java engine copy worker stopped.".into())));
    let finished = match plan {
        Some(id) => shared.workbench.lock().unwrap().finish_selected_engine_copy(id, staged),
        None => shared.workbench.lock().unwrap().finish_java_engine_copy(preview, staged),
    };
    publish(app, shared);
    finished
}
async fn read_java_engines(source: JavaSource) -> Result<Result<java_import::EngineBatch, lizzie_core::api::ImportFailure>, ApiError> {
    tauri::async_runtime::spawn_blocking(move || java_import::read_engines(&source)).await
        .map_err(|_| ApiError::new(ErrorKind::Unavailable, "Java import worker stopped."))
}

/// Java's conventional work directories on this system (`WorkDirectoryResolver`; `user.home` is
/// `HOME`, on Windows `USERPROFILE`).
fn java_locations() -> Vec<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        java_import::conventional_dirs(
            var("USERPROFILE").as_deref(),
            var("PUBLIC").as_deref(),
            var("PROGRAMDATA").as_deref(),
        )
    } else {
        java_import::conventional_dirs(var("HOME").as_deref(), None, None)
    }
}

/// This product's own program and app folders, never a LizzieYzy Next (Java) program folder: the
/// executable's folder, the macOS app holding it and the bundled resources.
fn own_program_dirs(app: &AppHandle) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(std::path::Path::to_path_buf)) {
        if let Some(bundle) = dir.ancestors().find(|a| a.extension().is_some_and(|e| e == "app")) {
            dirs.push(bundle.to_path_buf());
        }
        dirs.push(dir);
    }
    if let Ok(dir) = app.path().resource_dir() {
        dirs.push(dir);
    }
    dirs
}

/// GtpConsolePane: console lines after `since` (0 = everything kept).
#[tauri::command]
fn engine_console(state: tauri::State<'_, State>, since: u64) -> Vec<ConsoleLineView> {
    state.workbench.lock().unwrap().console_since(since)
}

/// 规则面板: the rule set its rules and komi are (`Workbench::rule_set_of`).
#[tauri::command]
fn rule_set_of(state: tauri::State<'_, State>, rules: String, komi: f64) -> Option<String> {
    state.workbench.lock().unwrap().rule_set_of(&rules, komi).map(str::to_string)
}

/// 引擎列表: whether a (possibly unsaved) entry runs on another host, and the program, weights and
/// config it names when it is a local KataGo engine (`command_line::read_command`). Reads nothing
/// else.
#[tauri::command]
fn read_engine_command(
    profile: lizzie_core::engine::profile::EngineProfile,
) -> lizzie_core::engine::command_line::CommandReading {
    lizzie_core::engine::command_line::read_command(&profile)
}

/// 引擎列表's 程序 / 权重 / 配置 lists: `command` with only the value of `file` replaced by `path`
/// (`command_line::replace_file`). An error is the product text key of why it stays as it was.
#[tauri::command]
fn replace_command_file(command: String, file: lizzie_core::engine::command_line::CommandFile, path: String) -> Result<String, String> {
    use lizzie_core::engine::command_line::{replace_file, ReplaceError};
    replace_file(&command, file, &path).map_err(|e| {
        match e {
            ReplaceError::NotFound => "commandFileMissing",
            ReplaceError::Unrepresentable => "commandFileUnquotable",
        }
        .to_string()
    })
}

/// The system engines start on, for the packaged engines' minimum macOS and Windows NVIDIA runtime. Acceptance builds can
/// stand in another one with `LIZZIEYZY_TAURI_HOST_SYSTEM` (`macos 12.7.6`): the refusal on too
/// old a Mac cannot be reached on the machines acceptance runs on.
fn host_system() -> lizzie_core::engine::diagnosis::HostSystem {
    #[cfg(feature = "acceptance")]
    if let Ok(value) = std::env::var("LIZZIEYZY_TAURI_HOST_SYSTEM") {
        let (os, version) = value.split_once(' ').unwrap_or((&value, ""));
        let mut host = lizzie_core::engine::diagnosis::HostSystem::detect(&lizzie_core::resources::StdProbe::default(), os);
        host.version = (!version.is_empty()).then(|| version.into());
        return host;
    }
    lizzie_core::engine::diagnosis::HostSystem::detect(&lizzie_core::resources::StdProbe::default(), std::env::consts::OS)
}

/// Where relative engine paths are looked up, in Java's order: the current directory, then the
/// application's location and up to seven ancestors (`CommandLaunchHelper.collectCandidateRoots`).
fn engine_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        for a in dir.ancestors().take(8) {
            if !roots.iter().any(|r| r == a) {
                roots.push(a.to_path_buf());
            }
        }
    }
    roots
}

#[derive(serde::Serialize)]
struct DesktopReply {
    #[serde(flatten)]
    reply: CommandReply,
    #[serde(flatten)]
    receipt: ViewReceipt,
}

#[derive(Default, serde::Serialize)]
struct ViewReceipt {
    #[serde(rename = "numberView", skip_serializing_if = "Option::is_none")]
    number_view: Option<u64>,
    #[serde(rename = "captureView", skip_serializing_if = "Option::is_none")]
    capture_view: Option<u64>,
}

#[test]
fn desktop_view_receipts_are_optional_and_leave_the_command_reply_flat() {
    let reply = CommandReply { result: CommandResult::Done, replaced: None, other_record: false };
    let mut expected = serde_json::to_value(&reply).unwrap();
    let mut desktop = DesktopReply { reply, receipt: ViewReceipt::default() };
    assert_eq!(serde_json::to_value(&desktop).unwrap(), expected);
    desktop.receipt.number_view = Some(42);
    expected["numberView"] = serde_json::json!(42);
    assert_eq!(serde_json::to_value(&desktop).unwrap(), expected);
    desktop.receipt = ViewReceipt { capture_view: Some(43), ..Default::default() };
    expected = serde_json::to_value(&desktop.reply).unwrap();
    expected["captureView"] = serde_json::json!(43);
    assert_eq!(serde_json::to_value(&desktop).unwrap(), expected);
}

/// `document`: the record the page sent the command for (`dispatch`).
#[tauri::command]
async fn dispatch_command(
    app: AppHandle,
    window: tauri::Window,
    state: tauri::State<'_, State>,
    command: Command,
    document: Option<u64>,
    tool_position: Option<ToolPosition>,
) -> Result<DesktopReply, ApiError> {
    let mut receipt = ViewReceipt::default();
    let reply = dispatch_at(app, state.inner().clone(), command, document, Some(window), tool_position, &mut receipt).await?;
    Ok(DesktopReply { reply, receipt })
}

/// Full view including the variation tree (UI start, reload).
#[tauri::command]
fn workbench_snapshot(state: tauri::State<'_, State>) -> WorkbenchView {
    state.workbench.lock().unwrap().view(true)
}

/// Immutable catalog search does not acquire the workbench lock or read mutable application state.
#[tauri::command]
fn search_functions(query: String, language: lizzie_core::settings::Language) -> Vec<lizzie_core::function_search::FunctionMatch> {
    lizzie_core::function_search::search(&query, language)
}

#[tauri::command]
fn subscribe_workbench(state: tauri::State<'_, State>, webview: tauri::Webview, channel: Channel<WorkbenchView>) -> u64 {
    let mut views = state.views.lock().unwrap();
    views.generation += 1;
    views.sink = Some(ViewSink::new(webview, channel));
    views.generation
}

#[tauri::command]
fn unsubscribe_workbench(state: tauri::State<'_, State>, generation: u64) {
    let mut views = state.views.lock().unwrap();
    if views.generation == generation {
        views.sink = None;
    }
}

/// The program's version as users see it (`next-YYYY-MM-DD.N`): 关于 and the window title.
#[tauri::command]
fn app_version(app: AppHandle) -> String {
    lizzie_core::version::display_version(&app.package_info().version)
}

#[tauri::command]
async fn logs_directory(state: tauri::State<'_, State>) -> Result<LogsStatus, ApiError> {
    let dir = state.workbench.lock().unwrap().storage().logs_dir.clone();
    tauri::async_runtime::spawn_blocking(move || LogsStatus::read(&dir))
        .await
        .map_err(|_| ApiError::new(ErrorKind::Unavailable, "diagnostics worker stopped"))
}

#[tauri::command]
async fn diagnostic_history(
    state: tauri::State<'_, State>, selection: Option<lizzie_core::api::DiagnosticSelection>,
) -> Result<lizzie_core::api::DiagnosticHistory, ApiError> {
    let package = diagnostics::Package::collect(&state.workbench.lock().unwrap());
    tauri::async_runtime::spawn_blocking(move || package.history(selection))
        .await
        .map_err(|_| ApiError::new(ErrorKind::Unavailable, "diagnostics worker stopped"))
}

#[tauri::command]
async fn diagnostic_images(
    state: tauri::State<'_, State>, window: tauri::WebviewWindow, selection: lizzie_core::api::DiagnosticSelection,
    continuation: Option<(String, usize, Vec<u32>)>,
) -> Result<diagnostics::images::Inventory, ()> {
    if !cfg!(windows) || window.label() != "main" { return Err(()); }
    let logs = state.workbench.lock().unwrap().storage().logs_dir.clone();
    tauri::async_runtime::spawn_blocking(move || match continuation {
        None => diagnostics::images::scan(&logs, selection),
        Some((id, target, checked)) => diagnostics::images::turn(&logs, selection, &id, target, &checked),
    }).await.map_err(|_| ())?.map_err(|_| ())
}

#[tauri::command]
async fn diagnostic_image(
    state: tauri::State<'_, State>, window: tauri::WebviewWindow, id: String, index: Option<usize>,
) -> Result<tauri::ipc::Response, ()> {
    if !cfg!(windows) || window.label() != "main" { return Err(()); }
    let logs = state.workbench.lock().unwrap().storage().logs_dir.clone();
    tauri::async_runtime::spawn_blocking(move || match index {
        Some(index) => diagnostics::images::preview(&logs,&id,index),
        None => diagnostics::images::take(&id,None,&[]).map(|_| vec![]),
    }).await.map_err(|_| ())?.map(tauri::ipc::Response::new).map_err(|_| ())
}

#[tauri::command]
fn log_writes_failed(state: tauri::State<'_, State>) -> bool {
    state.log.0.journal_failed()
}

/// Java Overview's full-release action; no caller-provided URL is accepted.
#[tauri::command]
fn open_katago_releases(app: AppHandle) -> Result<(), ApiError> {
    app.opener()
        .open_url("https://github.com/lightvector/KataGo/releases", None::<&str>)
        .map_err(|_| ApiError::new(ErrorKind::Unavailable, "AutoSetup.openBrowserUnsupported"))
}

/// 引擎参数 window's 这里 link (`SetKataEngines.Hint2`): the parameter notes of KataGo's example
/// GTP configuration, at the revision Java links.
#[tauri::command]
fn open_katago_parameter_help(app: AppHandle) -> Result<(), ApiError> {
    app.opener()
        .open_url(
            "https://github.com/lightvector/KataGo/blob/20d34784703c5b4000643d3ccc43bb37d418f3b5/cpp/configs/gtp_example.cfg#L76",
            None::<&str>,
        )
        .map_err(|_| ApiError::new(ErrorKind::Unavailable, "AutoSetup.openBrowserUnsupported"))
}

/// 精析设置's 这里 link (`AnalysisSettings.lblHint2`, opened by `AnalysisSettings.LinkLabel`):
/// KataGo's analysis engine documentation, at the href every Java string bundle carries.
#[tauri::command]
fn open_analysis_engine_docs(app: AppHandle) -> Result<(), ApiError> {
    app.opener()
        .open_url("https://github.com/lightvector/KataGo/blob/master/docs/Analysis_Engine.md", None::<&str>)
        .map_err(|_| ApiError::new(ErrorKind::Unavailable, "AutoSetup.openBrowserUnsupported"))
}

/// The pages 关于's link buttons open (`ConfigDialog2.createUnifiedAboutHero`), on this product's
/// repository instead of Java's.
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum ProjectPage {
    Home,
    Releases,
    Issues,
}

/// 关于's 项目主页 / 发布下载 / 问题反馈 in the system browser; no caller-provided URL is accepted.
#[tauri::command]
fn open_project_page(app: AppHandle, page: ProjectPage) -> Result<(), ApiError> {
    let url = match page {
        ProjectPage::Home => "https://github.com/qiyi71w/lizzieyzy-desktop",
        ProjectPage::Releases => "https://github.com/qiyi71w/lizzieyzy-desktop/releases",
        ProjectPage::Issues => "https://github.com/qiyi71w/lizzieyzy-desktop/issues",
    };
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|_| ApiError::new(ErrorKind::Unavailable, "AutoSetup.openBrowserUnsupported"))
}

fn window_placement(window: &tauri::WebviewWindow, previous: Option<WindowPlacement>) -> Option<WindowPlacement> {
    let maximized = window.is_maximized().ok()?;
    if maximized {
        // Java keeps the normal bounds of a maximized window (`noneMax`).
        return previous.map(|p| WindowPlacement { maximized: true, ..p });
    }
    let pos = window.outer_position().ok()?;
    // GTK's native window size can include client-side decorations and shadows on Wayland.
    // Persist the WebKit allocation, which matches the content size accepted at startup.
    #[cfg(target_os = "linux")]
    let size = window
        .as_ref()
        .bounds()
        .ok()?
        .size
        .to_physical::<u32>(window.scale_factor().ok()?);
    #[cfg(not(target_os = "linux"))]
    let size = window.inner_size().ok()?;
    Some(WindowPlacement {
        x: pos.x,
        y: pos.y,
        width: size.width,
        height: size.height,
        maximized: false,
    })
}

/// The main window's configuration with the saved bounds, in logical pixels at the scale of the
/// display the saved position is on (the primary display when it is on none).
#[cfg(target_os = "windows")]
fn restored_config(
    app: &AppHandle,
    config: &tauri::utils::config::WindowConfig,
    p: WindowPlacement,
) -> tauri::utils::config::WindowConfig {
    let scale = app
        .monitor_from_point(f64::from(p.x), f64::from(p.y))
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten())
        .map_or(1.0, |m| m.scale_factor());
    tauri::utils::config::WindowConfig {
        width: f64::from(p.width) / scale,
        height: f64::from(p.height) / scale,
        ..config.clone()
    }
}

/// The main window's bounds at start (`LizzieFrame` constructor): the saved ones, else the
/// configured size centred on the primary display, fitted onto the displays' work areas
/// (`fitWindowBounds`). A window that opened past a work area's edge would put the buttons of
/// its in-window dialogs out of reach, with its own bar covered by the dialog. `None`: the
/// configured size and centring fit as they are.
fn opening_placement(
    app: &AppHandle,
    config: &tauri::utils::config::WindowConfig,
    saved: Option<WindowPlacement>,
) -> Option<WindowPlacement> {
    let monitors = app.available_monitors().unwrap_or_default();
    let areas = work_areas(&monitors);
    if let Some(p) = saved {
        return Some(p.fit(&areas));
    }
    let screen = app.primary_monitor().ok().flatten().or_else(|| monitors.into_iter().next())?;
    let scale = screen.scale_factor();
    let (width, height) = ((config.width * scale).round() as u32, (config.height * scale).round() as u32);
    let (at, size) = (screen.position(), screen.size());
    let centred = WindowPlacement {
        x: at.x + (size.width as i32 - width as i32) / 2,
        y: at.y + (size.height as i32 - height as i32) / 2,
        width,
        height,
        maximized: false,
    };
    let fitted = centred.fit(&areas);
    (fitted != centred).then_some(fitted)
}

/// The work areas (x, y, width, height) of `monitors` in physical pixels, as
/// [`WindowPlacement::fit`] takes them.
pub(crate) fn work_areas(monitors: &[tauri::Monitor]) -> Vec<[i32; 4]> {
    monitors
        .iter()
        .map(|m| {
            let work = m.work_area();
            [work.position.x, work.position.y, work.size.width as i32, work.size.height as i32]
        })
        .collect()
}

/// Window close and application Quit share the same save barrier, the question about finished games
/// that are in no file, the exit automatic save and window persistence (`Lizzie.shutdown`: running saves first, then `saveAutoGame(1)`).
/// Capture placement before the window is destroyed, not in the final RunEvent::Exit.
fn prepare_exit(app: &AppHandle, shared: &Shared) -> bool {
    // Force exit destroys the window first (Java `System.exit`, no automatic save). It must not
    // enter a save barrier whose continuation closes that window, or the application would
    // remain headless.
    if app.get_webview_window("main").is_none() {
        return true;
    }
    if !shared.java_imports.begin_exit() { return false; }
    let mut wb = shared.workbench.lock().unwrap();
    // A change of the 引擎与棋谱文件夹's location is taken back first, a move once the user agreed
    // ([`folder::resolve_exit_folder`]); its end closes the window.
    match wb.folder_exit(false) {
        FolderExit::Free => {}
        FolderExit::Ask => {
            let _ = app.emit_to("main", "exit-folder-move", ());
            return false;
        }
        FolderExit::Wait => {
            shared.close_after_folder.store(true, Ordering::SeqCst);
            return false;
        }
    }
    if wb.has_pending_saves() {
        shared.close_after_saves.store(true, Ordering::SeqCst);
        shared.log.info(Notice::WaitingForSaves);
        return false;
    }
    if !output::exit_games(app, shared, &wb) {
        return false;
    }
    if !output::exit_saved(app, shared, &wb) {
        return false;
    }
    // Do not block the window thread: progress and the automatic-save decision use it.
    // Submission drop requests the close again only after its worker and stage are gone.
    match shared.java_imports.approved_exit() {
        java_submission::ExitStep::WaitForImport => {
            wb.stop_java_import_for_exit();
            return false;
        }
        java_submission::ExitStep::ImportDrained if wb.layout_upgrade_pending() => {
            wb.shutdown_strength();
            return true;
        }
        _ => {}
    }
    if let Some(frame) = app.get_webview_window(SUGGESTIONS_WINDOW) {
        shared.tables.lock().unwrap().capture_frame(&frame);
    }
    if let Some(hawkeye) = app.get_webview_window(HAWKEYE_WINDOW) {
        record_hawkeye(shared, &mut wb, &hawkeye);
    }
    if independent::capture(app, &mut wb).is_err() { shared.log.warn(Notice::WindowFailed); }
    control_panel::capture(app, shared, &mut wb);
    gtp_console::capture(app, shared, &mut wb);
    tsumego_tool::capture(app, shared, &mut wb);
    big_winrate::capture(app, shared, &mut wb);
    persist_ui(app, shared, &mut wb);
    wb.shutdown_strength();
    true
}

/// `Config.persist`: the main window's placement, the 独立选点列表's last placement and the main
/// 选点列表's column widths. Java writes it on exit and whenever the frame closes
/// (`LizzieFrame.toggleBestMoves`).
fn persist_ui(app: &AppHandle, shared: &Shared, wb: &mut Workbench) {
    let placement = app
        .get_webview_window("main")
        .and_then(|w| window_placement(&w, wb.persisted().window));
    let (frame, main_list) = {
        let tables = shared.tables.lock().unwrap();
        (tables.frame_last.clone(), tables.main_list.clone())
    };
    if wb.persist_ui(placement, frame, main_list).is_err() {
        shared.log.warn(Notice::WindowFailed);
    }
}

/// Records the open frame's bounds and writes them, as closing an AnalysisFrame does.
fn frame_closing(app: &AppHandle, shared: &Shared, frame: &tauri::WebviewWindow) {
    shared.tables.lock().unwrap().capture_frame(frame);
    persist_ui(app, shared, &mut shared.workbench.lock().unwrap());
}

/// The bounds an AnalysisFrame starts with in a layout (AnalysisFrame.java:260-302): its saved
/// bounds, else Java's default (-9, 550 / 480, 650 x 320); a saved 7-column position beyond the
/// primary screen moves to (0, 0). Also the column widths to lay out (empty: the defaults).
fn frame_bounds(app: &AppHandle, shared: &Shared, nine: bool) -> ((i32, i32, u32, u32), Vec<u32>) {
    let saved = {
        let tables = shared.tables.lock().unwrap();
        if nine {
            tables.frame_9.clone()
        } else {
            tables.frame_7.clone()
        }
    };
    let Some(p) = saved else {
        return ((-9, if nine { 550 } else { 480 }, 650, 320), Vec::new());
    };
    let (mut x, mut y) = (p.x, p.y);
    if !nine {
        if let Ok(Some(screen)) = app.primary_monitor() {
            let size = screen.size().to_logical::<i32>(screen.scale_factor());
            if x >= size.width || y >= size.height {
                (x, y) = (0, 0);
            }
        }
    }
    ((x, y, p.width, p.height), p.columns)
}

/// Opens the 独立选点列表 (`LizzieFrame.toggleBestMoves`, `AnalysisFrame` constructor) in the
/// layout for 9 columns (score data) or 7. With the frame open this is Java's rebuild (a box
/// toggled): it is closed and written, then placed again for the layout now. Returns the column
/// widths to lay out (empty: the defaults). Async: building a window inside a synchronous command
/// deadlocks on Windows.
#[tauri::command]
async fn open_suggestions_frame(
    app: AppHandle,
    state: tauri::State<'_, State>,
    nine: bool,
    on_top: bool,
    title: String,
) -> Result<Vec<u32>, ApiError> {
    if let Some(window) = app.get_webview_window(SUGGESTIONS_WINDOW) {
        frame_closing(&app, &state, &window);
        let ((x, y, width, height), columns) = frame_bounds(&app, &state, nine);
        let _ = window.set_size(tauri::LogicalSize::new(width, height));
        let _ = window.set_position(tauri::LogicalPosition::new(x, y));
        return Ok(columns);
    }
    let ((x, y, width, height), columns) = frame_bounds(&app, &state, nine);
    let builder = window_frame::builder(&app, SUGGESTIONS_WINDOW, "suggestions.html")
        .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?
        .grounded(&app)
        .webview_data(&app)
        .title(title)
        .inner_size(f64::from(width), f64::from(height))
        .position(f64::from(x), f64::from(y))
        .always_on_top(on_top)
        .disable_drag_drop_handler();
    window_frame::open_at(builder, Some(tauri::LogicalPosition::new(x, y).into()))
        .map_err(|e| {
            ApiError::new(
                ErrorKind::Unavailable,
                format!("opening the candidates list failed: {e}"),
            )
        })?;
    Ok(columns)
}

/// Opens the secondary engine's 独立选点列表 next to the primary one (`AnalysisFrame(2)`): the
/// saved layout for its own column count, moved to the primary frame's right edge. Its bounds
/// are never written; Java only persists the primary frame.
#[tauri::command]
async fn open_suggestions_sub(
    app: AppHandle,
    state: tauri::State<'_, State>,
    nine: bool,
    on_top: bool,
    title: String,
) -> Result<Vec<u32>, ApiError> {
    let ((mut x, mut y, width, height), columns) = frame_bounds(&app, &state, nine);
    if let Some(primary) = app.get_webview_window(SUGGESTIONS_WINDOW) {
        let scale = primary.scale_factor().unwrap_or(1.0);
        if let (Ok(at), Ok(size)) = (primary.outer_position(), primary.outer_size()) {
            let (at, size) = (at.to_logical::<i32>(scale), size.to_logical::<i32>(scale));
            (x, y) = (at.x + size.width, at.y);
        }
    }
    if let Some(window) = app.get_webview_window(SUGGESTIONS_SUB_WINDOW) {
        let _ = window.set_size(tauri::LogicalSize::new(width, height));
        let _ = window.set_position(tauri::LogicalPosition::new(x, y));
        return Ok(columns);
    }
    let builder = window_frame::builder(&app, SUGGESTIONS_SUB_WINDOW, "suggestions.html")
        .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?
        .grounded(&app)
        .webview_data(&app)
        .title(title)
        .inner_size(f64::from(width), f64::from(height))
        .position(f64::from(x), f64::from(y))
        .always_on_top(on_top)
        .disable_drag_drop_handler();
    window_frame::open_at(builder, Some(tauri::LogicalPosition::new(x, y).into()))
        .map_err(|e| {
            ApiError::new(
                ErrorKind::Unavailable,
                format!("opening the secondary candidates list failed: {e}"),
            )
        })?;
    Ok(columns)
}

/// Closes the secondary engine's 独立选点列表 (leaving 双引擎模式).
#[tauri::command]
fn close_suggestions_sub(app: AppHandle) {
    if let Some(window) = app.get_webview_window(SUGGESTIONS_SUB_WINDOW) {
        let _ = window.destroy();
    }
}

/// Closes the 独立选点列表 from the main window (U, the menu), writing its bounds; the secondary
/// engine's list closes with it (`toggleBestMoves`).
#[tauri::command]
fn close_suggestions_frame(app: AppHandle, state: tauri::State<'_, State>) {
    if let Some(window) = app.get_webview_window(SUGGESTIONS_WINDOW) {
        frame_closing(&app, &state, &window);
        let _ = window.destroy();
    }
    close_suggestions_sub(app);
}

/// The main 选点列表's column widths as laid out, `None` while its score column is hidden.
#[tauri::command]
fn set_main_list_columns(state: tauri::State<'_, State>, columns: Option<Vec<u32>>) {
    state.tables.lock().unwrap().main_list = columns;
}

/// The open 独立选点列表's column widths as laid out (7 or 9), relayed by the main window for the
/// primary list only: the secondary list's widths are not remembered.
#[tauri::command]
fn set_suggestions_columns(state: tauri::State<'_, State>, columns: Vec<u32>) {
    state.tables.lock().unwrap().frame_columns = columns;
}

/// 超级鹰眼's smallest content, in logical pixels.
const HAWKEYE_MIN: [u32; 2] = [320, 200];

/// The bounds a 超级鹰眼 window starts with, in physical pixels, and the scale of their screen
/// (`MoveListFrame` constructor, 272-290): the saved normal bounds, the primary window maximized
/// over them if it was, the secondary window to the right of them. Without saved bounds: (0, 0),
/// the secondary window at (737, 0), 856 x 565 (996 wide when the UI language is not Chinese), in
/// logical pixels. The window draws its own title bar, so the bounds are moved onto a screen's work
/// area and cut to it, where the bar can be reached (Java's x of -9 hid the system frame's border,
/// which this window does not have).
fn hawkeye_bounds(app: &AppHandle, shared: &Shared, sub: bool, chinese: bool) -> (WindowPlacement, f64) {
    let (bounds, kept) = match shared.workbench.lock().unwrap().persisted().hawkeye.as_ref() {
        Some(p) => (
            WindowPlacement {
                x: if sub { p.x + p.width as i32 } else { p.x },
                y: p.y,
                width: p.width,
                height: p.height,
                maximized: p.maximized && !sub,
            },
            p.scale,
        ),
        None => (
            WindowPlacement {
                x: if sub { 737 } else { 0 },
                y: 0,
                width: if chinese { 856 } else { 996 },
                height: 565,
                maximized: false,
            },
            None,
        ),
    };
    let at = |scale: f64| PhysicalPosition::from_logical::<_, f64>((bounds.x, bounds.y), scale);
    // Bounds kept without their scale are on the first screen they fall on at its own scale.
    let scale = kept
        .or_else(|| {
            let on = |m: &tauri::Monitor| {
                let (p, origin, size) = (at(m.scale_factor()), m.position(), m.size());
                (0..size.width as i32).contains(&(p.x - origin.x)) && (0..size.height as i32).contains(&(p.y - origin.y))
            };
            app.available_monitors().unwrap_or_default().iter().find(|m| on(m)).map(|m| m.scale_factor())
        })
        .or_else(|| app.primary_monitor().ok().flatten().map(|m| m.scale_factor()))
        .unwrap_or(1.0);
    let sized = |scale: f64| {
        let px = |v: u32, least: u32| (f64::from(v.max(least)) * scale).round() as u32;
        (px(bounds.width, HAWKEYE_MIN[0]), px(bounds.height, HAWKEYE_MIN[1]))
    };
    let position = at(scale);
    let (width, height) = sized(scale);
    let placed = WindowPlacement { x: position.x, y: position.y, width, height, ..bounds };
    let monitors = app.available_monitors().unwrap_or_default();
    let areas: Vec<[i32; 4]> = monitors
        .iter()
        .map(|m| {
            let work = m.work_area();
            [work.position.x, work.position.y, work.size.width as i32, work.size.height as i32]
        })
        .collect();
    let Some(screen) = placed.fit_onto(&areas).1 else {
        return (placed, scale);
    };
    // On a screen with another scale it keeps its logical size.
    let scale = monitors[screen].scale_factor();
    let (width, height) = sized(scale);
    (WindowPlacement { width, height, ..placed }.fit(&areas[screen..=screen]), scale)
}

/// `normal` (physical pixels) in the logical pixels 超级鹰眼's bounds are kept in.
fn hawkeye_logical(normal: WindowPlacement, scale: f64) -> WindowPlacement {
    let at = PhysicalPosition::new(normal.x, normal.y).to_logical::<i32>(scale);
    let size = tauri::PhysicalSize::new(normal.width, normal.height).to_logical::<u32>(scale);
    WindowPlacement { x: at.x, y: at.y, width: size.width, height: size.height, ..normal }
}

/// The primary 超级鹰眼 moved or was resized: its latest normal bounds.
fn keep_hawkeye_bounds(window: &tauri::Window, normal: WindowPlacement) {
    if let Ok(scale) = window.scale_factor() {
        let normal = hawkeye_logical(normal, scale);
        window.app_handle().state::<State>().workbench.lock().unwrap().track_hawkeye(normal, scale);
    }
}

/// Writes the primary 超级鹰眼's normal bounds and whether it is maximized, with the sort column and
/// widths it last reported (`Config.persist`, `badmoves-list-position`).
fn record_hawkeye(shared: &Shared, wb: &mut Workbench, window: &tauri::WebviewWindow) {
    let (sort, columns) = shared.tables.lock().unwrap().hawkeye.clone();
    let native = window.as_ref().window();
    if let (Some(normal), Ok(scale)) = (normal_bounds::settled(&native), native.scale_factor()) {
        wb.track_hawkeye(hawkeye_logical(normal, scale), scale);
    }
    if wb.record_hawkeye(window.is_maximized().unwrap_or(false), sort, columns).is_err() {
        shared.log.warn(Notice::WindowFailed);
    }
}

/// Opens a 超级鹰眼 window (`toggleBadMoves`), or retitles the open one; `sub` is 双引擎模式's
/// secondary engine window. Returns the saved sort column and 详细列表 widths. The window is built
/// hidden and its page shows it once it has drawn its first contents ([`show_hawkeye`]), not empty
/// while the page loads (WebKitGTK still paints them a moment after the window appears).
/// Async: building a window inside a synchronous command deadlocks on Windows.
#[tauri::command]
async fn open_hawkeye(
    app: AppHandle,
    state: tauri::State<'_, State>,
    sub: bool,
    chinese: bool,
    on_top: bool,
    title: String,
) -> Result<(i32, Vec<u32>), ApiError> {
    let label = if sub { HAWKEYE_SUB_WINDOW } else { HAWKEYE_WINDOW };
    let layout = state.tables.lock().unwrap().hawkeye.clone();
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.set_title(&title);
        // On the thread that owns the window, as the switch from the main window is.
        let shown = window.clone();
        let _ = window.run_on_main_thread(move || {
            let _ = on_top::switch(&shown, on_top);
        });
        return Ok(layout);
    }
    let (bounds, scale) = hawkeye_bounds(&app, &state, sub, chinese);
    let builder = window_frame::builder(&app, label, "hawkeye.html").map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?
        .grounded(&app)
        .webview_data(&app)
        .title(title)
        .inner_size(f64::from(bounds.width) / scale, f64::from(bounds.height) / scale)
        .min_inner_size(f64::from(HAWKEYE_MIN[0]), f64::from(HAWKEYE_MIN[1]))
        .position(f64::from(bounds.x) / scale, f64::from(bounds.y) / scale)
        .visible(false)
        .always_on_top(on_top)
        .disable_drag_drop_handler();
    let window = builder
        .build()
        .map_err(|e| ApiError::new(ErrorKind::Unavailable, format!("opening the hawk eye failed: {e}")))?;
    // The builder's logical position can name another screen where they are scaled differently. The
    // move onto the right one keeps the logical size.
    #[cfg(target_os = "windows")]
    if quiet_show::place(&window, bounds.x, bounds.y).is_err() {
        state.log.warn(Notice::WindowFailed);
    }
    if !sub {
        // Its normal bounds until it is moved or resized, also when it opens maximized.
        state.workbench.lock().unwrap().track_hawkeye(hawkeye_logical(bounds, scale), scale);
    }
    if bounds.maximized {
        let _ = window.maximize();
    }
    Ok(layout)
}

/// Shows the calling 超级鹰眼 window, whose page has drawn it. One that came back with the
/// application (`restored`) leaves the main window in front and with the keyboard; while that is
/// still hidden it comes to the front itself when it shows. Synchronous, so it runs on the thread
/// that owns the windows.
#[tauri::command]
fn show_hawkeye(app: AppHandle, window: tauri::WebviewWindow, restored: bool) -> Result<(), ApiError> {
    let shown = match app.get_webview_window("main").filter(|_| restored) {
        None => window.show(),
        #[cfg(windows)]
        Some(main) => quiet_show::behind(&window, &main),
        #[cfg(not(windows))]
        Some(main) => window.show().and_then(|()| if main.is_visible()? { main.set_focus() } else { Ok(()) }),
    };
    shown.map_err(|e| ApiError::new(ErrorKind::Unavailable, format!("showing the hawk eye failed: {e}")))
}

/// Windows: puts the calling 超级鹰眼 window on the screen, once its page has drawn at the size it
/// took as it showed ([`quiet_show`]). Elsewhere it is there already.
#[tauri::command]
fn reveal_hawkeye(window: tauri::WebviewWindow) -> Result<(), ApiError> {
    #[cfg(windows)]
    return quiet_show::reveal(&window)
        .map_err(|e| ApiError::new(ErrorKind::Unavailable, format!("putting the hawk eye on the screen failed: {e}")));
    #[cfg(not(windows))]
    {
        let _ = window;
        Ok(())
    }
}

/// TeacherDialog: singleton, owner-centred, no placement persistence or always-on-top state.
#[tauri::command]
async fn open_commentary(app: AppHandle, title: String) -> Result<(), ApiError> {
    if let Some(window) = app.get_webview_window("commentary") {
        let _ = window.set_title(&title);
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let main = app.get_webview_window("main");
    let monitor = main.as_ref().and_then(|window| window.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let (mut width, mut height) = (900.0_f64, 680.0_f64);
    let mut position = None;
    if let Some(main) = &main {
        if let (Ok(scale), Ok(pos), Ok(size)) = (main.scale_factor(), main.outer_position(), main.outer_size()) {
            let (pos, size) = (pos.to_logical::<f64>(scale), size.to_logical::<f64>(scale));
            position = Some((pos.x, pos.y, size.width, size.height));
        }
    }
    let mut bounds = None;
    if let Some(monitor) = monitor {
        let work = monitor.work_area();
        let scale = monitor.scale_factor();
        let origin = work.position.to_logical::<f64>(scale);
        let size = work.size.to_logical::<f64>(scale);
        width = width.min((size.width - 24.0).max(1.0));
        height = height.min((size.height - 24.0).max(1.0));
        bounds = Some((origin.x, origin.y, size.width, size.height));
    }
    let mut builder = window_frame::builder(&app, "commentary", "commentary.html").map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?
        .grounded(&app)
        .webview_data(&app)
        .title(title).inner_size(width, height).min_inner_size(760.0_f64.min(width), 540.0_f64.min(height))
        .always_on_top(false).disable_drag_drop_handler();
    if let Some(main) = &main {
        builder = builder.parent(main).map_err(|_| ApiError::new(ErrorKind::Unavailable, "Teacher.error.generic"))?;
    }
    if let Some((x, y, w, h)) = position.or(bounds) {
        let (mut x, mut y) = (x + (w - width) / 2.0, y + (h - height) / 2.0);
        if let Some((bx, by, bw, bh)) = bounds {
            x = x.clamp(bx, (bx + bw - width).max(bx));
            y = y.clamp(by, (by + bh - height).max(by));
        }
        builder = builder.position(x, y);
    }
    builder.build().map_err(|_| ApiError::new(ErrorKind::Unavailable, "Teacher.error.generic"))?;
    Ok(())
}

/// Opens 批量分析进度表 (`openAnalysisTable`) with a fixed 617 x 317 content area centred
/// on the main window, or brings the open one forward.
/// Async: building a window inside a synchronous command deadlocks on Windows.
#[tauri::command]
async fn open_batch_table(app: AppHandle, title: String, on_top: bool) -> Result<(), ApiError> {
    if let Some(window) = app.get_webview_window(BATCH_WINDOW) {
        let _ = window.set_title(&title);
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let bar_height = if cfg!(target_os = "macos") { 30.0 } else { 32.0 };
    let (width, height) = (617.0, 317.0 + bar_height);
    let mut builder = window_frame::builder(&app, BATCH_WINDOW, "batch.html")
        .map_err(|e| ApiError::new(ErrorKind::Unavailable, e.to_string()))?
        .grounded(&app)
        .webview_data(&app)
        .title(title)
        .inner_size(width, height)
        .always_on_top(on_top)
        .disable_drag_drop_handler();
    if let Some(main) = app.get_webview_window("main") {
        if let (Ok(scale), Ok(pos), Ok(size)) = (main.scale_factor(), main.outer_position(), main.outer_size()) {
            let (pos, size) = (pos.to_logical::<f64>(scale), size.to_logical::<f64>(scale));
            builder = builder.position(pos.x + (size.width - width) / 2.0, pos.y + (size.height - height) / 2.0);
        }
    }
    window_frame::open(builder)
        .map_err(|e| ApiError::new(ErrorKind::Unavailable, format!("opening the batch table failed: {e}")))?;
    Ok(())
}

/// Closes both 超级鹰眼 windows from the main window (Y, the menus), writing the primary one's
/// placement.
#[tauri::command]
fn close_hawkeye(app: AppHandle, state: tauri::State<'_, State>) {
    if let Some(window) = app.get_webview_window(HAWKEYE_WINDOW) {
        record_hawkeye(&state, &mut state.workbench.lock().unwrap(), &window);
        let _ = window.destroy();
    }
    close_hawkeye_sub(app);
}

/// Closes the secondary engine's 超级鹰眼 (leaving 双引擎模式).
#[tauri::command]
fn close_hawkeye_sub(app: AppHandle) {
    if let Some(window) = app.get_webview_window(HAWKEYE_SUB_WINDOW) {
        let _ = window.destroy();
    }
}

/// The primary 超级鹰眼's sort column and 详细列表 widths, as it lays them out.
#[tauri::command]
fn set_hawkeye_layout(state: tauri::State<'_, State>, sort: i32, columns: Vec<u32>) {
    state.tables.lock().unwrap().hawkeye = (sort, columns);
}

/// The main 选点列表's saved column widths, for its first layout.
#[tauri::command]
fn main_list_columns(state: tauri::State<'_, State>) -> Option<Vec<u32>> {
    state.tables.lock().unwrap().main_list.clone()
}

/// The clipboard's text, empty without one (打开在线链接 prefill, OnlineDialog.java:402-419).
#[tauri::command]
fn read_clipboard_text(app: AppHandle) -> String {
    app.clipboard().read_text().unwrap_or_default()
}

/// Puts `text` on the system clipboard (性能优化's 复制全部输出). Unlike the page's own clipboard,
/// it does not depend on the page having focus or a fresh click when the write reaches the system.
#[tauri::command]
fn write_clipboard_text(app: AppHandle, text: String) -> Result<(), String> {
    app.clipboard().write_text(text).map_err(|e| e.to_string())
}

/// The desktop's window button order for the page's window bar: GTK's `gtk-decoration-layout`
/// ("close,minimize:" puts the buttons at the start). Empty where the system draws the buttons.
#[tauri::command]
fn window_button_layout() -> String {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::GtkSettingsExt;
        gtk::Settings::default().and_then(|settings| settings.gtk_decoration_layout()).map(String::from).unwrap_or_default()
    }
    #[cfg(not(target_os = "linux"))]
    String::new()
}

/// Moves the calling window back onto the work area it overlaps most, cut to it where larger
/// ([`WindowPlacement::fit`]), when its content reaches past it. A page that draws its own window
/// bar asks as an in-window dialog opens: the dialog covers that bar, so a window left partly off
/// the screen could neither show the dialog's buttons nor be moved. The content is what shows:
/// Windows counts invisible resize borders into the outer bounds, which reach past the work area
/// of a window lying against its edge or snapped to it. Maximized, full-screen and minimized
/// windows stay as they are.
#[tauri::command]
fn keep_on_screen(window: tauri::Window) {
    let still = |state: tauri::Result<bool>| state.unwrap_or(true);
    if still(window.is_maximized()) || still(window.is_fullscreen()) || still(window.is_minimized()) {
        return;
    }
    let (Ok(outer), Ok(at), Ok(size)) = (window.outer_position(), window.inner_position(), window.inner_size()) else {
        return;
    };
    let now = WindowPlacement { x: at.x, y: at.y, width: size.width, height: size.height, maximized: false };
    let fitted = now.fit(&work_areas(&window.available_monitors().unwrap_or_default()));
    if fitted == now {
        return;
    }
    if (fitted.width, fitted.height) != (now.width, now.height) {
        let _ = window.set_size(tauri::PhysicalSize::new(fitted.width, fitted.height));
    }
    // The frame moves with the content.
    let _ = window.set_position(PhysicalPosition::new(outer.x + fitted.x - at.x, outer.y + fitted.y - at.y));
}

/// Whether a dialog's cancel button comes before its affirmative one, as GTK's own dialogs order
/// them on this desktop: cancel first (GNOME's order) unless `gtk-alternative-button-order` asks
/// for the affirmative-first one. Only Linux asks; the page knows macOS and Windows itself.
#[tauri::command]
fn gtk_cancel_first() -> bool {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::GtkSettingsExt;
        !gtk::Settings::default().is_some_and(|settings| settings.is_gtk_alternative_button_order())
    }
    #[cfg(not(target_os = "linux"))]
    false
}

/// Cocoa's predefined Quit calls terminate: without Tauri's cancellable ExitRequested.
/// Keep the default native menu, replacing only Quit with the shared exit request. It serves until
/// the workbench page puts the program's menus in the system menu bar (ui/src/chrome/nativeMenu.ts).
#[cfg(target_os = "macos")]
fn install_macos_quit(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    let menu = Menu::default(app)?;
    let quit_text = PredefinedMenuItem::quit(app, None)?.text()?;
    for item in menu.items()? {
        let Some(submenu) = item.as_submenu() else { continue };
        for (index, item) in submenu.items()?.iter().enumerate() {
            let Some(predefined) = item.as_predefined_menuitem() else {
                continue;
            };
            if predefined.text()? == quit_text {
                submenu.remove_at(index)?;
                submenu.insert(&MenuItem::with_id(app, "quit", &quit_text, true, Some("Cmd+Q"))?, index)?;
                app.set_menu(menu)?;
                app.on_menu_event(|app, event| match event.id().as_ref() {
                    "quit" => app.exit(0),
                    "workbench-paste" => macos_paste(app),
                    _ => {}
                });
                return Ok(());
            }
        }
    }
    Err(std::io::Error::other("Default macOS menu has no Quit item").into())
}

/// Edit > Paste and its key equivalent. Only the key window gets a chance to consume
/// the action. Native controls and unrelated windows keep AppKit's responder chain.
#[cfg(target_os = "macos")]
fn macos_paste(app: &AppHandle) {
    use objc2::{sel, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSEventType};

    fn paste_text(mtm: MainThreadMarker) {
        // SAFETY: paste: is the standard single-sender action. Nil target asks AppKit
        // to select the current responder, as for the predefined Paste item.
        unsafe { NSApplication::sharedApplication(mtm).sendAction_to_from(sel!(paste:), None, None) };
    }

    let Some(mtm) = MainThreadMarker::new() else { return };
    let ns = NSApplication::sharedApplication(mtm);
    if ns.currentEvent().is_some_and(|e| e.r#type() == NSEventType::KeyDown && e.isARepeat()) {
        return;
    }
    let Some(window) = ["main", tsumego_tool::LABEL].into_iter()
        .filter_map(|label| app.get_webview_window(label))
        .find(|w| w.is_focused().unwrap_or(false)) else {
        return paste_text(mtm);
    };
    let owner = window.clone();
    // WKWebView calls back on the main thread. A cancelled event means either a
    // product action or a blocked workbench; only a field leaves it uncancelled.
    if window.eval_with_callback(
        "document.dispatchEvent(new Event('workbench-paste', {cancelable: true}))",
        move |answer| {
            if answer == "true" && owner.is_focused().unwrap_or(false) {
                if let Some(mtm) = MainThreadMarker::new() {
                    paste_text(mtm);
                }
            }
        },
    ).is_err() {
        app.state::<State>().log.warn(Notice::PasteFailed);
    }
}

/// When this process was started as the portable update's helper, applies the update and
/// returns the exit code; the program does not start.
pub fn update_helper() -> Option<i32> {
    logging::install_panic_hook(None);
    update::helper()
}

/// When this process was started by the Windows uninstaller for its data, does that and returns the
/// exit code; the program does not start.
pub fn uninstall_command() -> Option<i32> {
    uninstall::run(|| startup::uninstall_roots(&context().config().identifier))
}

/// The program's configuration and embedded files. The macro may be used once in a program.
fn context() -> tauri::Context {
    tauri::generate_context!()
}

/// Writes what the move of version 0.1.0's data did to the log; true when it is unfinished.
fn log_data_move(log: &logging::Log, outcome: &storage_migration::Outcome) -> bool {
    use storage_migration::Outcome;
    let kept = match outcome {
        Outcome::NotNeeded => return false,
        Outcome::Finished { moved, kept } => {
            if !moved.is_empty() {
                log.info(Notice::DataMoved);
            }
            kept
        }
        Outcome::Unfinished { kept, .. } => {
            log.warn(Notice::MigrationPending);
            kept
        }
    };
    log_kept(log, kept);
    matches!(outcome, Outcome::Unfinished { .. })
}

fn log_kept(log: &logging::Log, kept: &[storage_migration::Kept]) {
    for kept in kept {
        log.warn(match kept.why {
            storage_migration::Why::Different => Notice::KeptConflict,
            storage_migration::Why::Link | storage_migration::Why::HoldsLink => Notice::KeptLink,
        });
    }
}

/// Writes what the start-up arrangement did to the log.
fn log_arrangement(log: &logging::Log, arranged: &Arrangement) {
    if !arranged.moved.is_empty() {
        log.info(Notice::FolderArranged);
    }
    if arranged.error.is_some() {
        log.warn(Notice::ArrangementPending);
    }
    log_kept(log, &arranged.kept);
}

/// The program itself: the credential storage, the log, the workbench, its engines and helpers,
/// and the main window, with its files in `roots`; `moved` is what the move of version 0.1.0's
/// data did, `not_copied` what the portable program's first-start copy did not bring. `lock` is
/// this process's hold of the data, `around` where the 引擎与棋谱文件夹 cannot be put.
fn start(
    app: &AppHandle,
    roots: StorageRoots,
    mut lock: ProcessLock,
    around: Surroundings,
    moved: Option<storage_migration::Outcome>,
    not_copied: &[portable::NotCopied],
) -> Result<(), Box<dyn std::error::Error>> {
    // After the question of a portable program's first start, which needs its folder untouched, and
    // before anything reads the settings.
    let (location, resumed) = folder::resume(&roots, location::locate(&roots), &mut lock);
    let roots = roots.with_location(&location);
    // Nothing is made where the 引擎与棋谱文件夹 cannot be reached: a later start arranges.
    let arranged = moved
        .as_ref()
        .filter(|_| location.problem().is_none())
        .and_then(|moved| arrangement::run(&roots, moved, &storage_migration::SystemFiles));
    let storage = roots.storage();
    // One credential storage for every owner of passwords and keys.
    let store = secrets::Store::new(app.config().identifier.clone(), &roots.credentials);
    app.manage(commentary::Adapter::new(store.clone(), &storage.data_dir));
    // The trusted host keys live with the credentials they protect.
    let (known_hosts, earlier_known_hosts) = roots.trusted_host_keys();
    let ssh_adapter = ssh::Adapter::new(store.clone(), known_hosts);
    app.manage(ssh_adapter.clone());
    app.manage(contribution::Adapter::new(store.clone()));
    let ikatago_adapter = ikatago::Adapter::new(store.clone());
    app.manage(ikatago_adapter.clone());
    let cloud_adapter = Arc::new(cloud::Adapter::new(store, ssh_adapter.known_hosts()));
    app.manage(cloud_adapter.clone());
    app.manage(cloud_dispatch::Requests::default());
    let diagnostics = lizzie_core::diagnostics::Diagnostics::new(storage.logs_dir.clone());
    logging::install_diagnostics(diagnostics.clone());
    let log = Arc::new(logging::Log(diagnostics.clone()));
    log.info(Notice::Startup);
    let data_move_unfinished = moved.as_ref().is_some_and(|outcome| log_data_move(&log, outcome));
    if let Some(arranged) = &arranged {
        log_arrangement(&log, arranged);
    }
    for _ in not_copied {
        log.warn(Notice::PortableSkipped);
    }
    if earlier_known_hosts.is_err() {
        log.warn(Notice::HostKeyMigrationFailed);
    }
    let locale = sys_locale::get_locale();
    // Engine output reaches the workbench through the shared state, which exists only
    // after the workbench: the sink looks it up once it is set.
    let cell: Arc<OnceLock<State>> = Arc::new(OnceLock::new());
    let sink_cell = cell.clone();
    let token_adapter = cloud_adapter.clone();
    let token_cell = cell.clone();
    let network_cell = cell.clone();
    let cloud_connector = lizzie_core::engine::cloud::CloudConnector::new(Arc::new(move |account, args| {
        if let Some(shared) = token_cell.get() {
            let network = shared.workbench.lock().unwrap().config().network.clone();
            token_adapter.set_network(&network);
        }
        token_adapter.token(account, args)
            .map(|t| lizzie_core::engine::cloud::SocketCredentials { socket_url: t.socket_url, token: t.token })
            .map_err(|e| lizzie_core::engine::cloud::CloudConnectError {
                message: e.to_string(), fatal: !e.retryable, key: e.key,
            })
    })).with_network(Arc::new(move || {
        network_cell.get().map(|shared| shared.workbench.lock().unwrap().config().network.clone())
            .ok_or_else(|| lizzie_core::engine::cloud::CloudConnectError {
                message: "Cloud network settings unavailable".into(), fatal: true, key: String::new(),
            })
    }));
    let launcher = ProcessLauncher::new(Arc::new(move |instance, input| {
        let Some(shared) = sink_cell.get() else { return };
        let mut wb = shared.workbench.lock().unwrap();
        let console = wb.console_seq();
        let view = wb.engine_input(instance, input);
        let console = wb.console_seq() != console;
        drop(wb);
        if view || console {
            shared.request_refresh(view, console);
        }
    }))
    .with_ssh(ssh_adapter.connector())
    .with_cloud(cloud_connector.with_diagnostics(diagnostics.clone()));
    let processes = launcher.waiter();
    let mut workbench = Workbench::with_diagnostics(storage, locale.as_deref(), Box::new(launcher), engine_roots(), diagnostics);
    workbench.set_host_system(host_system());
    #[cfg(feature = "acceptance")]
    if let Some(sites) = resources::test_download_sites() {
        workbench.set_download_sites(sites);
    }
    #[cfg(feature = "acceptance")]
    if let Some(mirror) = resources::test_project_mirror() {
        workbench.set_project_mirror(mirror);
    }
    // A Windows engine run from WSL names its files as Windows does.
    #[cfg(not(windows))]
    workbench.set_windows_path_converter(Box::new(lizzie_core::engine::analysis_command::wslpath));
    workbench.set_java_password_store(Arc::new(java_passwords::Accounts::new(ssh_adapter, ikatago_adapter.clone())));
    workbench.set_ikatago_passwords(ikatago_adapter);
    if let Ok(reply) = cloud_adapter.dispatch(&workbench.config().cloud, &workbench.config().network,
        lizzie_core::cloud::CloudCommand::State) {
        workbench.set_cloud_authenticated(reply.state.authenticated);
    }
    workbench.set_java_import_locations(java_locations());
    if data_move_unfinished {
        workbench.report_unfinished_data_move();
    }
    workbench.report_portable_not_copied(not_copied);
    if let Some(arranged) = &arranged {
        workbench.report_arrangement(&arranged.left);
    }
    workbench.set_folder(FolderStart {
        location,
        around,
        lock,
        data_move_unfinished,
        arrangement_unfinished: arranged.is_some_and(|arranged| arranged.error.is_some()),
    });
    if let Some(resumed) = resumed {
        workbench.report_folder_move(resumed);
    }
    // Board synchronization: 棋盘同步工具 on Windows, 棋盘同步工具(简易版) on macOS and
    // Linux (readboard::kind). The helper's output reaches the workbench like engine
    // output, and so does a stopped helper's exit (a successor waits for it, and a tool
    // that failed by itself is reported).
    let helper_cell = cell.clone();
    let exit_cell = cell.clone();
    let helper_host = readboard::ProcessHelperHost::new(
        Arc::new(move |helper, input| {
            let received = std::time::Instant::now();
            #[cfg(feature = "acceptance")]
            acceptance::wire_input(helper, &input);
            let Some(shared) = helper_cell.get() else { return };
            if shared.workbench.lock().unwrap().readboard_received(helper, input, received) {
                shared.request_refresh(true, false);
            }
        }),
        Arc::new(move |helper, exit| {
            #[cfg(feature = "acceptance")]
            acceptance::wire_exit(helper, &exit);
            let Some(shared) = exit_cell.get() else { return };
            if shared.workbench.lock().unwrap().readboard_exited(helper, exit) {
                shared.request_refresh(true, false);
            }
        }),
    );
    let helpers = helper_host.waiter();
    #[cfg(feature = "acceptance")]
    let helper_host = acceptance::WireHost(helper_host);
    workbench.set_readboard_host(Box::new(helper_host), readboard::kind(), readboard::base_dirs(app));
    workbench.set_readboard_remote_desktop_robot(readboard::remote_desktop_robot());
    let placement = workbench.persisted().window;
    let tables = TableLayout::new(workbench.persisted());
    let shared: State = Arc::new(Shared {
        java_imports: java_submission::Imports::default(),
        workbench: Mutex::new(workbench),
        log,
        refresh: Mutex::new((false, false, false)),
        refresh_cv: Condvar::new(),
        processes,
        helpers,
        saves: Mutex::new(spawn_save_lane(app.clone())),
        close_after_saves: AtomicBool::new(false),
        close_after_folder: AtomicBool::new(false),
        restart_after_exit: AtomicBool::new(false),
        exit_save: Mutex::new(output::ExitSave::default()),
        exit_games: Mutex::new(output::ExitGames::default()),
        views: Mutex::new(ViewSubscription::default()),
        tables: Mutex::new(tables),
        web_board: web_board::WebBoard::default(),
    });
    let _ = cell.set(shared.clone());
    app.manage(shared.clone());
    app.manage(tsumego_capture::Capture::default());
    app.manage(tsumego_image::ImportedPicture::default());
    app.manage(fox_kifu::Adapter::default());
    app.manage(tencent_kifu::Adapter::default());
    app.manage(ogs_kifu::Adapter::default());
    app.manage(online_kifu::Adapter::default());
    run_refresher(app.clone(), shared.clone());
    shared.workbench.lock().unwrap().start_engines_outside_guide();
    update::setup(app, &shared);
    publish(app, &shared);
    resources::startup(app.clone(), shared.clone());
    tuning::startup(app.clone(), shared.clone());

    // The configured main window, built here because its frame differs by platform: on
    // Windows and Linux the page's window bar is the title bar (title, window buttons,
    // move; Linux also resize), so the desktop's own decorations are left out. macOS keeps
    // its window buttons over the page's bar (titleBarStyle Overlay).
    let config = &app.config().app.windows[0];
    let placement = opening_placement(app, config, placement);
    // Windows: the saved content size goes in at creation. Set on the built window, tao
    // still measures the frame with the creation-time caption inset, and the content grows
    // by the difference once the shadow inset applies (30 px at 96 DPI, every start).
    #[cfg(target_os = "windows")]
    let restored = placement.map(|p| restored_config(app, config, p));
    #[cfg(target_os = "windows")]
    let config = restored.as_ref().unwrap_or(config);
    // macOS: a press that brings the window forward also acts, as on Windows and Linux, so going
    // between it and 死活分析's window takes one press.
    let main = WebviewWindowBuilder::from_config(app, config)?.webview_data(app).accept_first_mouse(true);
    let main = window_frame::apply(main, &config.label)?;
    let window = main.build()?;
    if let Some(p) = placement {
        #[cfg(not(target_os = "windows"))]
        let _ = window.set_size(tauri::PhysicalSize::new(p.width, p.height));
        let _ = window.set_position(PhysicalPosition::new(p.x, p.y));
        if p.maximized {
            let _ = window.maximize();
        }
    }

    // Command line: one argument other than "read" opens that record without touching
    // the recent list (Lizzie.java:1049-1052); without one, 启动时自动恢复 resumes the
    // automatic slot (`resumeFile`).
    let args: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with("--")).collect();
    if let [path] = args.as_slice() {
        if path != "read" {
            start_open(app, &shared, path.clone(), OpenSource::CommandLine);
        }
    } else {
        let resume = shared.workbench.lock().unwrap().begin_resume();
        if let Some((ticket, path)) = resume {
            shared.log.info(Notice::ResumeSave);
            read_record(app, &shared, ticket, path);
        }
    }
    // 启动Lizzie时预加载引擎 after start-up (Lizzie.java:1075-1077).
    {
        let mut wb = shared.workbench.lock().unwrap();
        if wb.config().engine.startup != lizzie_core::engine::profile::EngineStartup::Empty {
            wb.preload_analysis_engine();
        }
    }
    // 启动时自动检查更新 once the program is ready (`WindowsUpdateController.applicationReady`).
    update::application_ready(app, &shared);

    #[cfg(feature = "acceptance")]
    acceptance::start(app.clone(), shared.clone());
    Ok(())
}

pub fn run() {
    let context = context();
    let (roots, existing, around) = startup::storage_roots(&context.config().identifier)
        .map_or((None, None, Surroundings::default()), |(roots, existing, around)| (Some(roots), existing, around));
    let logs = roots.as_ref().map(|roots| roots.storage().logs_dir);
    logging::install_panic_hook(logs.clone());
    // While another process changes the 引擎与棋谱文件夹's location, this one touches none of the data.
    let hold = roots.as_ref().map(|roots| ProcessLock::start(&roots.local_data));
    let switching = matches!(hold, Some(process_lock::Start::Switching));
    // Version 0.1.0's data goes to the local data root before the log, the settings or an engine
    // are touched (Windows installations only; never a portable program).
    let moved = roots
        .as_ref()
        .filter(|_| !switching)
        .map(|roots| storage_migration::run(roots, &storage_migration::SystemFiles));
    // The installer brings WebView2 along; the portable build relies on the system copy.
    #[cfg(windows)]
    if let Err(e) = tauri::webview_version() {
        startup::report(logs.as_deref(), &startup::Failure::MissingWebView(e.to_string()));
        std::process::exit(1);
    }
    let builder = tauri::Builder::default();
    // Acceptance builds count each page's errors for the acceptance channel's `ui` report.
    #[cfg(feature = "acceptance")]
    let builder = builder.plugin(acceptance::page_errors());
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        // 检查更新's signature check and installation; the page uses the core's commands, so no
        // capability grants the plugin's own JavaScript commands.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(yike_browser::plugin())
        .manage(appearance::Ground::default())
        .manage(tsumego_tool::Host::default())
        .setup(move |app| {
            #[cfg(target_os = "linux")]
            window_frame::init_display();
            #[cfg(target_os = "macos")]
            install_macos_quit(app.handle())?;
            let roots = roots.ok_or("the system names no folders for the program's settings and data")?;
            let Some(process_lock::Start::Go(lock)) = hold else {
                folder::end_during_switch(app.handle());
                return Ok(());
            };
            #[cfg(target_os = "linux")]
            app.manage(normal_bounds::SeenBounds::default());
            app.manage(roots.clone());
            // A portable program's first start asks about the installed program's data before the
            // program starts with its own.
            match existing {
                Some(existing) => portable_start::open(
                    app.handle(),
                    existing,
                    Box::new(move |app, not_copied| start(app, roots, lock, around, moved, &not_copied)),
                )?,
                None => start(app.handle(), roots, lock, around, moved, &[])?,
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // The program lives as long as its main window (Java `System.exit` for 强制退出, and
            // the frame's exit). Hidden windows (野狐棋谱, 腾讯棋谱, ...) would otherwise keep it
            // running headless, without `RunEvent::Exit` ending the engines.
            WindowEvent::Destroyed if window.label() == "main" => window.app_handle().exit(0),
            WindowEvent::Destroyed if window.label() == tsumego_tool::LABEL => {
                tsumego_tool::destroyed(window.app_handle());
            }
            WindowEvent::CloseRequested { api, .. } if window.label() == tsumego_tool::LABEL => {
                api.prevent_close();
                tsumego_tool::closing(window.app_handle());
            }
            WindowEvent::Moved(_) | WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Focused(false)
                if matches!(window.label(), "main" | tsumego_tool::LABEL) => tsumego_tool::changed(window.app_handle()),
            #[cfg(not(target_os = "macos"))]
            WindowEvent::Focused(true) if matches!(window.label(), "main" | tsumego_tool::LABEL) => {
                tsumego_tool::changed(window.app_handle());
            }
            WindowEvent::Destroyed if window.label() == "commentary" => {
                let app = window.app_handle();
                commentary::closed(app, &app.state::<State>());
            }
            // The system's close of a floating board goes to the main window as the board's own
            // close button does (independent.ts): an open 布局设置 changes its draft, otherwise
            // CloseIndependentBoard. The window closes once the board is no longer shown.
            WindowEvent::CloseRequested { api, .. } if independent::board(window.label()).is_some() => {
                api.prevent_close();
                independent::request_close(window.app_handle(), independent::board(window.label()).unwrap());
            }
            // Either 独立选点列表's own close box (AnalysisFrame windowClosing → toggleBestMoves):
            // both lists close and the primary one's bounds are written.
            WindowEvent::CloseRequested { .. }
                if matches!(window.label(), SUGGESTIONS_WINDOW | SUGGESTIONS_SUB_WINDOW) =>
            {
                let app = window.app_handle();
                if let Some(frame) = app.get_webview_window(SUGGESTIONS_WINDOW) {
                    frame_closing(app, &app.state::<State>(), &frame);
                }
                for label in [SUGGESTIONS_WINDOW, SUGGESTIONS_SUB_WINDOW] {
                    if label != window.label() {
                        if let Some(other) = app.get_webview_window(label) {
                            let _ = other.destroy();
                        }
                    }
                }
                let _ = app.emit_to("main", SUGGESTIONS_CLOSED_EVENT, ());
            }
            // Either 超级鹰眼's own close box (MoveListFrame closing → toggleBadMoves): both close,
            // the primary one's placement is written and the main window turns it off.
            WindowEvent::CloseRequested { .. } if matches!(window.label(), HAWKEYE_WINDOW | HAWKEYE_SUB_WINDOW) => {
                let app = window.app_handle();
                let shared = app.state::<State>();
                if let Some(primary) = app.get_webview_window(HAWKEYE_WINDOW) {
                    record_hawkeye(&shared, &mut shared.workbench.lock().unwrap(), &primary);
                }
                for label in [HAWKEYE_WINDOW, HAWKEYE_SUB_WINDOW] {
                    if label != window.label() {
                        if let Some(other) = app.get_webview_window(label) {
                            let _ = other.destroy();
                        }
                    }
                }
                let _ = app.emit_to("main", HAWKEYE_CLOSED_EVENT, ());
            }
            // 超级鹰眼 moved or resized: its latest normal bounds, kept if it closes maximized.
            WindowEvent::Moved(_) | WindowEvent::Resized(_) if window.label() == HAWKEYE_WINDOW => {
                normal_bounds::tracked(window, keep_hawkeye_bounds);
            }
            // 抓取死活题's overlay closed by the window manager: its capture is cancelled.
            WindowEvent::CloseRequested { .. } if window.label().starts_with(tsumego_capture::WINDOW_PREFIX) => {
                tsumego_capture::overlay_closing(window.app_handle(), window.label());
            }
            // 批量分析进度表's own close box closes only it (AnalysisTable's JFrame does not exit).
            WindowEvent::CloseRequested { .. } if window.label() == BATCH_WINDOW => {}
            // AI 解说 is a modeless dialog (TeacherDialog DISPOSE_ON_CLOSE): it closes alone; its
            // request is cancelled on Destroyed above.
            // 在线棋谱's close box hides it (a JFrame's HIDE_ON_CLOSE): its tabs stay for the next
            // opening, except OGS 棋谱, which starts empty (DISPOSE_ON_CLOSE).
            WindowEvent::CloseRequested { api, .. } if window.label() == online_kifu::WINDOW => {
                api.prevent_close();
                online_kifu::closing(window.app_handle());
            }
            // 独立棋局控制面板's close box hides it (a JDialog's HIDE_ON_CLOSE).
            WindowEvent::CloseRequested { api, .. } if window.label() == control_panel::LABEL => {
                api.prevent_close();
                control_panel::closing(window.app_handle());
            }
            // GTP 控制台's close box hides it (GtpConsolePane windowClosing → toggleGtpConsole).
            WindowEvent::CloseRequested { api, .. } if window.label() == gtp_console::LABEL => {
                api.prevent_close();
                gtp_console::closing(window.app_handle());
            }
            // GTP 控制台 moved or resized: its latest normal bounds, kept if it closes maximized.
            WindowEvent::Moved(_) | WindowEvent::Resized(_) if window.label() == gtp_console::LABEL => {
                gtp_console::tracked(window.app_handle());
            }
            // 黑白胜率大字's close box closes it: its bounds are kept and its page ends.
            WindowEvent::CloseRequested { .. } if window.label() == big_winrate::LABEL => {
                big_winrate::closing(window.app_handle());
            }
            WindowEvent::CloseRequested { .. } if window.label() == "commentary" => {}
            // 棋盘同步工具's float board has no close of its own: the helper shows and hides it,
            // and Alt+F4 there must not take the main window's exit path.
            WindowEvent::CloseRequested { api, .. } if window.label() == floatboard::LABEL => api.prevent_close(),
            // The 弈客 web window hides (HIDE_ON_CLOSE; BrowserFrame windowClosing keeps its
            // bounds first).
            WindowEvent::CloseRequested { api, .. } if yike_browser::hides_on_close(window.label()) => {
                api.prevent_close();
                yike_browser::hide(window);
            }
            // The portable program's first start: closing its question quits, after a copy under
            // way has stopped.
            WindowEvent::CloseRequested { api, .. } if window.label() == portable_start::LABEL => {
                if portable_start::closing(window.app_handle()) {
                    api.prevent_close();
                }
            }
            WindowEvent::CloseRequested { api, .. } => {
                let app = window.app_handle();
                let shared = app.state::<State>();
                if !prepare_exit(app, &shared) {
                    api.prevent_close();
                } else {
                    // Java exits with the main window; the tool windows must not keep the
                    // application running.
                    for label in [SUGGESTIONS_WINDOW, SUGGESTIONS_SUB_WINDOW, HAWKEYE_WINDOW, HAWKEYE_SUB_WINDOW, BATCH_WINDOW, online_kifu::WINDOW, independent::MAIN, independent::SUB, floatboard::LABEL, control_panel::LABEL, big_winrate::LABEL, gtp_console::LABEL] {
                        if let Some(frame) = app.get_webview_window(label) {
                            let _ = frame.destroy();
                        }
                    }
                    tsumego_tool::shutdown(app);
                    yike_browser::destroy(app);
                }
            }
            // Tauri's `unstable` feature (the 弈客 web window's child webviews) makes every
            // window's page a child view: macOS then gives a focused window's keys to the window
            // itself, not its page, until a click. A one-page window hands them to its page, as
            // Java's frames take the keys once active.
            #[cfg(target_os = "macos")]
            WindowEvent::Focused(true) => {
                if matches!(window.label(), "main" | tsumego_tool::LABEL) {
                    tsumego_tool::changed(window.app_handle());
                }
                if let [page] = window.webviews().as_slice() {
                    let _ = page.set_focus();
                }
            }
            _ => {}
        })
        // Tauri's `unstable` feature (the 弈客 web window's child webviews) makes every window's
        // page a child view, whose dropped files arrive as the page's events, not the window's.
        // Only the main window's drops open files: one on the portable program's first-start
        // question is ignored, even when it is handled after the answer has started the program.
        .on_webview_event(|webview, event| {
            if let WebviewEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
                if webview.label() == "main" {
                    dropped(webview.app_handle(), paths);
                }
            }
        })
        .invoke_handler(handlers())
        .build(context);
    match app {
        Ok(app) => app.run(|app, event| {
            // Before the program has started (the portable program's first-start question) there is
            // nothing of it to end.
            if let RunEvent::ExitRequested { api, .. } = event {
                if let Some(shared) = app.try_state::<State>() {
                    if !prepare_exit(app, &shared) {
                        api.prevent_exit();
                    } else {
                        tsumego_tool::shutdown(app);
                    }
                }
            } else if let RunEvent::Exit = event {
                let Some(shared) = app.try_state::<State>() else { return };
                // Every exit path (window close, 退出, 强制退出) ends the engines and waits for
                // their processes, so none is left behind.
                let shared = shared.inner().clone();
                shared.workbench.lock().unwrap().shutdown_strength();
                shared.workbench.lock().unwrap().flush_engine_settings();
                // Only this run's own helper is asked to quit and stopped; the target window is
                // left as it is.
                let save = {
                    let mut wb = shared.workbench.lock().unwrap();
                    wb.readboard_shutdown();
                    wb.close_capture()
                };
                if let Some(job) = save {
                    if let Err(error) = job.write() { eprintln!("Could not save screenshot settings: {error}"); }
                }
                shared.workbench.lock().unwrap().end_engines();
                web_board::stop(app, &shared);
                shared.workbench.lock().unwrap().stop_benchmark();
                shared.workbench.lock().unwrap().cancel_resource_tasks();
                commentary::shutdown(app);
                resources::shutdown();
                tuning::shutdown();
                // An iKataGo password scanned into a draft no save confirmed is not kept.
                if let Some(ikatago) = app.try_state::<Arc<ikatago::Adapter>>() {
                    ikatago.unstage_all();
                }
                online::shutdown();
                shared.processes.wait(Duration::from_secs(4));
                shared.helpers.wait(Duration::from_secs(2));
                shared.log.info(Notice::EnginesEnded);
                shared.log.info(Notice::Exit);
                // A Windows update installs once the program has ended its work.
                update::finish_on_exit(app, &shared);
                let restart = shared.restart_after_exit.load(Ordering::SeqCst);
                if restart { shared.log.info(Notice::Restart); }
                shared.log.0.close();
                if restart {
                    app.cleanup_before_exit();
                    tauri::process::restart(&app.env());
                }
            }
        }),
        Err(e) => {
            startup::report(logs.as_deref(), &startup::Failure::Other(e.to_string()));
            std::process::exit(1);
        }
    }
}

/// The one list of the app's commands, as a handler that also accepts the extra commands given:
/// every build registers the list, and the acceptance build adds only its page report.
/// `ui/tests/registeredCommands.test.ts` reads this list to check the page's `invoke` names.
macro_rules! command_handler {
    ($($extra:tt)*) => {{
        fn typed(handler: impl Fn(tauri::ipc::Invoke) -> bool) -> impl Fn(tauri::ipc::Invoke) -> bool { handler }
        let dispatch = typed(tauri::generate_handler![
            dispatch_command,
            output::exit_picture,
            output::resolve_exit_save,
            output::resolve_exit_games,
            folder::resolve_exit_folder,
            matches::open_match_openings,
            matches::write_match_winrate,
            openings::opening_library_choose,
            openings::import_opening_library,
            openings::opening_library_license,
            appearance::appearance_catalog,
            appearance::appearance_images,
            appearance::appearance_choose_image,
            appearance::strength_choose_model,
            appearance::set_window_appearance,
            stone_sound::stone_sound_file,
            stone_sound::stone_sound_choose,
            stone_sound::stone_sound_choose_many,
            workbench_snapshot,
            search_functions,
            subscribe_workbench,
            unsubscribe_workbench,
            logs_directory,
            diagnostic_history,
            diagnostic_images,
            diagnostic_image,
            log_writes_failed,
            engine_console,
            rule_set_of,
            read_engine_command,
            replace_command_file,
            resources::engine_from_resources,
            open_katago_releases,
            open_katago_parameter_help,
            open_analysis_engine_docs,
            open_project_page,
            app_version,
            update::open_update_release,
            output::recovery_thumbnail,
            open_suggestions_frame,
            close_suggestions_frame,
            open_suggestions_sub,
            close_suggestions_sub,
            set_main_list_columns,
            set_suggestions_columns,
            main_list_columns,
            read_clipboard_text,
            write_clipboard_text,
            window_button_layout,
            window_frame::product_bar,
            keep_on_screen,
            gtk_cancel_first,
            portable_start::portable_start_view,
            portable_start::portable_start_copy,
            portable_start::portable_start_cancel,
            portable_start::portable_start_empty,
            portable_start::portable_start_close,
            online_kifu::open_online_kifu,
            online_kifu::online_kifu_request,
            online_kifu::online_kifu_opened,
            yike_browser::open_yike_browser,
            yike_browser::yike_browser_back,
            yike_browser::yike_browser_navigate,
            open_hawkeye,
            show_hawkeye,
            reveal_hawkeye,
            open_commentary,
            commentary::commentary_api_key_draft,
            close_hawkeye,
            close_hawkeye_sub,
            set_hawkeye_layout,
            independent::open_independent_board,
            independent::close_independent_board_window,
            floatboard::show_float_board,
            floatboard::hide_float_board,
            open_batch_table,
            control_panel::toggle_control_panel,
            control_panel::reopen_control_panel,
            gtp_console::show_gtp_console,
            gtp_console::hide_gtp_console,
            gtp_console::reopen_gtp_console,
            big_winrate::toggle_big_winrate,
            on_top::set_window_on_top,
            tsumego_tool::tsumego_tool,
            tsumego_tool::tsumego_tool_input,
            tsumego_tool::tsumego_tool_window,
            tsumego_capture::tsumego_capture_access,
            tsumego_capture::start_tsumego_capture,
            tsumego_capture::tsumego_capture_overlay,
            tsumego_capture::tsumego_capture_picture,
            tsumego_capture::tsumego_capture_preview,
            tsumego_capture::tsumego_capture_problem,
            tsumego_capture::tsumego_capture_finish,
            tsumego_capture::tsumego_capture_cancel,
            tsumego_capture::tsumego_capture_hide_main,
            tsumego_image::tsumego_image_open,
            tsumego_image::tsumego_image_paste,
            tsumego_image::tsumego_image_picture,
            tsumego_image::tsumego_image_preview,
            tsumego_image::tsumego_image_problem,
            tsumego_image::tsumego_image_close,
            $($extra)*
        ]);
        move |invoke| tsumego_tool::gate(invoke, &dispatch)
    }};
}

#[cfg(not(feature = "acceptance"))]
fn handlers() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    command_handler!()
}

#[cfg(feature = "acceptance")]
fn handlers() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    command_handler!(acceptance::acceptance_ui_report)
}
