// Import of LizzieYzy Next (Java) settings: choose the Java settings folder, preview what is taken
// over and what needs attention, confirm credentials and replacements, then read the report.
// Java has no counterpart; each step is grouped rows (engine/controls.ts) with the engine table as
// full-width content, and a footer: 预览 or 导入 with 取消, then 关闭 under the report.
// The preview's and the report's content (previewParts, reportParts) are also the guide's 导入设置
// step (onboarding/importStep.ts). The core reads and writes; this dialog only holds the user's
// choices until "导入".
import { registerViewHandler, run, state } from "./app";
import type {
  EngineProblem,
  ImportEngineView,
  ImportFileView,
  ImportFailure,
  ImportItemView,
  ImportPreviewView,
  ImportReason,
  ImportReportView,
  ImportSlotView,
  ImportStatus,
  ImportTarget,
} from "./contract/generated";
import { openDiagnostics } from "./diagnostics";
import { formPanel, message } from "./dialogs";
import { configChoices } from "./javaConfigChoices";
import { keptSwitches, switchSubjects, type ImportChoices } from "./javaImportChoices";
import { product, t } from "./i18n";
import { button, checkbox, footer, groupTitle, input, primaryButton, row, segmented, switchRow } from "./engine/controls";
import { engineSelection, engineResults, type ImportAction, type ImportNavigation } from "./javaEngineSelection";
import { customPdaTitle } from "./engine/customPda";
import { programFolderRow } from "./javaImportProgram";
import { copyTag, copyVerdict, fileLines, IMPORT_COPY_STOPPED, passwordRefusal } from "./javaImportCopy";
import type { JavaEngineFiles, JavaImportCopyView } from "./contract/generated";
import { size } from "./setup/setupText";
import { dispatch } from "./contract/client";
import { tagged } from "./setup/card";
import "./setup/setup.css";
import "./javaImport.css";

let opened = false;

interface EditorActions {
  settings(): void;
  resources(): void;
}
type ImportForm = { body: HTMLElement; editor: EditorActions; signal: AbortSignal; enginesOnly: boolean } & ImportNavigation;
type ImportDialog = ImportForm & { close(): Promise<void> };

/** Help can choose a scope; Add in the engine catalog only appends. */
export async function openJavaImport(editor: EditorActions & { settleEngineDraft(): Promise<boolean> }, enginesOnly: boolean): Promise<void> {
  if (opened || !state.view) return;
  opened = true;
  const body = document.createElement("div");
  body.className = "java-import";
  try {
    if (!(await editor.settleEngineDraft())) return;
    // The menu item's "…" says it opens a dialog; the dialog's own title does not.
    const title = enginesOnly ? product("jei_menu").replace(/(…|\.\.\.)$/, "") : product("importTitle");
    const dialog = formPanel(title, body, async () => !body.inert);
    const closing = new AbortController();
    showSource({ body, close: dialog.close, editor, enginesOnly, signal: closing.signal });
    await dialog.closed;
    closing.abort();
    // Closing the dialog while the engine files are copied stops the copy: nothing is imported.
    if (state.view?.java_import.copy?.plan === null) void dispatch({ type: "CancelJavaImportCopy" }, null);
  } finally {
    opened = false;
  }
}

function text(tag: string, content: string, className = ""): HTMLElement {
  const el = document.createElement(tag);
  el.textContent = content;
  if (className) el.className = className;
  return el;
}

export function failureText(f: ImportFailure): string {
  switch (f.type) {
    case "NoConfig": return product("importNoConfig", f.path);
    case "Invalid": return product("importInvalid", f.path, f.detail);
    case "Unreadable": return product("importUnreadable", f.path, f.detail);
  }
}

let names = 0;

/** A row whose `wide` part (a folder path, the folders found) takes the whole line under its name,
 *  its note `sub` and `controls`; a path field is named by the row. */
function wideRow(host: HTMLElement, title: string, sub: string, wide: HTMLElement, ...controls: HTMLElement[]): HTMLElement {
  const r = row(host, title, sub, ...controls);
  r.classList.add("java-import-wide");
  const name = r.querySelector<HTMLElement>(".ds-row-title")!;
  name.id ||= `java-import-name-${++names}`;
  if (wide instanceof HTMLInputElement) {
    wide.setAttribute("aria-labelledby", name.id);
    const note = r.querySelector<HTMLElement>(".ds-row-sub");
    if (note) {
      note.id = `${name.id}-note`;
      wide.setAttribute("aria-describedby", note.id);
    }
  }
  r.append(wide);
  return r;
}

/** A switch row for a choice the import makes only when asked, keyed `key`. */
function choice(host: HTMLElement, label: string, key: string, sub = ""): HTMLInputElement {
  const box = switchRow(host, label, sub, false).input;
  box.dataset.key = key;
  return box;
}

export function guideEngineImport(body: HTMLElement, editor: EditorActions, signal: AbortSignal, guide: (action: ImportAction | null) => void): void {
  showSource({ body, editor, guide, signal, enginesOnly: true });
}

