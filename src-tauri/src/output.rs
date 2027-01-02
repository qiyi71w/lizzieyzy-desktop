//! 文件 > 更多保存, the clipboard copies and 存档与读档 in the platform adapter: system choosers,
//! picture writing off the UI thread, the clipboard, slot loads and the exit automatic save.

use std::path::Path;
use std::time::Duration;

use lizzie_core::api::{
    ApiError, CommandResult, CommentLabels, ErrorKind, ExportKind, FailedGameCommand, RecoveryCommand, SlotRef, SlotThumbnail,
};
use lizzie_core::formats::{self, picture};
use lizzie_core::workbench::{RecoveryStep, Workbench};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;

use lizzie_core::diagnostics::journal::Notice;
use crate::{application, choose_sgf, publish, queue_write, read_record, Shared, State};

/// Without an answer the automatic slot is written without a picture after this long.
const EXIT_AUTOSAVE_WAIT: Duration = Duration::from_secs(2);

/// Always lock the workbench first. The picture, timeout and decision all belong to one
/// close request; closing again after staying must not accept an earlier answer.
#[derive(Default)]
pub struct ExitSave {
    request: u64,
    phase: Phase,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Picture(u64), // document
    Decision(u64),
    Discard(u64),
    Saved(Position),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Position {
    document: u64,
    revision: u64,
    node: u32,
}

impl Position {
    fn current(wb: &Workbench) -> Self {
        Self { document: wb.document().id, revision: wb.document().revision, node: wb.cursor() }
    }
}

impl ExitSave {
    fn begin(&mut self, document: u64) -> u64 {
        self.request += 1;
        self.phase = Phase::Picture(document);
        self.request
    }

    fn decide(&mut self, request: u64, leave: bool, document: u64) -> Option<bool> {
        let Phase::Decision(owner) = self.phase else { return None };
        if self.request != request {
            return None;
        }
        let close = leave && owner == document;
        self.phase = if close { Phase::Discard(owner) } else { Phase::Idle };
        Some(close)
    }

    // A game can advance while the question is open or a manual save is draining.
    // Consent covers that record, whereas a successful write covers only its snapshot.
    fn permits_close(&self, current: Position) -> bool {
        match self.phase {
            Phase::Discard(owner) => owner == current.document,
            Phase::Saved(saved) => saved == current,
            _ => false,
        }
    }
}

/// The close and the finished games whose automatic save failed: they are in no file, so the user
/// is asked once for all of them before they go. Lock it after the workbench and [`ExitSave`].
#[derive(Default)]
pub struct ExitGames {
    request: u64,
    /// The games the open question is about.
    asked: Option<Vec<u64>>,
    /// The games this close may lose, until the user stays.
    given_up: Vec<u64>,
}

impl ExitGames {
    /// Whether the window may close with the games `unsaved` in no file; otherwise the question to
    /// show, as its request and the number of its games. A game that fails while a question is open
    /// gets one of its own after the answer.
    fn admit(&mut self, unsaved: &[u64]) -> Result<(), (u64, usize)> {
        if unsaved.iter().all(|game| self.given_up.contains(game)) {
            return Ok(());
        }
        if self.asked.is_none() {
            self.request += 1;
        }
        let asked = self.asked.get_or_insert_with(|| unsaved.to_vec());
        Err((self.request, asked.len()))
    }

