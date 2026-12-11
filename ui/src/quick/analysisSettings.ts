// 分析 > 精析设置 (AnalysisSettings.java): its controls as grouped rows (engine/controls.ts) in
// three untitled groups: the engine command, the visits and rules, the engine's switches. The
// dialog edits a draft of `settings.analysis_engine`; 确定 saves it, 取消 or Escape discards it.
import { invoke } from "@tauri-apps/api/core";
import { run, shownRecord, state } from "../app";
import { COMMANDS, type CommandEntry } from "../commands";
import { dispatch } from "../contract/client";
import { errorText } from "../errorText";
import type { AnalysisEngineSettings, LeaseAvailabilityView } from "../contract/generated";
import { ask, formPanel, message } from "../dialogs";
import { parseJavaInt } from "../display/dialogs";
import { button, footer, primaryButton, row, switchRow } from "../engine/controls";
import { editAnalysisRules } from "../engine/rules";
import { editRemoteEngine, stagePassword } from "../engine/remote";
import { scanChooserText } from "../engine/scan";
import { format, product, registerProduct, t } from "../i18n";
import "./quick.css";

registerProduct({
  ZhCn: { analysisConfigUnchecked: "无法从这里检查或创建 analysis.cfg：{0}。请确认引擎能读到它。" },
  ZhTw: { analysisConfigUnchecked: "無法從這裡檢查或建立 analysis.cfg：{0}。請確認引擎能讀到它。" },
  EnUs: { analysisConfigUnchecked: "analysis.cfg could not be checked or created from here: {0}. Make sure the engine can read it." },
  JaJp: { analysisConfigUnchecked: "ここからは analysis.cfg を確認または作成できません: {0}。エンジンがこのファイルを読み込めることを確認してください。" },
  KoKr: { analysisConfigUnchecked: "여기에서 analysis.cfg를 확인하거나 만들 수 없습니다: {0}. 엔진이 이 파일을 읽을 수 있는지 확인하세요." },
  ThTh: { analysisConfigUnchecked: "ไม่สามารถตรวจสอบหรือสร้าง analysis.cfg จากที่นี่ได้: {0} โปรดตรวจสอบว่าเอนจินอ่านไฟล์นี้ได้" },
});

/** AnalysisEngineCommandHelper / AnalysisSettings refusal texts; literal t() calls keep the keys in
 *  the Java string extraction (run() shows SaveAnalysisEngineSettings' commandRequired itself). */
function commandHelperText(key: string): string {
  const texts: Record<string, string> = {
    // 选择引擎 on an entry removed while the chooser was open.
    "product.chosenEngineGone": product("chosenEngineGone"),
    "AnalysisEngineCommandHelper.noDefaultEngine": t("AnalysisEngineCommandHelper.noDefaultEngine"),
    "AnalysisEngineCommandHelper.emptyCommand": t("AnalysisEngineCommandHelper.emptyCommand"),
    "AnalysisEngineCommandHelper.missingGtp": t("AnalysisEngineCommandHelper.missingGtp"),
    "AnalysisEngineCommandHelper.missingConfig": t("AnalysisEngineCommandHelper.missingConfig"),
    "AnalysisEngineCommandHelper.generateConfigFailed": t("AnalysisEngineCommandHelper.generateConfigFailed"),
    "AnalysisEngineCommandHelper.remoteUnsupported": t("AnalysisEngineCommandHelper.remoteUnsupported"),
    "AnalysisSettings.commandRequired": t("AnalysisSettings.commandRequired"),
  };
  // generateConfigFailed's {0} (the IO error) is not part of the refusal.
  return format(texts[key] ?? t(key));
}

/** `AnalysisSettings.reuseStatus.<availability>` (Leelaz.ExclusiveGtpLeaseAvailability). */
function availabilityText(lease: LeaseAvailabilityView): string {
  switch (lease) {
    case "Available": return t("AnalysisSettings.reuseStatus.available");
    case "NoForegroundEngine": return t("AnalysisSettings.reuseStatus.no_foreground_engine");
    case "EngineNotReady": return t("AnalysisSettings.reuseStatus.engine_not_ready");
    case "NotKatago": return t("AnalysisSettings.reuseStatus.not_katago");
    case "MissingCapability": return t("AnalysisSettings.reuseStatus.missing_capability");
    case "ExistingLease": return t("AnalysisSettings.reuseStatus.existing_lease");
    case "EngineStateUnrestored": return t("AnalysisSettings.reuseStatus.engine_state_unrestored");
    case "PlayMode": return t("AnalysisSettings.reuseStatus.play_mode");
    case "ApplicationExclusive": return t("AnalysisSettings.reuseStatus.application_exclusive_mode");
    case "HumanSlGame": return t("AnalysisSettings.reuseStatus.human_sl_game");
    case "ReadBoardGma": return t("AnalysisSettings.reuseStatus.readboard_gma");
  }
}