/** Step 1: the Java settings folder. */
function showSource(dialog: ImportForm, folder = "", program: string | null = null, engines = dialog.enginesOnly): void {
  const { body, editor } = dialog;
  body.replaceChildren();
  body.scrollTop = 0;
  body.append(text("p", product("importIntro")));
  const scope = dialog.enginesOnly ? null : segmented("java-import-scope", [["full", product("jei_full")], ["engines", product("jei_only")]], engines ? "engines" : "full");
  const scopeRow = scope && row(body, product("jei_scope"), product("jei_replace"), scope.el);
  if (scope) {
    scope.inputs[0].dataset.key = "import-full";
    scope.inputs[1].dataset.key = "import-engines-only";
  }
  const path = input(folder || (state.view?.java_import.candidates[0] ?? ""));
  path.className = "java-import-path";
  path.dataset.key = "import-folder";
  const browse = button(product("browse"), async () => {
    const r = await run({ type: "ChooseJavaFolder", program: false });
    if (r?.type === "FolderChosen") { path.value = r.path; update(); }
  });
  browse.dataset.key = "import-browse";
  wideRow(body, product("importFolder"), "", path, browse);
  const candidates = state.view?.java_import.candidates ?? [];
  if (candidates.length) {
    const found = document.createElement("div");
    found.className = "java-import-found";
    candidates.forEach((c, k) => {
      const b = button(c, () => { path.value = c; update(); });
      b.dataset.key = `import-candidate-${k}`;
      found.append(b);
    });
    wideRow(body, product("importFound").replace(/\s*[:：]\s*$/, ""), "", found);
  }
  const programPath = input(program ?? "");
  programPath.dataset.key = "import-program";
  const programRow = wideRow(body, product("importProgramFolder"), product("jei_optional"), programPath, button(product("browse"), async () => {
    const r = await run({ type: "ChooseJavaFolder", program: true });
    if (r?.type === "FolderChosen") { programPath.value = r.path; update(); }
  }));
  const error = text("p", "", "java-import-error");
  error.setAttribute("role", "alert");
  body.append(error);
  let revision = 0;
  const perform = async () => {
    if (!path.value.trim() || preview?.disabled) return;
    const request = ++revision;
    const only = !scope || scope.value() === "engines";
    // A folder name may end with spaces: engines only takes the paths exactly as chosen.
    const config_dir = only ? path.value : path.value.trim();
    const program_dir = only ? (programPath.value.trim() ? programPath.value : null) : program;
    if (preview) preview.disabled = true;
    const r = await run(only ? { type: "PreviewJavaEngines", config_dir, program_dir, previous: null }
      : { type: "PreviewJavaImport", config_dir, program_dir });
    if (!path.isConnected || request !== revision) return;
    update();
    if (r?.type === "JavaImportFailed") {
      error.textContent = failureText(r.failure);
      path.focus();
    } else if (r?.type === "JavaImportPreview" && "close" in dialog) showPreview(dialog, r.preview, config_dir);
    else if (r?.type === "JavaEnginesPreview") {
      const back = (current: string | null) => showSource(dialog, config_dir, current, true);
      engineSelection(body, r.preview, config_dir, program_dir, back, dialog, problemText, dialog.signal, async (id, selected, confirmed, plan, copy_files, credentials) => {
        const result = await run({ type: "AppendJavaEngines", preview: id, selected, confirmed, plan, copy_files, credentials }, undefined,
          key => key === "product.importStale" || key === "product.jei_busy" || key === "product.jei_reopen" || key === IMPORT_COPY_STOPPED);
        if (!body.isConnected) return result;
        body.inert = false;
        if (result?.type === "Refused" && result.message_key === "product.jei_busy") {
          await message(product("importTitle"), product("jei_busy"), "warning");
        } else if (result?.type === "JavaEnginesAppended") {
          engineResults(body, result.rows, dialog, problemText, async id => {
            const index = state.view?.settings.engine.engines.findIndex(entry => entry.id === id) ?? -1;
            if (index < 0) return message(product("importTitle"), product("chosenEngineGone"), "warning");
            if ("close" in dialog) await dialog.close();
            await run({ type: "SwitchEngine", index });
          }, async () => {
            if ("close" in dialog) await dialog.close();
            editor.settings();
          }, editor.resources, openDiagnostics);
        } else if (result?.type === "JavaImportFailed") await message(product("importTitle"), failureText(result.failure), "warning");
        return result;
      });
    }
  };
  const label = product("importPreview");
  const preview = "close" in dialog ? primaryButton(label, perform) : null;
  const update = () => {
    revision++;
    error.textContent = "";
    const enabled = !!path.value.trim();
    if (preview) preview.disabled = !enabled;
    else if ("guide" in dialog) dialog.guide({ label, enabled, perform });
    programRow.hidden = !!scope && scope.value() !== "engines";
    if (scopeRow) scopeRow.querySelector(".ds-row-sub")!.textContent = product(programRow.hidden ? "jei_replace" : "jei_keep");
  };
  path.oninput = programPath.oninput = update;
  if (scope) scope.el.onchange = update;
  update();
  if (preview && "close" in dialog) {
    preview.dataset.key = "import-preview";
    footer(body, { primary: preview, cancel: button(product("cancel"), dialog.close) });
  }
  if (folder) path.focus();
  else if (scope) scope.inputs.find(radio => radio.checked)!.focus();
  else browse.focus();
}

function count(items: ImportItemView[], status: ImportStatus): number {
  return items.filter((i) => i.status === status).length;
}