    /// The answer to the question `request`; `None` when that one is not open.
    fn answer(&mut self, request: u64, leave: bool) -> Option<bool> {
        if request != self.request {
            return None;
        }
        let asked = self.asked.take()?;
        if leave {
            self.given_up = asked;
        }
        Some(leave)
    }
}

fn unavailable(e: impl std::fmt::Display) -> ApiError {
    ApiError::new(ErrorKind::Unavailable, e.to_string())
}

// ------------------------------------------------------------------ record exports

/// 保存纯净棋谱 / 带评论 / 纯净分支: the save chooser like "另存为" (last folder, `*.sgf`, the
/// suggested name), then the export (`SgfSaveCoordinator.chooseAndSave(mode)`) of the record
/// `record` it was asked for.
pub async fn export_record(
    app: &AppHandle,
    shared: &State,
    kind: ExportKind,
    suggested_name: String,
    labels: CommentLabels,
    record: Option<u64>,
) -> Result<CommandResult, ApiError> {
    let last_folder = shared.workbench.lock().unwrap().persisted().last_folder.clone();
    let Some(selected) = choose_sgf(app, last_folder, suggested_name).await? else {
        return Ok(CommandResult::Unchanged);
    };
    let target = formats::save_target(&selected);
    if target != selected && Path::new(&target).exists() {
        return Ok(CommandResult::NeedsExportOverwriteConfirmation { kind, path: target });
    }
    Ok(start_export(app, shared, kind, &target, &labels, record))
}

/// Captures export `kind` and hands it to the serial writer. With another record than `record`
/// open by now nothing is exported.
pub fn start_export(
    app: &AppHandle,
    shared: &State,
    kind: ExportKind,
    path: &str,
    labels: &CommentLabels,
    record: Option<u64>,
) -> CommandResult {
    let Some(mut wb) = shared.open_record(record) else {
        return CommandResult::Unchanged;
    };
    let job = wb.begin_export(kind, labels, path);
    drop(wb);
    queue_write(app, shared, job)
}

/// A 人机对局 game whose automatic save failed: "另存为" like the open record's (last folder,
/// `*.sgf`, the name the automatic save had chosen), or giving it up. The open record is not
/// touched.
pub async fn failed_game(app: &AppHandle, shared: &State, id: u64, op: FailedGameCommand) -> Result<CommandResult, ApiError> {
    let target = match op {
        FailedGameCommand::Discard => {
            let done = shared.workbench.lock().unwrap().discard_unsaved_game(id);
            return Ok(crate::changed(app, shared, done));
        }
        FailedGameCommand::SaveTo { path } => path,
        FailedGameCommand::ChooseAndSave => {
            let (name, last_folder) = {
                let wb = shared.workbench.lock().unwrap();
                let Some(name) = wb.unsaved_game_name(id) else { return Ok(CommandResult::Unchanged) };
                (name, wb.persisted().last_folder.clone())
            };
            let Some(selected) = choose_sgf(app, last_folder, name).await? else {
                return Ok(CommandResult::Unchanged);
            };
            let target = formats::save_target(&selected);
            if target != selected && Path::new(&target).exists() {
                return Ok(CommandResult::NeedsOverwriteConfirmation { path: target });
            }
            target
        }
    };
    let job = shared.workbench.lock().unwrap().begin_save_unsaved_game(id, &target);
    Ok(match job {
        Some(job) => {
            let started = queue_write(app, shared, job);
            publish(app, shared);
            started
        }
        None => CommandResult::Unchanged,
    })
}

/// 仅导出原题面 SGF: save chooser (last folder, `*.sgf`, `suggested_name`), then serial write of
/// the pure 原题面 without wall stones or trial variations.
pub async fn export_tsumego_problem(
    app: &AppHandle,
    shared: &State,
    suggested_name: String,
    record: Option<u64>,
) -> Result<CommandResult, ApiError> {
    let last_folder = {
        let Some(wb) = shared.open_record(record) else {
            return Ok(CommandResult::Unchanged);
        };
        if !wb.tsumego_active() {
            return Ok(CommandResult::Unchanged);
        }
        wb.persisted().last_folder.clone()
    };
    let Some(selected) = choose_sgf(app, last_folder, suggested_name).await? else {
        return Ok(CommandResult::Unchanged);
    };
    let target = formats::save_target(&selected);
    if target != selected && Path::new(&target).exists() {
        return Ok(CommandResult::NeedsTsumegoProblemOverwriteConfirmation { path: target });
    }
    start_export_tsumego_problem(app, shared, &target, record)
}

/// Captures a pure 原题面 SGF export and hands it to the serial writer.
pub fn start_export_tsumego_problem(
    app: &AppHandle,
    shared: &State,
    path: &str,
    record: Option<u64>,
) -> Result<CommandResult, ApiError> {
    let Some(mut wb) = shared.open_record(record) else {
        return Ok(CommandResult::Unchanged);
    };
    if !wb.tsumego_active() {
        return Ok(CommandResult::Unchanged);
    }
    let job = wb.begin_export_tsumego_problem(path, &application(app))?;
    drop(wb);
    Ok(queue_write(app, shared, job))
}

/// 复制棋谱到剪贴板.
pub fn copy_record(app: &AppHandle, shared: &State, record: Option<u64>) -> Result<CommandResult, ApiError> {
    let Some(wb) = shared.open_record(record) else {
        return Ok(CommandResult::Unchanged);
    };
    let text = wb.record_text(&application(app));
    drop(wb);
    app.clipboard().write_text(text).map_err(unavailable)?;
    Ok(CommandResult::Done)
}

// ------------------------------------------------------------------ pictures

/// 保存主棋盘截图 / 小棋盘截图 / 胜率图: the picture chooser (Java's four filters, PNG first; the
/// last picture folder), then the picture in the format of the chosen name.
pub async fn export_image(app: &AppHandle, shared: &State, png: String) -> Result<CommandResult, ApiError> {
    let png = picture::png_from_base64(&png).map_err(|e| ApiError::new(ErrorKind::InvalidArgument, e))?;
    let folder = shared.workbench.lock().unwrap().picture_folder();
    let start_dir = crate::chooser_start(app, folder);
    let dialog = app.dialog().clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut builder = dialog.file();
        for (name, extensions) in picture::FILTERS {
            builder = builder.add_filter(*name, extensions);
        }
        if let Some(dir) = start_dir {
            builder = builder.set_directory(dir);
        }
        builder.blocking_save_file()
    })
    .await
    .map_err(unavailable)?;
    let Some(selected) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(CommandResult::Unchanged);
    };
    let selected = selected.to_string_lossy().into_owned();
    shared.workbench.lock().unwrap().remember_picture_folder(&selected);
    let (target, _) = picture::picture_target(&selected);
    if target != selected && Path::new(&target).exists() {
        return Ok(CommandResult::NeedsImageOverwriteConfirmation { path: target });
    }
    Ok(write_picture(shared, target, png).await)
}

