// The only bridge to the Rust side. Mutating UI entries send `Command` through `dispatch`;
// immutable function search is independent of the workbench and its lock; the 规则面板's rule set
// query only reads it.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import type { ApiError, AppearanceCatalog, AppearanceSettings, Command, CommandFile, CommandReading, CommandReply, CommandResult, ConsoleLineView, DiagnosticHistory, DiagnosticSelection, EngineProfile, FunctionMatch, GomokuRule, Language, LogsStatus, RecordReplaced, ResourceEngineChoice, SlotRef, SlotThumbnail, ThemeImages, ThemeSettings, WorkbenchView } from "./generated";

/** Called just before a request that can show a native modal dialog (a file or folder chooser)
 *  goes to the Rust side, so what a modal dialog ends (布局编辑模式) ends before it shows. */
const nativeDialogListeners: (() => void)[] = [];

export function onNativeDialog(listener: () => void): void {
  nativeDialogListeners.push(listener);
}

/** A native modal dialog is about to show. */
export function nativeDialog(): void {
  for (const listener of nativeDialogListeners) listener();
}

/** Whether the adapter answers `command` through a native chooser (src-tauri: every
 *  `blocking_pick_*` / `blocking_save_file`): always, or when it names no path. 保存 chooses only
 *  for a record without a file of its own; its caller tells (app.ts saveRecord). */
function chooses(command: Command): boolean {
  switch (command.type) {
    case "ChooseAndOpenRecord":
    case "ChooseAndSaveRecord":
    case "ExportRecord":
    case "ExportImage":
    case "ExportTable":
    case "ExportDiagnostics":
    case "CloudImportQr":
    case "ChooseQuickLinkProgram":
    case "ChooseJavaFolder":
      return true;
    case "Batch":
      return command.op.type === "Choose" || command.op.type === "AddFiles";
    case "FailedGame":
      return command.op.type === "ChooseAndSave";
    case "SshCredential":
      return command.op.type === "ChooseKeyFile";
    case "Contribution":
      return command.op.type === "ChooseFile";
    case "Tsumego":
      return command.op.op === "ExportProblemSgf";
    case "Tuning":
      return command.op.type === "Scan" || command.op.type === "ScanIkatago" || command.op.type === "ReplaceCommandFile";
    case "Resource": {
      const op = command.op;
      if (op.type === "ChooseLocalEngine") return op.choice.executable === null || op.choice.config === null || op.choice.weight === null;
      return (op.type === "ImportPackage" || op.type === "ImportWeight" || op.type === "ImportHumanSlModel") && op.path === null;
    }
    default:
      return false;
  }
}

let replaced: RecordReplaced | null = null;

/** The record the last command of this page that replaced the open one made (a new board, a
 *  game on a new board), and the view number it holds until: views up to `after` may still show
 *  the record that was replaced. */
export function lastReplaced(): RecordReplaced | null {
  return replaced;
}

/** What a command sent for a record is answered when another record is open by then: it did
 *  nothing. To a caller that does not ask it is an `Unchanged` like any other; a dialog compares
 *  its answer with this one (`===`) and closes without a word, undoing what its opening did. */
export const OTHER_RECORD: CommandResult = Object.freeze({ type: "Unchanged" });

/** The first published view known to include the capture decision, not a save receipt. */
export type DesktopResult = CommandResult & { captureView?: number };

/** Sends `command` for the record `document`: the one a dialog was opened on, or the one the
 *  page shows (app.ts shownRecord). A command that acts on the open record does nothing, and
 *  answers `OTHER_RECORD`, when the core has another record open by then; commands of no record
 *  (settings, engines, layouts) run whatever is open. Null names no record. */
export async function dispatch(command: Command, document: number | null, toolPosition?: { revision: number; node: number; numberView?: number }): Promise<DesktopResult> {
  if (chooses(command)) nativeDialog();
  const reply = await invoke<CommandReply & { numberView?: number; captureView?: number }>("dispatch_command", { command, document, toolPosition });
  if (toolPosition && reply.numberView !== undefined) toolPosition.numberView = reply.numberView;
  if (reply.replaced) replaced = reply.replaced;
  if (reply.other_record) return OTHER_RECORD;
  const result: DesktopResult = reply.result;
  if (reply.captureView !== undefined) result.captureView = reply.captureView;
  return result;
}

export function searchFunctions(query: string, language: Language): Promise<FunctionMatch[]> {
  return invoke<FunctionMatch[]>("search_functions", { query, language });
}

/** 规则面板: the rule set `rules` (KataGo rules JSON) and `komi` are, by id. Null: no rule set
 *  (自定义). */
export function ruleSetOf(rules: string, komi: number): Promise<string | null> {
  return invoke<string | null>("rule_set_of", { rules, komi });
}

/** 引擎列表: whether `profile` (an entry, possibly unsaved) runs on another host, and the program,
 *  weights and config it names when it is a local KataGo engine. The core reads the command line;
 *  the UI keeps no parser. */