// Targets that are Java menu items take Java's own wording.
const JAVA_TARGET_LABELS: Partial<Record<ImportTarget, () => string>> = {
  PureNetwork: () => t("Menu.showHeatmap"),
  AppendWinrateToComment: () => t("Menu.appendWinrateToComment"),
  LiveAlwaysGotoLast: () => t("Menu.alwaysGoToLastMove"),
  LiveOpenHtml: () => t("Menu.EnableEnterYikeGame"),
  WinrateGraph: () => t("Menu.winrateGraphSettings"),
  KataEstimate: () => t("Menu.kataEstimate"),
  KataPda: () => t("Menu.chkPDA.toolTopText"),
  KataWrn: () => t("Menu.chkWRN.toolTopText"),
  // 设置KataGo引擎高级参数's 自动加载 and 在工具栏中控制 columns (SetKataEngines.java).
  KataParamAutoLoad: () => t("SetKataEngines.title"),
  KataParamToolbar: () => t("SetKataEngines.title"),
  LeelaOptions: () => t("SetLeelaEngines.title"),
  // KataGoPda 激进度设置 (SetKataPDA.java): mode, ratio / value and 自动加载.
  CustomPda: customPdaTitle,
  Scoring: () => t("BottomToolbar.finalScore"),
  SuggestionsFrame: () => t("Menu.SuggestionList"),
  ExtraMode: () => t("Menu.layoutMode"),
  AutoAnalysis: () => t("StartAnaDialog.title"),
  HumanEngineGame: () => t("Menu.newGame"),
  GameAiTime: () => t("SetAiTimes.title"),
  GameRandomStart: () => t("SetAnaGameRandomStart.title"),
  AutoPlay: () => t("AutoPlay.title"),
  WholeGameVisits: () => t("WholeGameAnalysis.visits.label"),
  Hawkeye: () => t("Menu.hawkEye"),
  // Menu.java:1163 界面 > 面板, 1427 恢复默认面板尺寸, 4509 底部工具栏.
  WorkbenchPanels: () => t("Menu.panel"),
  PanelSizes: () => t("Menu.restoreDefaultPanelSizes"),
  BottomToolbar: () => t("Menu.bottomToolBar"),
  Appearance: () => t("Menu.appearanceTheme"),
  // AI 陪练's last-started settings (HumanSlTraining.title) and the HumanSL model (AutoSetup.humanSlModel).
  HumanSlTraining: () => t("HumanSlTraining.title"),
  HumanSlModel: () => t("AutoSetup.humanSlModel"),
  // AI 解说's teacher.properties (TeacherSettingsDialog title).
  Commentary: () => t("Teacher.settings.title"),
  // 综合设置 > 高级 > 高级与性能 and 日志与分析刷新 (ConfigDialog2.java:3253-3264, 3284-3295).
  LizzieCache: () => t("ConfigDialog2.modern.advanced.cache"),
  StopAtEmptyBoard: () => t("ConfigDialog2.modern.advanced.stopEmpty"),
  AlwaysGtp: () => t("ConfigDialog2.modern.engineHealth.alwaysGtp"),
  AutoCheckEngineAlive: () => t("ConfigDialog2.modern.engineHealth.checkAlive"),
  // 设置 > 同步时不播放落子声 and 同步 > 棋盘同步工具选项 (Menu.java:5547-5556, 4352-4392).
  NoSoundInSync: () => t("Menu.notPlaySoundInSync"),
  ReadBoardStatSync: () => t("Menu.alwaysKeepBoardStatSync"),
  ReadBoardGetFocus: () => t("Menu.readBoardGetFocus"),
  // The 不再提示 of LizzieFrame.showReadBoardWebSocketPonderingNotice.
  ReadBoardPonderingNotice: () => t("ReadBoard.websocketPonderingNotice.title"),
  Diagnostics: () => t("DiagnosticsDialog.title"),
  QuickLinks: () => t("Menu.quickLinks"),
  // 同步 > 野狐棋谱's account, 近期搜索 and 打开棋谱后此窗口.
  FoxKifu: () => t("Menu.foxKifu"),
  // 同步 > 腾讯棋谱's last query, 近期搜索 and 打开棋谱后此窗口.
  TencentKifu: () => t("Menu.tencentKifu"),
  // 引擎 > 远程算力 and 同步 > Web 旁观 (Menu.java remote compute and web board menus).
  Cloud: () => t("Menu.remoteCompute"),
  WebBoard: () => t("Menu.webBoard"),
  // 显示 menus and dialogs these settings belong to (Menu.java, ConfigDialog2, EnginePkConfig).
  Coordinates: () => t("Menu.coordsMenu"),
  NamesOnBoard: () => t("Menu.showNameInBoard"),
  MoveNumbers: () => t("Menu.moveMenu"),
  VariationTree: () => t("Menu.variationPaneSettings"),
  MoveRank: () => t("Menu.moveRankMenu"),
  Suggestions: () => t("Menu.Suggestions"),
  NextMoves: () => t("Menu.nextMoveHint"),
  SubBoard: () => t("Menu.subBoardSettings"),
  AutoQuickAnalysis: () => t("ConfigDialog2.modern.kifu.autoAnalyze"),
  AnalysisEngine: () => t("Menu.flashAnalyzeSettings"),
  QuickModel: () => t("AutoSetup.quickAnalysisModel"),
  StrengthBackground: () => t("HumanSL40.backgroundToggle"),
  StrengthPhaseBounds: () => `${t("PlayerStrengthEstimate.title")} · ${t("PlayerStrengthEstimate.phase.title")}`,
  StrengthModels: () => t("PlayerStrengthEstimate.model"),
  Tsumego: () => t("TsumeGoFrame.title"),
  CaptureTsumego: () => t("CaptureTsumeGoFrame.title"),
  TopToolbar: () => t("Menu.topToolBar"),
  // Menu.java:4897 底部工具栏 > 自定义内容.
  BottomButtons: () => t("Menu.customToolbar"),
  ProblemList: () => t("Menu.commitPane"),
  FlashRange: () => t("Menu.flashAnalyzePartGame"),
  EngineMatch: () => t("EnginePkConfig.title"),
  Contribution: () => t("Menu.contributeMenu"),
  // 综合设置 > 对局与操作 > 显示落子矩形 / 启用点击复盘 (ConfigDialog2.java:3168-3214).
  MoveRect: () => t("ConfigDialog2.modern.interaction.moveRect"),
  ClickReview: () => t("ConfigDialog2.modern.play.clickReview"),
  // The top toolbar's 自由涂鸦 button (Menu.java:8639-8643), whose layer opens with this pen.
  PaintingColor: () => t("Menu.drawPainting.toolTipText"),
  // 显示 > 黑白胜率大字's style, 窗口置顶 and bounds (BigWinrateSettings).
  BigWinrate: () => t("Menu.bigWinrateWindow"),
};

export function targetLabel(target: ImportTarget): string {
  const java = JAVA_TARGET_LABELS[target];
  return java ? java() : product(`target${target}`);
}

/** The settings with `reason`, by what they would set (none last). */
function byTarget(items: ImportItemView[], reason: ImportReason): Map<ImportTarget | null, ImportItemView[]> {
  const groups = new Map<ImportTarget | null, ImportItemView[]>();
  for (const i of items) if (i.reason === reason) groups.set(i.target, [...(groups.get(i.target) ?? []), i]);
  return groups;
}

/** 需要留意: what the import leaves out that the user may need to know or do something about, a
 *  row each with its outcome tagged at the row's end. Settings Java no longer uses, its own
 *  bookkeeping, its window positions and what the user chose not to bring are not shown; every
 *  setting's own result goes to the log. Before the import (`report` false) the credential
 *  switches ask about the credentials; after it, those not copied are named. */