/// Writes a picture to a known path (after the replace prompt), exactly as named.
pub async fn export_image_to(shared: &State, path: String, png: String) -> Result<CommandResult, ApiError> {
    let png = picture::png_from_base64(&png).map_err(|e| ApiError::new(ErrorKind::InvalidArgument, e))?;
    Ok(write_picture(shared, path, png).await)
}

async fn write_picture(shared: &State, path: String, png: Vec<u8>) -> CommandResult {
    let target = path.clone();
    let folder = shared.workbench.lock().unwrap().folder_guard();
    let result = tauri::async_runtime::spawn_blocking(move || {
        if let Some(refusal) = folder.refusal(Path::new(&target)) {
            return Err(refusal);
        }
        let (_, format) = picture::picture_target(&target);
        let bytes = picture::encode(&png, format)?;
        formats::write_file_atomic(Path::new(&target), &bytes).map_err(|e| e.to_string())
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match result {
        Ok(()) => {
            shared.log.info(Notice::PictureWritten);
            CommandResult::Exported { path }
        }
        Err(detail) => {
            shared.log.warn(Notice::PictureFailed);
            CommandResult::ExportFailed { path, detail }
        }
    }
}

/// 复制主棋盘到剪贴板 / 复制小棋盘到剪贴板.
pub fn copy_image(app: &AppHandle, shared: &State, png: &str) -> Result<CommandResult, ApiError> {
    let png = picture::png_from_base64(png).map_err(|e| ApiError::new(ErrorKind::InvalidArgument, e))?;
    let (rgba, width, height) = picture::rgba(&png).map_err(|e| ApiError::new(ErrorKind::InvalidArgument, e))?;
    app.clipboard()
        .write_image(&tauri::image::Image::new_owned(rgba, width, height))
        .map_err(|e| {
            shared.log.warn(Notice::ClipboardFailed);
            unavailable(e)
        })?;
    Ok(CommandResult::Done)
}

// ------------------------------------------------------------------ 存档与读档

/// `record`: the record a save into a slot is held to (`Workbench::command_record`); with
/// another record open by now nothing is written.
pub fn recovery(app: &AppHandle, shared: &State, op: RecoveryCommand, record: Option<u64>) -> Result<CommandResult, ApiError> {
    let periodic = matches!(op, RecoveryCommand::AutoSave { .. });
    let automatic = periodic || matches!(op, RecoveryCommand::ExitAutoSave { .. });
    let Some(mut wb) = shared.open_record(record) else { return Ok(CommandResult::Unchanged) };
    // A timer racing the close cannot mark the record unclean after a successful exit save.
    if automatic && shared.exit_save.lock().unwrap().phase != Phase::Idle {
        return Ok(CommandResult::Unchanged);
    }
    let document = wb.document().id;
    let step = wb.recovery_command(op, &application(app));
    drop(wb);
    if periodic {
        let _ = app.emit_to("main", "periodic-save-result", (document, step.is_ok()));
    }
    let step = match step {
        Ok(s) => s,
        Err(e) => {
            shared.log.warn(Notice::SlotFailed);
            return if automatic { Ok(CommandResult::Unchanged) } else { Err(e) };
        }
    };
    match step {
        RecoveryStep::Load { ticket, path } => {
            read_record(app, shared, ticket, path);
            Ok(CommandResult::OpenStarted { ticket })
        }
        RecoveryStep::Changed(changed) => {
            if changed {
                publish(app, shared);
            }
            Ok(if changed {
                CommandResult::Done
            } else {
                CommandResult::Unchanged
            })
        }
    }
}

/// The picture of a slot (empty when it has none), as raw bytes.
#[tauri::command]
pub fn recovery_thumbnail(state: tauri::State<'_, State>, slot: SlotRef) -> tauri::ipc::Response {
    let bytes = state.workbench.lock().unwrap().slot_thumbnail(slot).unwrap_or_default();
    tauri::ipc::Response::new(bytes)
}

/// Called with the workbench locked: whether no finished game would be lost, or the user lets
/// them go. Otherwise the page asks (again, when a close during startup preceded its listener).
pub fn exit_games(app: &AppHandle, shared: &Shared, wb: &Workbench) -> bool {
    match shared.exit_games.lock().unwrap().admit(&wb.unsaved_games()) {
        Ok(()) => true,
        Err(question) => {
            let _ = app.emit_to("main", "exit-unsaved-games", question);
            false
        }
    }
}

#[tauri::command]
pub fn resolve_exit_games(app: AppHandle, state: tauri::State<'_, State>, request: u64, leave: bool) {
    let answer = state.exit_games.lock().unwrap().answer(request, leave);
    match answer {
        Some(true) => close_main(&app),
        Some(false) => cancel_exit(&state),
        None => {}
    }
}

pub(crate) fn cancel_exit(shared: &Shared) {
    use std::sync::atomic::Ordering;
    shared.restart_after_exit.store(false, Ordering::SeqCst);
    shared.close_after_saves.store(false, Ordering::SeqCst);
    shared.java_imports.stay();
    shared.exit_games.lock().unwrap().given_up.clear();
}

#[tauri::command]
pub fn resolve_exit_save(app: AppHandle, state: tauri::State<'_, State>, request: u64, leave: bool) {
    let wb = state.workbench.lock().unwrap();
    let decision = state.exit_save.lock().unwrap().decide(request, leave, wb.document().id);
    match decision {
        Some(true) => {
            drop(wb);
            close_main(&app);
        }
        Some(false) => cancel_exit(&state),
        None => {}
    }
}

#[tauri::command]
pub async fn exit_picture(app: AppHandle, state: tauri::State<'_, State>, request: u64, thumbnail: Option<SlotThumbnail>) -> Result<(), ()> {
    write_exit(&app, &state, request, thumbnail);
    Ok(())
}

fn write_exit(app: &AppHandle, shared: &Shared, request: u64, thumbnail: Option<SlotThumbnail>) {
    let mut wb = shared.workbench.lock().unwrap();
    let mut exit = shared.exit_save.lock().unwrap();
    let Phase::Picture(document) = exit.phase else { return };
    if exit.request != request {
        return;
    }
    let current = Position::current(&wb);
    if current.document != document {
        exit.phase = Phase::Idle;
        cancel_exit(shared);
        return;
    }
    let result = wb.recovery_command(RecoveryCommand::ExitAutoSave { thumbnail }, &application(app));
    exit.phase = if result.is_ok() { Phase::Saved(current) } else { Phase::Decision(document) };
    drop(exit);
    drop(wb);
    match result {
        Ok(_) => {
            shared.log.info(Notice::AutoSaved);
            close_main(app);
        }
        Err(_) => {
            shared.log.warn(Notice::AutoSaveFailed);
            let _ = app.emit_to("main", "exit-save-failed", request);
        }
    }
}

pub(crate) fn close_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.close();
    }
}