export function readEngineCommand(profile: EngineProfile): Promise<CommandReading> {
  return invoke<CommandReading>("read_engine_command", { profile });
}

/** 引擎列表's 程序 / 权重 / 配置 lists: `command` with only `file`'s value replaced by `path`. Rejects
 *  with the product text key of why the line stays as it was (commandFileMissing,
 *  commandFileUnquotable). */
export function replaceCommandFile(command: string, file: CommandFile, path: string): Promise<string> {
  return invoke<string>("replace_command_file", { command, file, path });
}

/** 从已下载资源新建: the entry 确认引擎配置 would add for an installed package (`engine`), a downloaded
 *  weight and the shared GTP config, without an identity and unsaved. Rejects with the message key
 *  of why the files cannot make one. */
export function engineFromResources(engine: ResourceEngineChoice, weight: string): Promise<EngineProfile> {
  return invoke<EngineProfile>("engine_from_resources", { engine, weight });
}

export function snapshot(): Promise<WorkbenchView> {
  return invoke<WorkbenchView>("workbench_snapshot");
}

/** The program's version as users see it (`next-YYYY-MM-DD.N`, or the version itself when it is
 *  not a release date). */
export function appVersion(): Promise<string> {
  return invoke<string>("app_version");
}

export function logWritesFailed(): Promise<boolean> {
  return invoke<boolean>("log_writes_failed");
}

export interface ImageInventory { id: string; times: number[]; offset: number; total: number; limit: number; gaps: boolean }

export function diagnosticImages(selection: DiagnosticSelection, continuation: [string, number, number[]] | null = null): Promise<ImageInventory> {
  return invoke("diagnostic_images", { selection, continuation });
}

export function diagnosticImage(id: string, index: number | null): Promise<ArrayBuffer> {
  return invoke("diagnostic_image", { id, index });
}

export function diagnosticHistory(selection: DiagnosticSelection | null): Promise<DiagnosticHistory> {
  return invoke<DiagnosticHistory>("diagnostic_history", { selection });
}

export function logsStatus(): Promise<LogsStatus> {
  return invoke<LogsStatus>("logs_directory");
}

declare global {
  interface Window {
    /** WebView2's host bridge; absent in other webviews. */
    chrome?: { webview?: EventTarget };
  }
}

/** The acceptance channel's `view_hold` fault (acceptance.rs): while on, what this window is
 *  handed through the returned function (the main window its views, a floating board its scenes)
 *  waits and reaches `handler` in order once off, as a page slower than the core would take it.
 *  Only acceptance builds send the event. */
export function holdable<T>(handler: (value: T) => void): (value: T) => void {
  let waiting: T[] | null = null;
  void getCurrentWebviewWindow().listen<boolean>("acceptance-view-hold", (e) => {
    if (e.payload) waiting ??= [];
    else {
      const kept = waiting;
      waiting = null;
      kept?.forEach(handler);
    }
  });
  return (value) => {
    if (waiting) waiting.push(value);
    else handler(value);
  };
}

/** Views come over the channel, or as web messages carrying their JSON where the adapter posts
 *  them that way (WebView2: `ViewSink` in `src-tauri/src/lib.rs`). */
export async function onView(take: (view: WorkbenchView) => void): Promise<UnlistenFn> {
  const handler = holdable(take);
  const channel = new Channel<WorkbenchView>();
  channel.onmessage = handler;
  const webview = window.chrome?.webview;
  // WebView2 dispatches a plain Event carrying `data`, not a MessageEvent.
  const message = (e: Event) => {
    if ("data" in e && typeof e.data === "string") handler(JSON.parse(e.data) as WorkbenchView);
  };
  webview?.addEventListener("message", message);
  const generation = await invoke<number>("subscribe_workbench", { channel });
  return () => {
    channel.onmessage = () => {};
    webview?.removeEventListener("message", message);
    void invoke("unsubscribe_workbench", { generation });
  };
}

export function engineConsole(since: number): Promise<ConsoleLineView[]> {
  return invoke<ConsoleLineView[]>("engine_console", { since });
}

/** 引擎对战 加载开局SGF: the adapter reads the files (an empty list opens the native multi-file SGF
 *  chooser) and replaces the match openings (Match ReplaceOpenings). */
export function openMatchOpenings(paths: string[]): Promise<CommandResult> {
  if (!paths.length) nativeDialog();
  return invoke<CommandResult>("open_match_openings", { paths });
}

/** The finished game's 胜率图 PNG for 自动保存胜率图, written to the path the core chose. */
export function writeMatchWinrate(game: number, bytes: number[]): Promise<CommandResult> {
  return invoke<CommandResult>("write_match_winrate", { game, bytes });
}

export function onConsole(handler: (lines: ConsoleLineView[]) => void): Promise<UnlistenFn> {
  return listen<ConsoleLineView[]>("engine-console", (event) => handler(event.payload));
}