function attention(host: HTMLElement, items: ImportItemView[], engines: ImportEngineView[], slots: ImportSlotView[], report: boolean): void {
  const leftOut = product(report ? "attnLeftOut" : "attnLeaveOut");
  const label = (target: ImportTarget | null) => target ? targetLabel(target) : product("attnOtherTitle");
  const notes: [string, string, string][] = [];
  for (const e of engines) {
    if (e.status !== "Imported") notes.push([product("attnEngine", e.name), product(e.reason ? `reason${e.reason}` : `status${e.status}`), leftOut]);
  }
  if (report) {
    // A default or last engine left out with its engine (named in `detail`) has the engine's row.
    const notCopied = items.filter((i) => !i.detail);
    for (const target of byTarget(notCopied, "CredentialNotConfirmed").keys()) notes.push([label(target), product("attnNotCopied"), product("attnNotCopiedTag")]);
    for (const target of byTarget(items, "SessionOnly").keys()) notes.push([label(target), product("reasonSessionOnly"), product("attnSessionTag")]);
  }
  for (const [target, list] of byTarget(items, "Unreadable")) {
    notes.push([label(target), product("attnUnreadable", list.map((i) => i.detail ?? i.key).join(product("obWordSep"))), leftOut]);
  }
  for (const [target, list] of byTarget(items, "InvalidValue")) notes.push([label(target), product("attnInvalid", list.length), leftOut]);
  // 五子棋无提子规则 that was on: this product has no such setting; Gomoku is a record of its own 棋类.
  if (items.some((i) => i.reason === "GomokuRecord")) notes.push([t("ConfigDialog2.modern.advanced.noCapture"), product("attnGomoku"), leftOut]);
  // Credentials with a target come over only through that target's own credential choice.
  const secrets = items.filter((i) => i.reason === "Credential" && !i.target).length;
  if (secrets) notes.push([product("attnSecretsTitle"), product("attnSecrets", secrets), leftOut]);
  const unknown = items.filter((i) => i.reason === "NotYetAvailable").length;
  if (unknown) notes.push([product("attnOtherTitle"), product("attnOther", unknown), leftOut]);
  const unreadableGames = slots.filter((s) => s.status === "Incompatible").length;
  if (unreadableGames) notes.push([product("attnGamesTitle"), product("attnGames", unreadableGames), leftOut]);
  if (!notes.length) return;
  groupTitle(host, product("importAttention"));
  for (const [title, sub, tag] of notes) row(host, title, sub, tagged(text("span", tag), "missing"));
}

/** What the 存档与读档 choice brings: the one game by its name and when it was saved, or how
 *  many and when the latest was. */
function gamesLine(slots: ImportSlotView[]): string {
  const games = slots.filter((s) => s.status === "Imported");
  if (games.length !== 1) return product("importGames", games.length, games.map((s) => s.time).sort().at(-1) ?? "");
  const [s] = games;
  return product("importGameOne", s.name || (s.auto ? t("LizzieFrame.saveAndLoad.exitRecord") : product("importGameUnnamed")), s.time);
}

/** Where the counts by outcome are written (帮助 > 诊断与日志). */
function logNote(host: HTMLElement, report: boolean): void {
  host.append(text("p", product(report ? "importLogged" : "importWillLog", `${t("Menu.help")} > ${t("Menu.diagnosticsAndLogs")}`), "ds-note"));
}

function problemText(p: EngineProblem): string {
  switch (p.type) {
    case "ProgramNotFound": return product("problemProgramNotFound", p.path);
    case "FileNotFound": return product("problemFileNotFound", p.option, p.path);
    case "EmptyCommand": return product("problemEmptyCommand");
    case "InvalidValue": return product("problemInvalidValue", p.field);
  }
}

/** Where 引擎包 is: 引擎设置 > 引擎包. */
function packagesPage(): string {
  return `${t("Menu.engineSettings")} > ${t("AutoSetup.navPackages")}`;
}

/** Keep the user's switch while the workbench updates destinations for a new credential selection. */
function copyChoice(host: HTMLElement, p: ImportPreviewView, copy: boolean) {
  const error = text("p", "", "java-import-error");
  error.setAttribute("role", "alert");
  host.append(error);
  const { input, row } = switchRow(host, product("importCopyEngines"), product("importCopyEnginesCopied"), copy);
  input.dataset.key = "import-copy-engines";
  const selected = p.engines.some((e) => e.credential && e.status === "Imported" && e.java_files === "InJavaFolders");
  let failure: string | null = null;
  let uncopied: string | null = null;
  const enabled = () => !row.hidden && input.checked;
  const verdict = () => copyVerdict(failure, uncopied, enabled());
  const explain = () => { error.textContent = verdict().text; };
  input.addEventListener("change", explain);
  const update = (bytes: number | null, reason: string | null, inPlace: string | null = null) => {
    failure = reason;
    uncopied = inPlace;
    // The switch stays where turning it off, or leaving it off, is the way out.
    row.hidden = bytes == null && !(reason && (input.checked || passwordRefusal(reason) !== null));
    explain();
    row.querySelector<HTMLElement>(".ds-row-sub")!.textContent = bytes == null ? "" : bytes === 0
      ? product("importCopyEnginesCopied") : product(selected ? "importCopySelected" : "importCopyEnginesSub", size(bytes));
  };
  update(p.engine_copy_bytes, p.engine_copy_error);
  return { input, update, enabled, blocked: () => verdict().blocked };
}

/** The program folder the user gave that is this program's own, under the program folder row. */
function refusedProgramNote(host: HTMLElement, p: ImportPreviewView): void {
  if (!p.program_dir_refused) return;
  const note = document.createElement("p");
  note.className = "java-import-note";
  note.dataset.key = "import-program-refused";
  note.textContent = product("importProgramRefused", p.program_dir_refused);
  host.append(note);
}

/** What the problems cell adds after a missing file of LizzieYzy Next (Java)'s replaced app. */
function javaAppMissingText(): string {
  return product("importJavaAppMissing", packagesPage());
}

/** Runs `apply` with the copy's progress at the end of `host`: the amount over a 4px bar, and
 *  停止复制, until it ends. A stopped copy leaves a status line saying nothing was imported. */