/** reuseTargetText (AnalysisSettings.java:505-527). */
function reuseTargetText(): string {
  const engine = state.view?.engine;
  if (!engine?.foreground) return t("AnalysisSettings.reuseStatus.noEngine");
  const name = engine.foreground.name.trim() || t("AnalysisSettings.reuseStatus.currentEngine");
  return `${t("AnalysisSettings.reuseStatus.target")} ${name} - ${availabilityText(engine.lease)}`;
}

/** The generated command, the analysis.cfg the generation created, and a Windows engine's
 *  analysis.cfg it could not reach to check or create. */
type Made = { command: string; generatedConfig: string | null; uncheckedConfig: string | null };
type Generated = Made | { refused: string };

/** GenerateAnalysisCommand: the analysis command from the entry with this id (null: the current
 *  engine). The display resolution falls back silently (resolveAnalysisEngineCommandForDisplay);
 *  the buttons show a refusal like Utils.showMsg. */
async function generate(engine: string | null, quiet: boolean): Promise<Generated | null> {
  try {
    const result = await dispatch({ type: "GenerateAnalysisCommand", engine }, null);
    if (result.type === "AnalysisCommand") return { command: result.command, generatedConfig: result.generated_config, uncheckedConfig: result.unchecked_config };
    if (result.type === "Refused") {
      if (!quiet) await message(t("Message.title"), commandHelperText(result.message_key), "warning");
      return { refused: result.message_key };
    }
    return null;
  } catch (e) {
    if (!quiet) await message(t("Message.title"), errorText(e), "error");
    return null;
  }
}

function text(content: string, className = ""): HTMLSpanElement {
  const el = document.createElement("span");
  el.className = className;
  el.textContent = content;
  return el;
}

/** The next group of rows in `host`: the groups have no titles, a gap parts them. */
function group(host: HTMLElement): HTMLDivElement {
  const el = document.createElement("div");
  el.className = "analysis-settings-group";
  host.append(el);
  return el;
}

/** A switch row whose switch carries `analysisSettings.<key>`; `extra` stands before the switch. */
function toggle(host: HTMLElement, label: string, key: string, checked: boolean, sub = "", ...extra: HTMLElement[]): { row: HTMLLabelElement; input: HTMLInputElement } {
  const r = switchRow(host, label, sub, checked, ...extra);
  r.input.dataset.key = `analysisSettings.${key}`;
  return r;
}

function jbutton(label: string, key: string, action: () => void): HTMLButtonElement {
  const b = document.createElement("button");
  b.textContent = label;
  b.dataset.key = `analysisSettings.${key}`;
  b.onclick = action;
  return b;
}

/** 选择引擎 (chooseSavedEngineCommand, java:529-563): a JOptionPane input dialog over the saved
 *  engines; resolves to the chosen entry's id, or null. */
async function chooseEngine(): Promise<string | null> {
  const engines = state.view?.settings.engine.engines ?? [];
  if (!engines.length) {
    await message(t("Message.title"), t("AnalysisSettings.noSavedEngines"));
    return null;
  }
  const body = document.createElement("div");
  body.className = "display-input";
  const caption = document.createElement("div");
  caption.textContent = t("NewAnaGameDialog.chooseEngine");
  const select = document.createElement("select");
  select.dataset.key = "analysisSettings.engineChoice";
  engines.forEach((engine, k) => {
    const option = document.createElement("option");
    option.value = engine.id;
    option.textContent = engine.name.trim() || `Engine ${k + 1}`;
    select.append(option);
  });
  body.append(caption, select);
  queueMicrotask(() => select.focus());
  return (await ask(t("NewAnaGameDialog.chooseEngine"), body, product("ok"), product("cancel"))) ? select.value : null;
}

/** The lblHint2 HTML: the engine's name stressed and the link to KataGo's analysis engine
 *  documentation, as a hint line. */