/** A Java entry whose capability is not migrated yet was used outside the UI (e.g. multi-file drop). */
export function onUnavailable(handler: (capability: string) => void): Promise<UnlistenFn> {
  return listen<string>("capability-unavailable", (e) => handler(e.payload));
}

/** The picture of a 存档与读档 slot as stored (empty when it has none). */
export function recoveryThumbnail(slot: SlotRef): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("recovery_thumbnail", { slot });
}

/** The themes (default first) and the system font families. Read-only. */
export function appearanceCatalog(): Promise<AppearanceCatalog> {
  return invoke<AppearanceCatalog>("appearance_catalog");
}

/** Loadable URLs of the images these values select (custom overrides first). Read-only. */
export function appearanceImages(settings: AppearanceSettings, theme: ThemeSettings): Promise<ThemeImages> {
  return invoke<ThemeImages>("appearance_images", { settings, theme });
}

/** The system chooser for one image file (JFileChooser FILES_ONLY); null when cancelled. */
export function chooseAppearanceImage(): Promise<string | null> {
  nativeDialog();
  return invoke<string | null>("appearance_choose_image");
}

/** 棋力评估 导入模型: the system chooser titled `title` with the "XGBoost strength model (*.json,
 *  *.zip)" filter (JFileChooser.showOpenDialog); null when cancelled. */
export function chooseStrengthModel(title: string): Promise<string | null> {
  nativeDialog();
  return invoke<string | null>("strength_choose_model", { title });
}

/** 落子声: the bytes of the WAV or MP3 file at `path`. Rejects with an ApiError whose message is
 *  why the file is not accepted: stoneSoundUnreadable, stoneSoundTooLarge, stoneSoundUnsupported. */
export function stoneSoundFile(path: string): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("stone_sound_file", { path });
}

/** 落子声 / 读秒声 选择文件…: the system chooser titled `title` with a WAV and MP3 filter named
 *  `filter`; null when cancelled. */
export function chooseStoneSound(title: string, filter: string): Promise<string | null> {
  nativeDialog();
  return invoke<string | null>("stone_sound_choose", { title, filter });
}

/** 读秒声 批量选择文件…: the system multi-file chooser titled `title` with a WAV and MP3 filter
 *  named `filter`; empty when cancelled. */
export function chooseSoundFiles(title: string, filter: string): Promise<string[]> {
  nativeDialog();
  return invoke<string[]>("stone_sound_choose_many", { title, filter });
}

/** 开局库 导入…: the system chooser titled `title` with a text and SGF filter named `filter`; null
 *  when cancelled. */
export function chooseOpeningLibrary(title: string, filter: string): Promise<string | null> {
  nativeDialog();
  return invoke<string | null>("opening_library_choose", { title, filter });
}

/** Imports the library file at `path` (OpeningLibrary Import), with `rule` for a file that names
 *  none. */
export function importOpeningLibrary(path: string, rule: GomokuRule | null): Promise<CommandResult> {
  return invoke<CommandResult>("import_opening_library", { path, rule });
}

/** 查看许可: the built-in 开局库's licence text. */
export function openingLibraryLicense(): Promise<string> {
  return invoke<string>("opening_library_license");
}

export function onPeriodicSave(handler: (document: number, saved: boolean) => void): Promise<UnlistenFn> {
  return listen<[number, boolean]>("periodic-save-result", ({ payload }) => handler(...payload));
}

export function onExitAutoSaveRequest(handler: (request: number) => void): Promise<UnlistenFn> {
  return listen<number>("exit-autosave-request", ({ payload }) => handler(payload));
}

export function sendExitPicture(request: number, thumbnail: SlotThumbnail | null): Promise<void> {
  return invoke("exit_picture", { request, thumbnail });
}

export function onExitSaveFailed(handler: (request: number) => void): Promise<UnlistenFn> {
  return listen<number>("exit-save-failed", ({ payload }) => handler(payload));
}

/** The window is to close with `games` finished games in no file. */
export function onExitUnsavedGames(handler: (request: number, games: number) => void): Promise<UnlistenFn> {
  return listen<[number, number]>("exit-unsaved-games", ({ payload: [request, games] }) => handler(request, games));
}

export function resolveExitGames(request: number, leave: boolean): Promise<void> {
  return invoke("resolve_exit_games", { request, leave });
}

/** The window is to close while the 引擎与棋谱文件夹 is being moved. */
export function onExitFolderMove(handler: () => void): Promise<UnlistenFn> {
  return listen("exit-folder-move", handler);
}

/** Whether to take the move back and exit. */
export function resolveExitFolder(leave: boolean): Promise<void> {
  return invoke("resolve_exit_folder", { leave });
}

export function resolveExitSave(request: number, leave: boolean): Promise<void> {
  return invoke("resolve_exit_save", { request, leave });
}

export function isApiError(e: unknown): e is ApiError {
  return typeof e === "object" && e !== null && "kind" in e && "message" in e;
}