async function withCopyProgress<T>(host: HTMLElement, apply: () => Promise<T | "stopped">): Promise<T | null> {
  host.querySelector(".java-import-copy-status")?.remove();
  const block = document.createElement("div");
  block.className = "java-import-progress";
  block.dataset.key = "import-copy-progress";
  const text = document.createElement("div");
  text.className = "setup-progress-text";
  const name = document.createElement("strong");
  const amount = document.createElement("span");
  amount.className = "setup-progress-amount";
  text.append(name, amount);
  const bar = document.createElement("span");
  bar.className = "setup-progress-bar";
  bar.setAttribute("role", "progressbar");
  const fill = document.createElement("span");
  bar.append(fill);
  const line = document.createElement("div");
  line.append(text, bar);
  const stop = button(product("importCopyStop"), () => {
    stop.disabled = true;
    void dispatch({ type: "CancelJavaImportCopy" }, null);
  });
  stop.dataset.key = "import-copy-stop";
  block.append(line, stop);
  const draw = (copy: JavaImportCopyView | null) => {
    const fraction = copy && copy.total ? Math.min(1, copy.bytes / copy.total) : 0;
    name.textContent = copy?.cancelling ? product("importCopyStopping") : product("importCopying");
    amount.textContent = copy ? `${size(copy.bytes)} / ${size(copy.total)} · ${Math.floor(fraction * 100)}%` : "";
    fill.style.width = `${fraction * 100}%`;
    bar.setAttribute("aria-label", name.textContent);
    bar.setAttribute("aria-valuenow", String(Math.floor(fraction * 100)));
    if (copy?.cancelling) {
      stop.disabled = true;
      stop.title = product("importCopyStopping");
    }
  };
  draw(state.view?.java_import.copy ?? null);
  // Above the dialog's footer, which stays last.
  const foot = host.querySelector(":scope > .ds-footer");
  host.insertBefore(block, foot);
  // The sticky footer can cover the last visible line in a compact preview.
  block.scrollIntoView({ block: "center" });
  const end = registerViewHandler((view) => draw(view.java_import.copy));
  try {
    const result = await apply();
    if (result !== "stopped") return result;
    const status = document.createElement("p");
    status.className = "java-import-copy-status java-import-note";
    status.setAttribute("role", "status");
    status.textContent = product("importCopyStopped");
    host.insertBefore(status, foot);
    return null;
  } finally {
    end();
    block.remove();
  }
}

/** The report's word on the engines' files: the copied engines are not managed here and can be
 *  replaced by a package of this program; the engines (and the customized 精析 command) that
 *  still use files in the Java folders are named, also when their other files were copied. */
function engineFilesReport(host: HTMLElement, engines: ImportEngineView[], analysis: JavaEngineFiles, analysisFiles: ImportFileView[]): void {
  const imported = engines.filter((e) => e.status === "Imported");
  const moved = (files: ImportFileView[]) => files.some((f) => f.destination);
  const copied = imported.filter((e) => moved(e.files));
  const uses = imported.filter((e) => e.java_files === "InJavaFolders");
  if (copied.length || moved(analysisFiles)) {
    groupTitle(host, product("importCopiedTitle"));
    const copiedRow = (title: string, files: ImportFileView[]) => {
      const tag = tagged(document.createElement("span"), "neutral");
      tag.textContent = copyTag(files);
      row(host, title, product("importCopiedNote", packagesPage()), tag);
    };
    for (const e of copied) copiedRow(product("attnEngine", e.name), e.files);
    if (moved(analysisFiles)) copiedRow(t("Menu.flashAnalyzeSettings"), analysisFiles);
  }
  if (uses.length || analysis === "InJavaFolders") {
    groupTitle(host, product("importUsesJavaTitle"));
    for (const e of uses) row(host, product("attnEngine", e.name), product("importUsesJavaNote"));
    if (analysis === "InJavaFolders") row(host, t("Menu.flashAnalyzeSettings"), product("importUsesJavaNote"));
  }
}

function fileDetails(host: HTMLElement, files: ImportFileView[], engines: ImportEngineView[], copying: boolean, report: boolean): void {
  for (const file of files) {
    const block = document.createElement("div");
    for (const line of fileLines(file, engines, copying, report)) block.append(text("p", line));
    host.append(block);
  }
}

function analysisDetails(host: HTMLElement, files: ImportFileView[], engines: ImportEngineView[], report: boolean) {
  if (!files.length) return null;
  const details = document.createElement("details");
  const label = text("summary", product("importFileDetails", t("Menu.flashAnalyzeSettings")));
  label.dataset.key = "import-analysis-files";
  const content = document.createElement("div");
  content.className = "java-import-files";
  details.append(label, content);
  host.append(details);
  let copying = report;
  const draw = () => {
    content.replaceChildren();
    if (details.open) fileDetails(content, files, engines, copying, report);
  };
  details.addEventListener("toggle", () => {
    draw();
    if (details.open) label.scrollIntoView({ block: "start" });
  });
  return (next: ImportFileView[], enabled: boolean) => { files = next; copying = enabled; draw(); };
}