/// Called with the workbench locked, including on the final close after any pending saves.
pub fn exit_saved(app: &AppHandle, shared: &Shared, wb: &Workbench) -> bool {
    let mut exit = shared.exit_save.lock().unwrap();
    if exit.permits_close(Position::current(wb)) {
        return true;
    }
    match exit.phase {
        Phase::Discard(_) => {
            // The record changed after the answer but before the window could close.
            exit.phase = Phase::Idle;
            cancel_exit(shared);
            return false;
        }
        Phase::Picture(_) => return false,
        Phase::Decision(_) => {
            // A close during startup may have preceded the WebView listener.
            let _ = app.emit_to("main", "exit-save-failed", exit.request);
            return false;
        }
        _ if !wb.auto_save_on_exit() => return true,
        _ => {}
    }
    let request = exit.begin(wb.document().id);
    drop(exit);
    let _ = app.emit_to("main", "exit-autosave-request", request);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(EXIT_AUTOSAVE_WAIT);
        let shared = app.state::<State>();
        write_exit(&app, &shared, request, None);
    });
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_close_asks_once_for_all_unsaved_games_and_loses_only_those() {
        let mut exit = ExitGames::default();
        assert_eq!(exit.admit(&[]), Ok(()));
        // Two games, one question; closing again meanwhile shows no second one.
        assert_eq!(exit.admit(&[4, 7]), Err((1, 2)));
        assert_eq!(exit.admit(&[4, 7]), Err((1, 2)));
        // Going back: the next close asks again, and the old answer counts no more.
        assert_eq!(exit.answer(1, false), Some(false));
        assert_eq!(exit.answer(1, true), None);
        assert_eq!(exit.admit(&[4, 7]), Err((2, 2)));
        // One more save fails while the question is open: the answer does not cover that game.
        assert_eq!(exit.admit(&[4, 7, 9]), Err((2, 2)));
        assert_eq!(exit.answer(2, true), Some(true));
        assert_eq!(exit.admit(&[4, 7, 9]), Err((3, 3)));
        assert_eq!(exit.answer(3, true), Some(true));
        assert_eq!(exit.admit(&[4, 7, 9]), Ok(()));
        // The close goes on over several events; a game saved meanwhile changes nothing.
        assert_eq!(exit.admit(&[9]), Ok(()));
    }

    #[test]
    fn failed_exit_consent_expires_on_stay_retry_and_record_change() {
        let mut exit = ExitSave::default();
        let first = exit.begin(3);
        exit.phase = Phase::Decision(3);
        assert_eq!(exit.decide(first, false, 3), Some(false));
        assert_eq!(exit.phase, Phase::Idle);
        assert_eq!(exit.decide(first, true, 3), None);

        let retry = exit.begin(3);
        exit.phase = Phase::Decision(3);
        assert_eq!(exit.decide(first, true, 3), None);
        assert_eq!(exit.decide(retry, true, 4), Some(false));
        assert_eq!(exit.phase, Phase::Idle);
    }

    #[test]
    fn exit_anyway_covers_moves_in_the_same_record_but_a_save_only_covers_its_position() {
        let mut exit = ExitSave::default();
        let position = Position { document: 3, revision: 7, node: 1 };
        let moved = Position { revision: 8, node: 2, ..position };
        let request = exit.begin(position.document);
        exit.phase = Phase::Decision(position.document);
        assert_eq!(exit.decide(request, true, moved.document), Some(true));
        assert_eq!(exit.decide(request, false, moved.document), None);
        assert!(exit.permits_close(moved));
        assert!(!exit.permits_close(Position { document: 4, ..moved }));

        exit.phase = Phase::Saved(position);
        assert!(exit.permits_close(position));
        assert!(!exit.permits_close(moved));
        assert!(!exit.permits_close(Position { node: 2, ..position }));
    }
}