function hintLabel(): HTMLElement {
  const el = text("", "engine-hint analysis-settings-hint");
  const source = t("AnalysisSettings.lblHint2").replace(/^<html>|<\/html>$/g, "");
  const parsed = new DOMParser().parseFromString(source, "text/html").body;
  // The link's own <font> is its text; any other names the analysis engine.
  for (const font of parsed.querySelectorAll("font")) {
    const span = document.createElement("span");
    if (!font.closest("a")) span.className = "analysis-settings-em";
    span.append(...font.childNodes);
    font.replaceWith(span);
  }
  for (const bold of parsed.querySelectorAll("b")) bold.replaceWith(...bold.childNodes);
  for (const link of parsed.querySelectorAll("a")) {
    const open = document.createElement("button");
    open.type = "button";
    open.className = "ds-link";
    open.title = link.getAttribute("href") ?? "";
    open.append(...link.childNodes);
    // LinkLabel's Desktop.browse (java:628-637); the shell opens the same href every bundle has.
    open.onclick = () => void invoke("open_analysis_engine_docs").catch(() => { /* Java ignores a browser that cannot open. */ });
    link.replaceWith(open);
  }
  el.append(...parsed.childNodes);
  return el;
}

/** How the dialog was opened from a flash analysis (AnalysisSettings(isDuringAnalyze, fromError,
 *  context)). */
export interface AnalysisSettingsOptions {
  /** After a failed analysis process: 确定并重新计算 is shown (isDuringAnalyze). */
  redo?: boolean;
  /** The flash analysis to start after 确定 with the settings it kept
   *  (promptForMissingFlashAnalysisCommand → resumeFlashAnalysisAfterSettings); closing the
   *  dialog drops it. */
  resume?: (kept: AnalysisEngineSettings) => Promise<void>;
  /** Context.BATCH: the 单步计算量 field shows and saves 批量精析's `batchVisits` instead of
   *  `maxVisits`. Without it the dialog follows Java's default: BATCH while a 批量精析 runs
   *  (`isBatchAnalysisMode`). */
  batch?: boolean;
}