/** Credential controls in the table or the guide determine which proposed co-users are shown. */
function engineTable(host: HTMLElement, engines: ImportEngineView[], credentials: Map<number, HTMLInputElement> | null, titled = true): (copying: boolean) => void {
  const expanded = new Map<number, HTMLTableCellElement>();
  const report = credentials === null;
  let copying = report;
  const draw = (e: ImportEngineView, cell: HTMLTableCellElement) => {
    cell.replaceChildren();
    if (credentials?.get(e.index)?.checked === false) {
      cell.append(text("p", product("reasonCredentialNotConfirmed")));
    } else {
      const included = credentials ? engines.filter((other) => credentials.get(other.index)?.checked !== false) : engines;
      fileDetails(cell, e.files, included, copying, report);
    }
    const command = document.createElement("div");
    command.append(text("p", product("importEngineCommand")), text("p", e.command));
    cell.append(command);
  };
  const refresh = (enabled: boolean) => {
    copying = enabled;
    for (const e of engines) {
      const cell = expanded.get(e.index);
      if (cell) draw(e, cell);
    }
  };
  if (!engines.length) return refresh;
  if (titled) groupTitle(host, product("importEngines"));
  const wrap = document.createElement("div");
  wrap.className = "engine-table-wrap java-import-engines";
  const table = document.createElement("table");
  table.className = "engine-table";
  const head = document.createElement("tr");
  for (const h of ["#", product("importEngineName"), product("importEngineCommand"), product("importEngineStatus"), product("importEngineProblems")]) head.append(text("th", h));
  table.append(head);
  for (const e of engines) {
    const tr = document.createElement("tr");
    tr.append(text("td", String(e.index + 1) + (e.is_default ? " *" : "")), text("td", e.name), text("td", e.command));
    const status = document.createElement("td");
    status.textContent = product(`status${e.status}`) + (e.reason ? `（${product(`reason${e.reason}`)}）` : "");
    if (credentials && titled && e.credential && e.status === "Imported") {
      const box = checkbox(product("importCopyCredentials"), false);
      box.input.dataset.key = `import-credential-${e.index}`;
      credentials.set(e.index, box.input);
      status.append(document.createElement("br"), box.label);
    }
    const problems = [...e.problems.map(problemText)];
    if (e.java_app_missing) problems.push(javaAppMissingText());
    if (e.unmigrated_fields.length) problems.push(product("importUnmigratedFields", e.unmigrated_fields.join(", ")));
    if (e.incompatible_fields.length) problems.push(product("importIncompatibleFields", e.incompatible_fields.join(", ")));
    const p = text("td", problems.join("；"), e.problems.length ? "java-import-problem" : "");
    for (const cell of [tr.children[2] as HTMLElement, p]) cell.title = cell.textContent ?? "";
    tr.append(status, p);
    table.append(tr);
    if (!e.files.length && !(credentials?.has(e.index) && e.java_files === "InJavaFolders")) continue;
    tr.cells[2].replaceChildren(text("span", e.command, "java-import-command"));
    const detail = document.createElement("tr");
    detail.hidden = true;
    const cell = detail.insertCell();
    cell.colSpan = 5;
    cell.className = "java-import-files";
    table.append(detail);
    const toggle = document.createElement("button");
    toggle.type = "button";
    toggle.className = "ds-link java-import-file-toggle";
    toggle.textContent = e.name || `#${e.index + 1}`;
    toggle.setAttribute("aria-label", product("importFileDetails", toggle.textContent));
    toggle.setAttribute("aria-expanded", "false");
    toggle.addEventListener("click", () => {
      detail.hidden = !detail.hidden;
      toggle.setAttribute("aria-expanded", String(!detail.hidden));
      if (detail.hidden) {
        expanded.delete(e.index);
        cell.replaceChildren();
      } else {
        expanded.set(e.index, cell);
        draw(e, cell);
      }
      wrap.classList.toggle("expanded", expanded.size > 0);
      toggle.scrollIntoView({ block: "nearest" });
    });
    tr.cells[1].replaceChildren(toggle);
  }
  wrap.append(table);
  host.append(wrap);
  credentials?.forEach((input) => input.addEventListener("change", () => {
    refresh(copying);
    input.scrollIntoView({ block: "nearest" });
  }));
  return refresh;
}

/** A preview's content, added to `host`: how much comes over, the engines with their credential
 *  choices, the other credentials, the program folder, the replacements to confirm, the saved
 *  games and what needs attention. `reshow` takes the preview again with another program folder,
 *  and the choices made; `before` is what was chosen in an earlier preview of the same settings.
 *  `changed` runs when whether it can be imported changes; `ready()` says whether it can (a
 *  replacement not yet confirmed holds it); `apply()` imports it with the choices made and
 *  resolves to the report, or null when refused or failed (`run` says why). `guide` (初始化设置's
 *  导入设置, after its own summary of what comes over) puts 需要留意 first, asks its questions
 *  under 需要确认 as switch rows (a credential engine's each its own), then folds the engine table
 *  into a closed 引擎明细 (open when an engine has a problem). */
export interface PreviewParts {
  ready: () => boolean;
  apply: () => Promise<ImportReportView | null>;
  /** What the user chose, for another preview of the same settings. */
  choices: () => ImportChoices;
}
export function previewParts(host: HTMLElement, p: ImportPreviewView, folder: string, reshow: (p: ImportPreviewView, before: ImportChoices) => void, changed: () => void, guide = false, before: ImportChoices | null = null): PreviewParts {
  const copy = before?.copy ?? true;
  const kept = keptSwitches(p, before);
  /** The guide folds the engine table away: its 将导入 already names the engines. */
  const details = guide ? document.createElement("details") : null;
  const credentialEngines = p.engines.filter((e) => e.credential && e.status === "Imported");
  const programFolder = programFolderRow(p);
  const programNeeded = programFolder.shown;
  const recoverable = p.recovery.some((s) => s.status === "Imported");
  const asks = credentialEngines.length > 0 || !!p.commentary_credential || !!p.analysis_ssh_credential || !!p.cloud_credentials?.token || !!p.cloud_credentials?.password
    || p.contribution_credential || p.quick_link_credential || p.replaces.length > 0 || recoverable || programNeeded || p.engine_copy_bytes != null
    || (copy && p.engine_copy_error != null);
  if (guide) attention(host, p.items, p.engines, p.recovery, false);
  if (guide && asks) groupTitle(host, product("obImportConfirm"));
  const credentials = new Map<number, HTMLInputElement>();
  if (guide) {
    for (const e of credentialEngines) {
      const box = switchRow(host, product("obImportCopyEngine", e.name), product("obImportCopyEngineSub"), false).input;
      box.dataset.key = `import-credential-${e.index}`;
      credentials.set(e.index, box);
    }
  }
  if (!guide) {
    host.append(text("p", product("importSource", p.config_file)));
    host.append(text("p", product("importWillCount", count(p.items, "Imported")), "java-import-counts"));
  }
  const showDestinations = engineTable(details ?? host, p.engines, credentials, !details);
  credentials.forEach((box) => { box.checked = kept.has(box.dataset.key!); });
  // The credentials Java remembered: each comes over only when its switch is on.
  const choices = guide ? host : document.createElement("div");
  if (!guide) {
    choices.className = "java-import-choices";
    host.append(choices);
  }
  // The engines' files in the Java folders come over only when this switch is on.
  const showAnalysis = analysisDetails(details ?? choices, p.analysis_files, p.engines, false);
  const copyEngines = copyChoice(choices, p, copy);
  let fileRevision: number | null = null;
  const configs = configChoices(choices, () => void replan(), before?.configs);
  // The preview's own plan knows neither the credentials kept nor the configs: which configs there
  // are to choose, and whether the kept ones are among them, only the plan made with them tells.
  const replay = configs.draft.size > 0 || [...credentials.values()].some((box) => box.checked);
  let analysisFiles = p.analysis_files;
  const configFiles = () => p.engines.flatMap(e => e.files).concat(analysisFiles);
  configs.update(replay ? null : configFiles(), false);
  const impact = text("p", "");
  const restoring = () => copyEngines.enabled() && configs.impacts().length > 0;
  const redraw = () => {
    showDestinations(copyEngines.enabled());
    showAnalysis?.(analysisFiles, copyEngines.enabled());
    configs.section.hidden = !copyEngines.enabled();
    impact.textContent = restoring() ? configs.impacts().join("\n") : "";
    impact.hidden = !impact.textContent;
    if (confirmation) confirmation.hidden = !p.replaces.length && !restoring();
  };
  copyEngines.input.addEventListener("change", () => {
    if (replace && configs.impacts().length) replace.checked = false;
    redraw();
    changed();
    copyEngines.input.scrollIntoView({ block: "nearest" });
  });
  const selected = () => [...credentials].filter(([, box]) => box.checked).map(([index]) => index);
  let planning = replay;
  let revision = 0;
  async function replan(box?: HTMLInputElement, retry = false) {
    const request = ++revision;
    const focus = configs.focused();
    if (replace && configs.impacts().length) replace.checked = false;
    configs.section.inert = true;
    planning = true;
    changed();
    credentials.forEach((input) => { input.disabled = true; });
    copyEngines.input.disabled = true;
    const result = await run({ type: "PlanJavaImportFiles", preview: p.id, copy_credentials: selected(), configs: configs.tokens() });
    // The guide's page can be out of the document while another step shows.
    if (request !== revision || !host.contains(configs.section)) return;
    if (result?.type === "JavaImportFiles") {
      p.engines.forEach((e, i) => { e.files = result.files[i]; });
      analysisFiles = result.analysis_files;
      copyEngines.update(result.bytes, result.error, result.uncopied_error);
      fileRevision = result.revision;
      // A kept choice the plan now offers is not in it yet.
      if (configs.update(result.error === null ? configFiles() : null, copyEngines.enabled())) return replan(box, retry);
      if (replace && restoring()) replace.checked = false;
    } else {
      if (box) box.checked = !box.checked;
      copyEngines.update(null, product("importStale"));
    }
    configs.section.inert = false;
    planning = false;
    credentials.forEach((input) => { input.disabled = false; });
    copyEngines.input.disabled = false;
    redraw();
    changed();
    const control = box ?? focus() ?? (retry && configs.blocked()
      ? configs.section.querySelector<HTMLInputElement>('fieldset:not(:has(:checked)) input') : null);
    control?.focus();
    control?.scrollIntoView({ block: "nearest" });
  }
  credentials.forEach(box => box.addEventListener("change", () => void replan(box)));
  // The remembered AI 解说 API key (Java's secure-credentials).
  const commentaryKey = p.commentary_credential
    ? choice(choices, product("importCopyCommentaryKey", p.commentary_credential.base_url || p.commentary_credential.source), "import-commentary-key")
    : null;
  // The 精析设置 remote engine's password.
  const analysisSsh = p.analysis_ssh_credential ? choice(choices, product("importCopyAnalysisSshPassword", p.analysis_ssh_credential), "import-analysis-ssh-password") : null;
  // The Zhizi account's remembered sign-in token and password, each on its own.
  const cloudToken = p.cloud_credentials?.token ? choice(choices, product("importCopyCloudToken", p.cloud_credentials.identifier, t("RemoteCompute.zhizi")), "import-cloud-token") : null;
  const cloudPassword = p.cloud_credentials?.password ? choice(choices, product("importCopyCloudPassword", p.cloud_credentials.identifier, t("RemoteCompute.zhizi")), "import-cloud-password") : null;
  // 跑谱贡献's account, password, custom-command passwords and 远程SSH password.
  const contribution = p.contribution_credential ? choice(choices, product("importCopyContribution", t("Menu.contributeMenu")), "import-contribution-credentials") : null;
  // 快速启动 commands carrying passwords or tokens: the program list comes over only when chosen.
  const quickLinks = p.quick_link_credential ? choice(choices, product("importCopyQuickLinks", t("Menu.quickLinks")), "import-quick-link-credentials") : null;
  const program = programNeeded ? input(before?.program ?? p.program_dir ?? "") : null;
  if (program) {
    program.className = "java-import-path";
    program.dataset.key = "import-program";
    wideRow(host, product("importProgramFolder"), programFolder.credentials ? product("importProgramFolderCredentials", t("RemoteCompute.zhizi")) : "", program, button(product("browse"), async () => {
      const r = await run({ type: "ChooseJavaFolder", program: true });
      if (r?.type === "FolderChosen") program.value = r.path;
    }), button(product("importRepreview"), async () => {
      const r = await run({ type: "PreviewJavaImport", config_dir: folder, program_dir: program.value.trim() || null });
      if (r?.type === "JavaImportPreview") reshow(r.preview, { ...chosen(), program: null });
      else if (r?.type === "JavaImportFailed") void message(product("importTitle"), failureText(r.failure), "warning");
    }));
    refusedProgramNote(host, p);
  }
  let replace: HTMLInputElement | null = null;
  let confirmation: HTMLElement | null = null;
  if (p.replaces.length || p.engine_copy_bytes !== null || credentialEngines.length) {
    // The replaced themes are named: each is a whole folder of this product's own.
    const label = (target: ImportTarget) => target === "Themes" ? `${targetLabel(target)}（${p.replaced_themes.join("、")}）` : targetLabel(target);
    const replaces = product("importReplaces", p.replaces.map(label).join("、"));
    impact.className = "java-config-impact";
    if (guide) {
      host.append(impact);
      const control = switchRow(host, product("importReplaceConfirm"), p.replaces.length ? replaces : "", false);
      confirmation = control.row;
      replace = control.input;
    } else {
      const box = document.createElement("div");
      box.className = "java-import-replaces";
      confirmation = box;
      if (p.replaces.length) box.append(text("p", replaces));
      box.append(impact);
      const confirm = checkbox(product("importReplaceConfirm"), false);
      replace = confirm.input;
      box.append(confirm.label);
      host.append(box);
    }
    replace.dataset.key = "import-replace";
    replace.addEventListener("change", changed);
  }
  redraw();
  const ready = () => !planning && !copyEngines.blocked() && (!copyEngines.enabled() || !configs.blocked())
    && (!replace || confirmation?.hidden || replace.checked);
  // The Java slots come over only when chosen explicitly.
  const recovery = recoverable ? choice(host, product("javaImportRecovery"), "import-recovery", gamesLine(p.recovery)) : null;
  const others = [commentaryKey, analysisSsh, cloudToken, cloudPassword, contribution, quickLinks, recovery].filter((box) => box !== null);
  for (const box of others) box.checked = kept.has(box.dataset.key!);
  const chosen = (): ImportChoices => {
    const subjects = switchSubjects(p);
    return {
      copy: copyEngines.input.checked,
      on: new Set([...credentials.values(), ...others].filter((box) => box.checked).map((box) => subjects.get(box.dataset.key!)!)),
      configs: configs.draft,
      program: !program || program.value === (p.program_dir ?? "") ? null : program.value,
    };
  };
  if (details) {
    details.dataset.key = "import-details";
    details.open = p.engines.some((e) => e.problems.length > 0);
    details.prepend(text("summary", product("obImportEngineDetails", p.engines.length)));
    host.append(details);
  } else attention(host, p.items, p.engines, p.recovery, false);
  logNote(host, false);
  // Once the caller has the parts: `changed` asks them whether the import is ready.
  if (replay) queueMicrotask(() => void replan());
  return {
    ready,
    choices: chosen,
    apply: async () => {
      if (!ready()) return null;
      const copy = selected();
      const copying = copyEngines.enabled();
      const send = async () => {
        const r = await run({
          type: "ApplyJavaImport",
          preview: p.id,
          copy_credentials: copy,
          copy_commentary_key: commentaryKey?.checked ?? false,
          copy_analysis_ssh_password: analysisSsh?.checked ?? false,
          copy_cloud_token: cloudToken?.checked ?? false,
          copy_cloud_password: cloudPassword?.checked ?? false,
          copy_contribution_credentials: contribution?.checked ?? false,
          copy_quick_link_credentials: quickLinks?.checked ?? false,
          replace: replace?.checked ?? false,
          recovery: recovery?.checked ? { auto_slot_name: t("LizzieFrame.saveAndLoad.exitRecord") } : null,
          copy_engines: copying,
          file_revision: fileRevision,
        }, undefined, (key) => key === IMPORT_COPY_STOPPED);
        if (r?.type === "Refused" && r.message_key === IMPORT_COPY_STOPPED) return "stopped" as const;
        return r?.type === "JavaImported" ? r.report : null;
      };
      if (copying) {
        const request = revision;
        const report = await withCopyProgress(host, send);
        // A failed copy leaves the preview alive. Re-resolve its files once,
        // without replacing the form, authorizations or unrelated choices. Without the
        // 引擎与棋谱文件夹 that would only be refused again.
        if (!report && !state.view?.folder.problem && request === revision && host.isConnected && host.contains(configs.section)) {
          await replan(undefined, true);
        }
        return report;
      }
      const report = await send();
      return report === "stopped" ? null : report;
    },
  };
}