/** Resolves to the settings 确定 kept, or null when the dialog was closed without saving. */
export async function openAnalysisEngineSettings(options: AnalysisSettingsOptions = {}): Promise<AnalysisEngineSettings | null> {
  const fromError = options.redo === true || options.resume !== undefined;
  const view = state.view;
  if (!view) return null;
  // 确定并重新计算 runs the last flash analysis again on the record shown now only.
  const record = shownRecord();
  const batch = options.batch ?? view.batch.running?.mode === "Flash";
  const saved: AnalysisEngineSettings = { ...view.settings.analysis_engine };
  // resolveAnalysisEngineCommandForDisplay: a command that follows the managed engine is
  // generated again from the current engine; otherwise (or when that fails) the saved one shows.
  let shown = saved.command;
  let made: Made | null = null;
  if (!saved.commandCustomized) {
    const result = await generate(null, true);
    if (result && "command" in result) {
      shown = result.command;
      made = result;
    }
  }
  let rules = saved.specificRules;
  let edited = false;
  // The entry 选择引擎 made the command from, until the command is changed any other way: the
  // analysis engine then has that entry's 引擎类别.
  let source: string | null = saved.commandCustomized ? saved.commandSource : null;
  const panel = document.createElement("div");
  panel.className = "analysis-settings";
  const commands = group(panel);
  const command = document.createElement("textarea");
  command.className = "analysis-settings-command";
  command.dataset.key = "analysisSettings.command";
  command.spellcheck = false;
  command.value = shown;
  command.setAttribute("aria-label", t("AnalysisSettings.lblEngineCmd"));
  command.addEventListener("input", () => { source = null; });
  // A missing analysis.cfg the generation wrote, or a Windows engine's one it could not reach:
  // said under the command, with its path (the dialog's text is selectable), and replaced at the
  // next generation.
  const generatedStatus = text("", "engine-hint analysis-settings-generated");
  generatedStatus.setAttribute("role", "status");
  const showGeneratedConfig = (made: Made | null) => {
    const created = made?.generatedConfig ?? null;
    const unchecked = made?.uncheckedConfig ?? null;
    generatedStatus.dataset.key = unchecked === null ? "analysisSettings.generatedConfig" : "analysisSettings.uncheckedConfig";
    generatedStatus.classList.toggle("analysis-settings-unchecked", unchecked !== null);
    generatedStatus.textContent = unchecked !== null
      ? product("analysisConfigUnchecked", unchecked)
      : created !== null ? format(t("AnalysisEngineCommandHelper.generatedConfig"), created) : "";
    generatedStatus.hidden = created === null && unchecked === null;
  };
  showGeneratedConfig(made);
  const take = (result: Generated | null, entry: string) => {
    if (!result || !("command" in result)) return;
    command.value = result.command;
    edited = true;
    source = entry;
    showGeneratedConfig(result);
  };
  // 自动生成 (GetEngineLine(dialog, true, true, false, false)): the KataGo executable, model and
  // config choosers build an `analysis … -quit-without-waiting` line.
  const generateButton = jbutton(t("AnalysisSettings.btnGenerate"), "generate", async () => {
    const result = await run({ type: "Tuning", op: { type: "Scan", engine_type: "KataGo", analysis: true, text: scanChooserText() } });
    if (result?.type === "Tuning" && result.result.type === "Scanned") {
      command.value = result.result.command;
      edited = true;
      source = null;
    }
  });
  const engineButton = jbutton(t("NewAnaGameDialog.chooseEngine"), "chooseEngine", async () => {
    // The core finds the entry by id: one identified while the chooser was open moved to its
    // 引擎类别's group; one removed is refused rather than replaced by whatever took its place.
    const id = await chooseEngine();
    if (id !== null) take(await generate(id, false), id);
  });
  // The command row: 自动生成 and 选择引擎 at its end, then the command, the generated config, the
  // example and the hint on lines of their own under its name.
  const commandRow = row(commands, t("AnalysisSettings.lblEngineCmd"), "", generateButton, engineButton);
  commandRow.classList.add("analysis-settings-command-row");
  commandRow.append(command, generatedStatus, text(t("AnalysisSettings.example"), "engine-hint"), hintLabel());
  // 远程引擎 / 设置 (java:354-377): 设置 edits pending data that 确定 keeps with the rest.
  let ssh = saved.ssh;
  let sshPassword: string | null = null;
  const remoteSettings = jbutton(t("Menu.settings"), "remoteSettings", async () => {
    const next = await editRemoteEngine(ssh, sshPassword);
    if (next) { ssh = next.ssh; sshPassword = next.password; }
  });
  const remote = toggle(commands, t("MoreEngines.chkRemoteEngine"), "remoteEngine", saved.useSsh, "", remoteSettings);
  const work = group(panel);
  const visits = document.createElement("input");
  visits.type = "text";
  visits.inputMode = "numeric";
  // Context.BATCH (java:303-306): the same label edits `batch-analysis-playouts`.
  visits.value = String(batch ? saved.batchVisits : saved.maxVisits);
  visits.dataset.key = batch ? "analysisSettings.batchVisits" : "analysisSettings.maxVisits";
  row(work, t("AnalysisSettings.lblMaxVisits"), "", visits);
  // 规则: two long choices as radios one under the other on the line under the row's name, 设置规则
  // after the second (the rules it sets).
  const rulesRow = row(work, t("AnalysisSettings.lblRules"), "");
  rulesRow.classList.add("analysis-settings-wide-row");
  const rulesName = rulesRow.querySelector<HTMLElement>(".ds-row-title")!;
  rulesName.id = "analysis-settings-rules-name";
  const ruleChoices = document.createElement("div");
  ruleChoices.className = "analysis-settings-rules";
  ruleChoices.setAttribute("role", "radiogroup");
  ruleChoices.setAttribute("aria-labelledby", rulesName.id);
  const [current, specific] = ([["useCurrentRules", t("AnalysisSettings.rdoUseCurrentRules"), saved.useCurrentRules], ["useSpecificRules", t("AnalysisSettings.rdoUseSpecificRules"), !saved.useCurrentRules]] as const).map(([key, text, checked]) => {
    const radio = document.createElement("input");
    radio.type = "radio";
    radio.name = "analysis-rules";
    radio.checked = checked;
    radio.dataset.key = `analysisSettings.${key}`;
    const label = document.createElement("label");
    label.append(radio, text);
    const line = document.createElement("span");
    line.className = "analysis-settings-rule";
    line.append(label);
    ruleChoices.append(line);
    return radio;
  });
  specific.closest(".analysis-settings-rule")!.append(jbutton(t("AnalysisSettings.btnSetRules"), "setRules", async () => {
    const next = await editAnalysisRules(rules);
    if (next !== null) rules = next;
  }));
  rulesRow.append(ruleChoices);
  const engine = group(panel);
  const override = toggle(engine, t("AnalysisSettings.chkAlwaysOverride"), "alwaysOverride", saved.alwaysOverride);
  const preload = toggle(engine, t("AnalysisSettings.chkPreLoad"), "preload", saved.preload);
  const autoQuit = toggle(engine, t("AnalysisSettings.chkAutoExit"), "autoQuit", saved.autoQuit);
  // The engine it would reuse, and whether it can, is the switch's description.
  const reuse = toggle(engine, t("AnalysisSettings.chkReuseCurrentEngine"), "reuseCurrentEngine", saved.reuseCurrentEngine, reuseTargetText());
  const target = reuse.row.querySelector<HTMLElement>(".ds-row-sub")!;
  target.dataset.key = "analysisSettings.reuseTarget";
  // updateReuseControls (java:493-503): reusing the foreground engine needs no command or process.
  const updateReuse = () => {
    const own = !reuse.input.checked;
    command.disabled = !own;
    generateButton.disabled = !own;
    engineButton.disabled = !own;
    remote.input.disabled = !own;
    remoteSettings.disabled = !own || !remote.input.checked;
    preload.input.disabled = !own;
    autoQuit.input.disabled = !own;
    target.textContent = reuseTargetText();
  };
  reuse.input.onchange = updateReuse;
  remote.input.onchange = updateReuse;
  updateReuse();
  const redo = jbutton(t("AnalysisSettings.btnConfirmAndRedo"), "confirmAndRedo", () => {});
  const confirm = primaryButton(t("AnalysisSettings.btnConfirm"), () => {});
  confirm.dataset.key = "analysisSettings.confirm";
  redo.hidden = options.redo !== true;
  const dialog = formPanel(t("AnalysisSettings.title"), panel);
  const cancel = button(product("cancel"), () => void dialog.close());
  cancel.dataset.key = "analysisSettings.cancel";
  footer(panel, { primary: confirm, others: [redo], cancel });
  let saving = false;
  let kept: AnalysisEngineSettings | null = null;
  /** saveConfig; `then` runs once the settings are kept and the dialog is closed. */
  const save = async (then: () => Promise<unknown>) => {
    if (saving) return;
    saving = true;
    try {
      const typed = parseJavaInt(visits.value.trim());
      // saveConfig (java:660-668): BATCH keeps the typed number as it is; otherwise at least 1.
      const settings: AnalysisEngineSettings = {
        ...saved,
        useSsh: remote.input.checked,
        ssh,
        command: command.value.trim(),
        commandSource: source,
        maxVisits: batch ? saved.maxVisits : Math.max(1, typed ?? saved.maxVisits),
        batchVisits: batch ? (typed ?? saved.batchVisits) : saved.batchVisits,
        useCurrentRules: current.checked,
        specificRules: rules,
        alwaysOverride: override.input.checked,
        preload: preload.input.checked,
        autoQuit: autoQuit.input.checked,
        reuseCurrentEngine: reuse.input.checked,
      };
      // A refusal (AnalysisSettings.commandRequired) is shown by run and keeps the dialog open.
      // A typed password is staged first, as an analysis this save starts looks it up when
      // connecting; a refused or failed save puts the previous one back.
      const settle = await stagePassword(ssh, sshPassword);
      if (!settle) return;
      const result = await run({ type: "SaveAnalysisEngineSettings", settings, shown_command: shown, edited });
      const keep = result !== null && result.type !== "Refused";
      await settle(keep);
      if (!keep) return;
      sshPassword = null;
      kept = settings;
      await dialog.close();
      await then();
    } finally {
      saving = false;
    }
  };
  // 确定: from an error the running flash analysis ends (destroyAnalysisEngine) and a pending one
  // starts with the new settings.
  confirm.onclick = () => save(async () => {
    if (!fromError) return;
    await run({ type: "CancelFlashAnalysis" });
    if (kept) await options.resume?.(kept);
  });
  // 确定并重新计算: the last flash analysis runs again with the new settings.
  redo.onclick = () => save(() => run({ type: "RedoFlashAnalysis" }, record));
  await dialog.closed;
  return kept;
}

Object.assign(COMMANDS, {
  "lightning-analysis-settings": { run: () => void openAnalysisEngineSettings() },
} satisfies Record<string, CommandEntry>);