/** Step 2: what would be imported. */
function showPreview(dialog: ImportDialog, p: ImportPreviewView, folder: string, before: ImportChoices | null = null): void {
  const { body, close } = dialog;
  body.replaceChildren();
  const parts = previewParts(body, p, folder, (next, chosen) => showPreview(dialog, next, folder, chosen), () => updateApply(), false, before);
  const apply = primaryButton(product("importDo"), async () => {
    // While it runs (copying the engine files can take a while) the dialog neither imports again
    // nor goes back; the copy's own 停止复制 stops it.
    apply.disabled = back.disabled = true;
    const report = await parts.apply();
    if (report) {
      showReport(body, report, close);
      return;
    }
    back.disabled = false;
    updateApply();
  });
  apply.dataset.key = "import-apply";
  const updateApply = () => { apply.disabled = !parts.ready(); };
  updateApply();
  // 返回 goes back a step without ending the dialog: it stands at the footer's start.
  const back = button(product("importBack"), () => showSource(dialog, folder, p.program_dir));
  footer(body, { start: [back], primary: apply, cancel: button(product("cancel"), close) });
}

/** A report's content, added to `host`: how much was imported, what needs the user's attention,
 *  the engines, what to fix later and whether a restart is needed. */
export function reportParts(host: HTMLElement, r: ImportReportView): void {
  host.append(text("p", product("importDone"), "java-import-section"));
  host.append(text("p", product("importSource", r.config_file)));
  host.append(text("p", product("importDoneCount", count(r.items, "Imported")), "java-import-counts"));
  const games = r.recovery.filter((s) => s.status === "Imported").length;
  if (games) host.append(text("p", product("importDoneGames", games)));
  attention(host, r.items, r.engines, r.recovery, true);
  engineFilesReport(host, r.engines, r.analysis_java_files, r.analysis_files);
  engineTable(host, r.engines, null);
  analysisDetails(host, r.analysis_files, r.engines, true);
  if (r.engines.some((e) => e.problems.length)) host.append(text("p", product("importFixLater", t("Menu.engineSettings"))));
  if (r.restart_required) host.append(text("p", t("Lizzie.hint.restart"), "java-import-restart"));
  logNote(host, true);
}

/** Step 3: what was imported. */
function showReport(body: HTMLElement, r: ImportReportView, close: () => Promise<void>): void {
  body.replaceChildren();
  reportParts(body, r);
  // The import is done: only 关闭 is left.
  const done = button(product("close"), close);
  done.dataset.key = "import-close";
  footer(body, { cancel: done });
  done.focus();
}
