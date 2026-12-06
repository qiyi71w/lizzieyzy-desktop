// 引擎参数 (LizzieFrame.setLzSaiEngine, LizzieFrame.java:13109-13121) and its KataGo window
// (SetKataEngines.java); the Leela Zero / Sai window is engine/leelaOptions.ts. The toolbar's
// 激进度 / 广度 groups are in chrome/toolbar.ts.
import { invoke } from "@tauri-apps/api/core";
import { registerViewHandler, run, state } from "../app";
import type { KataEngineParamsEdit, KataParam, KataParamEdit, SearchThreadsCommand, SearchThreadsStatus, Stone, ThreadRestoreSource } from "../contract/generated";
import { confirm, formPanel, message } from "../dialogs";
import { format, product, registerProduct, t } from "../i18n";
import { messageText } from "../errorText";
import { matchActive } from "../match/state";
import { locateControl } from "../search/highlight";
import { javaDouble, parseJavaDouble } from "../workbench/paint";
import { entryCategory } from "./category";
import { button, checkbox, footer, groupNote, input, primaryButton, row, segmented, switchBox, type Segmented } from "./controls";
import { openLeelaEngines, paramCaption } from "./leelaOptions";

/** 激进度's 黑方／白方 (KataGo `playoutDoublingAdvantagePla`), in the toolbar and this window's
 *  激进度 row, the row's note on dynamic PDA, which only KataGo's configuration file sets, and the
 *  notice of a game whose positive 激进度 favours the human's colour: it points to the toolbar's
 *  黑方／白方, or to this window while the toolbar does not show them (`…Params`). */
registerProduct({
  ZhCn: {
    pdaSideBlack: "黑方",
    pdaSideWhite: "白方",
    pdaSideBlackTip: "激进度偏向黑方，不论轮到谁走",
    pdaSideWhiteTip: "激进度偏向白方，不论轮到谁走",
    pdaSideName: "偏向",
    pdaDynamicNote: "动态 PDA 只影响人机对局中 KataGo 自己的落子，需在引擎配置文件里设置 dynamicPlayoutDoublingAdvantageCapPerOppLead，重启引擎后生效。",
    pdaFavorsHumanBlack: "激进度偏向你执的黑方，AI 会下得保守。想让 AI 全力争胜，请在工具栏「激进度」旁选「白方」。",
    pdaFavorsHumanWhite: "激进度偏向你执的白方，AI 会下得保守。想让 AI 全力争胜，请在工具栏「激进度」旁选「黑方」。",
    pdaFavorsHumanBlackParams: "激进度偏向你执的黑方，AI 会下得保守。想让 AI 全力争胜，请打开「引擎参数」，在「激进/保守程度」一行选「白方」。",
    pdaFavorsHumanWhiteParams: "激进度偏向你执的白方，AI 会下得保守。想让 AI 全力争胜，请打开「引擎参数」，在「激进/保守程度」一行选「黑方」。",
  },
  ZhTw: {
    pdaSideBlack: "黑方",
    pdaSideWhite: "白方",
    pdaSideBlackTip: "激進度偏向黑方，不論輪到誰下",
    pdaSideWhiteTip: "激進度偏向白方，不論輪到誰下",
    pdaSideName: "偏向",
    pdaDynamicNote: "動態 PDA 只影響人機對局中 KataGo 自己的落子，需在引擎設定檔裡設定 dynamicPlayoutDoublingAdvantageCapPerOppLead，重新啟動引擎後生效。",
    pdaFavorsHumanBlack: "激進度偏向你執的黑方，AI 會下得保守。想讓 AI 全力爭勝，請在工具列「激進度」旁選「白方」。",
    pdaFavorsHumanWhite: "激進度偏向你執的白方，AI 會下得保守。想讓 AI 全力爭勝，請在工具列「激進度」旁選「黑方」。",
    pdaFavorsHumanBlackParams: "激進度偏向你執的黑方，AI 會下得保守。想讓 AI 全力爭勝，請開啟「引擎引數」，在「激進/保守程度」一行選「白方」。",
    pdaFavorsHumanWhiteParams: "激進度偏向你執的白方，AI 會下得保守。想讓 AI 全力爭勝，請開啟「引擎引數」，在「激進/保守程度」一行選「黑方」。",
  },
  EnUs: {
    pdaSideBlack: "Black",
    pdaSideWhite: "White",
    pdaSideBlackTip: "PDA favors Black, whichever side is to play",
    pdaSideWhiteTip: "PDA favors White, whichever side is to play",
    pdaSideName: "Favors",
    pdaDynamicNote: "Dynamic PDA only affects KataGo's own moves in games against it. Set dynamicPlayoutDoublingAdvantageCapPerOppLead in the engine's config file; it applies after the engine restarts.",
    pdaFavorsHumanBlack: "PDA favors Black, the side you play, so the AI will play cautiously. To have the AI play to win, choose White next to PDA on the toolbar.",
    pdaFavorsHumanWhite: "PDA favors White, the side you play, so the AI will play cautiously. To have the AI play to win, choose Black next to PDA on the toolbar.",
    pdaFavorsHumanBlackParams: "PDA favors Black, the side you play, so the AI will play cautiously. To have the AI play to win, open Set engine parameters and choose White in the playoutDoublingAdvantage row.",
    pdaFavorsHumanWhiteParams: "PDA favors White, the side you play, so the AI will play cautiously. To have the AI play to win, open Set engine parameters and choose Black in the playoutDoublingAdvantage row.",
  },
  JaJp: {
    pdaSideBlack: "黒番",
    pdaSideWhite: "白番",
    pdaSideBlackTip: "どちらの手番でも、PDA は黒番に有利に働きます",
    pdaSideWhiteTip: "どちらの手番でも、PDA は白番に有利に働きます",
    pdaSideName: "有利にする側",
    pdaDynamicNote: "動的 PDA は、人間との対局で KataGo 自身が打つ手にだけ効きます。エンジンの設定ファイルで dynamicPlayoutDoublingAdvantageCapPerOppLead を設定し、エンジンを再起動すると有効になります。",
    pdaFavorsHumanBlack: "PDA があなたの黒番に有利に働いているため、AI は慎重に打ちます。AI に全力で勝ちに来させるには、ツールバーの「PDA」の横で「白番」を選んでください。",
    pdaFavorsHumanWhite: "PDA があなたの白番に有利に働いているため、AI は慎重に打ちます。AI に全力で勝ちに来させるには、ツールバーの「PDA」の横で「黒番」を選んでください。",
    pdaFavorsHumanBlackParams: "PDA があなたの黒番に有利に働いているため、AI は慎重に打ちます。AI に全力で勝ちに来させるには、「エンジンパラメータの設定」を開き、playoutDoublingAdvantage の行で「白番」を選んでください。",
    pdaFavorsHumanWhiteParams: "PDA があなたの白番に有利に働いているため、AI は慎重に打ちます。AI に全力で勝ちに来させるには、「エンジンパラメータの設定」を開き、playoutDoublingAdvantage の行で「黒番」を選んでください。",
  },
  KoKr: {
    pdaSideBlack: "흑",
    pdaSideWhite: "백",
    pdaSideBlackTip: "차례와 관계없이 PDA를 흑에 유리하게 적용합니다",
    pdaSideWhiteTip: "차례와 관계없이 PDA를 백에 유리하게 적용합니다",
    pdaSideName: "유리한 쪽",
    pdaDynamicNote: "동적 PDA는 사람과의 대국에서 KataGo가 직접 두는 수에만 적용됩니다. 엔진 설정 파일에서 dynamicPlayoutDoublingAdvantageCapPerOppLead를 설정하고 엔진을 다시 시작하면 적용됩니다.",
    pdaFavorsHumanBlack: "PDA가 내가 두는 흑에 유리하게 적용되어 AI가 조심스럽게 둡니다. AI가 이기려고 두게 하려면 도구 모음의 'PDA' 옆에서 '백'을 선택하세요.",
    pdaFavorsHumanWhite: "PDA가 내가 두는 백에 유리하게 적용되어 AI가 조심스럽게 둡니다. AI가 이기려고 두게 하려면 도구 모음의 'PDA' 옆에서 '흑'을 선택하세요.",
    pdaFavorsHumanBlackParams: "PDA가 내가 두는 흑에 유리하게 적용되어 AI가 조심스럽게 둡니다. AI가 이기려고 두게 하려면 '엔진 파라미터 설정'을 열고 playoutDoublingAdvantage 줄에서 '백'을 선택하세요.",
    pdaFavorsHumanWhiteParams: "PDA가 내가 두는 백에 유리하게 적용되어 AI가 조심스럽게 둡니다. AI가 이기려고 두게 하려면 '엔진 파라미터 설정'을 열고 playoutDoublingAdvantage 줄에서 '흑'을 선택하세요.",
  },
  ThTh: {
    pdaSideBlack: "ฝ่ายดำ",
    pdaSideWhite: "ฝ่ายขาว",
    pdaSideBlackTip: "PDA เข้าข้างฝ่ายดำ ไม่ว่าจะถึงตาฝ่ายใด",
    pdaSideWhiteTip: "PDA เข้าข้างฝ่ายขาว ไม่ว่าจะถึงตาฝ่ายใด",
    pdaSideName: "เข้าข้าง",
    pdaDynamicNote: "PDA แบบไดนามิกมีผลเฉพาะตาที่ KataGo เดินเองในเกมที่เล่นกับคน ตั้งค่า dynamicPlayoutDoublingAdvantageCapPerOppLead ในไฟล์ตั้งค่าของเอนจิน แล้วรีสตาร์ทเอนจินจึงจะมีผล",
    pdaFavorsHumanBlack: "PDA เข้าข้างฝ่ายดำซึ่งคุณเล่นอยู่ AI จึงจะเดินอย่างระมัดระวัง หากต้องการให้ AI เล่นเต็มที่เพื่อชนะ ให้เลือก \"ฝ่ายขาว\" ข้าง PDA บนแถบเครื่องมือ",
    pdaFavorsHumanWhite: "PDA เข้าข้างฝ่ายขาวซึ่งคุณเล่นอยู่ AI จึงจะเดินอย่างระมัดระวัง หากต้องการให้ AI เล่นเต็มที่เพื่อชนะ ให้เลือก \"ฝ่ายดำ\" ข้าง PDA บนแถบเครื่องมือ",
    pdaFavorsHumanBlackParams: "PDA เข้าข้างฝ่ายดำซึ่งคุณเล่นอยู่ AI จึงจะเดินอย่างระมัดระวัง หากต้องการให้ AI เล่นเต็มที่เพื่อชนะ ให้เปิด \"ตั้งค่าพารามิเตอร์เอนจิน\" แล้วเลือก \"ฝ่ายขาว\" ในแถว playoutDoublingAdvantage",
    pdaFavorsHumanWhiteParams: "PDA เข้าข้างฝ่ายขาวซึ่งคุณเล่นอยู่ AI จึงจะเดินอย่างระมัดระวัง หากต้องการให้ AI เล่นเต็มที่เพื่อชนะ ให้เปิด \"ตั้งค่าพารามิเตอร์เอนจิน\" แล้วเลือก \"ฝ่ายดำ\" ในแถว playoutDoublingAdvantage",
  },
});

/** A side's name and what choosing it does. */
export function pdaSide(side: Stone): { name: string; tip: string } {
  return side === "Black"
    ? { name: product("pdaSideBlack"), tip: product("pdaSideBlackTip") }
    : { name: product("pdaSideWhite"), tip: product("pdaSideWhiteTip") };
}

/** The side is shown only with a 激进度 that is on and not 0: a check box (or 修改) and its text. */
export function pdaSideShown(enabled: boolean, text: string): boolean {
  const v = parseJavaDouble(text);
  return enabled && v !== null && v !== 0;
}

/** 搜索线程数 operations the window waits for, by ticket. A newer operation supersedes an older
 *  one, whose waiter gets `null`. */
const threadWaiters = new Map<number, (status: SearchThreadsStatus | null) => void>();
registerViewHandler((view) => {
  const op = view.engine.search_threads_operation;
  if (!op) return;
  for (const [ticket, resolve] of threadWaiters) {
    if (ticket < op.ticket) { threadWaiters.delete(ticket); resolve(null); }
  }
  const resolve = threadWaiters.get(op.ticket);
  if (resolve && op.status.type !== "Running") { threadWaiters.delete(op.ticket); resolve(op.status); }
});

/** The open 引擎参数 window's refresh: its lock (SetKataEngines.refreshOpenDialogs after a game
 *  transition) and the 激进度 side the toolbar may have changed. */
let refreshOpen: (() => void) | null = null;
registerViewHandler(() => refreshOpen?.());

/** How 搜索线程数 operation `ticket` ended (or asks to go on), `null` once another replaced it. */
function threadSettled(ticket: number): Promise<SearchThreadsStatus | null> {
  const op = state.view?.engine.search_threads_operation;
  if (op && op.ticket > ticket) return Promise.resolve(null);
  if (op?.ticket === ticket && op.status.type !== "Running") return Promise.resolve(op.status);
  const { promise, resolve } = Promise.withResolvers<SearchThreadsStatus | null>();
  threadWaiters.set(ticket, resolve);
  return promise;
}

/** SetKataEngines.threadSource{CFG,BENCHMARK,COMMAND}. */
const THREAD_SOURCES: Record<ThreadRestoreSource, () => string> = {
  CFG: () => t("SetKataEngines.threadSourceCFG"),
  BENCHMARK: () => t("SetKataEngines.threadSourceBENCHMARK"),
  COMMAND: () => t("SetKataEngines.threadSourceCOMMAND"),
};

/** The row's messages the core names by key. */
const THREAD_MESSAGES: Record<string, () => string> = {
  "SetKataEngines.threadStale": () => t("SetKataEngines.threadStale"),
  "SetKataEngines.threadInvalid": () => t("SetKataEngines.threadInvalid"),
  "SetKataEngines.threadFailed": () => t("SetKataEngines.threadFailed"),
  "SetKataEngines.threadReadFailed": () => t("SetKataEngines.threadReadFailed"),
  "SetKataEngines.threadRemoteRestoreUnsupported": () => t("SetKataEngines.threadRemoteRestoreUnsupported"),
  "SetKataEngines.threadRestoreFailed": () => t("SetKataEngines.threadRestoreFailed"),
};

/** showThreadError: the message, then the reason with control characters blanked, at most 240
 *  characters. */
function threadError(key: string, detail: string | null = null): Promise<void> {
  let text = THREAD_MESSAGES[key]?.() ?? t(key);
  const reason = detail === null ? "" : messageText(detail).replace(/[\x00-\x1f\x7f]/g, " ").trim();
  if (reason) text += `\n${reason.slice(0, 240)}`;
  return message(t("SetKataEngines.title"), text, "warning");
}

/** Leelaz.isKataGoPda: a KataGoPda build sets its PDA in its own window, not here. */
export function kataGoPda(): boolean {
  return state.view?.engine.foreground?.gtp_name.startsWith("KataGoPda") ?? false;
}

/** 激进度's 黑方／白方 (`playoutDoublingAdvantagePla`) is a Go KataGo parameter: whether the
 *  foreground engine's entry is of 引擎类别 围棋 (as one not identified yet is taken to be). */
export function pdaSideEngine(): boolean {
  const v = state.view;
  const fg = v?.engine.foreground;
  return !fg || entryCategory(v.settings.engine.engines[fg.index]?.category) === "Go";
}

/** Function search shows a hidden group for this run only (Menu.locateTopFunction); the saved
 *  show-*-in-menu choice stays as it is. */
export const kataRevealed: Record<KataParam, boolean> = { Pda: false, Wrn: false };

/** Menu.setUseGfPda / setUseWrn: the toolbar group takes the window's 修改 and value. */
export const kataToolbarUse: Partial<Record<KataParam, (enabled: boolean, text: string) => void>> = {};

/** The toolbar group's 修改 and value now: Java's chkKataEngine* / txtKataEngine*, which the
 *  engine's read-back (LizzieFrame.setPdaAndWrn) and every toolbar edit keep up to date. */
export const kataToolbarState: Partial<Record<KataParam, () => { enabled: boolean; text: string }>> = {};

/** The window's 修改 and value of `param` (SetKataEngines.loadCurrentParameter): the value the
 *  engine reported, shown as the toolbar has it when the toolbar's 修改 and value give that value
 *  (matchesEffectiveValue); the saved ones before the engine reported it, or while an engine
 *  match holds the parameter. */
function current(param: KataParam, enabled: boolean, value: number | null): { enabled: boolean; text: string } {
  const reported = matchActive() ? null : (state.view?.engine.kata_params[param === "Pda" ? "pda" : "wrn"] ?? null);
  if (reported === null) return { enabled, text: value === null ? "" : javaDouble(value) };
  const toolbar = kataToolbarState[param]?.();
  if (toolbar && (toolbar.enabled ? parseJavaDouble(toolbar.text) === reported : reported === 0)) return toolbar;
  return { enabled: reported !== 0, text: javaDouble(reported) };
}

/** The fields' red background: Double.parseDouble fails or the value is outside Java's range. */
export function kataValueInvalid(param: KataParam, text: string): boolean {
  const v = parseJavaDouble(text);
  return v === null || (param === "Pda" ? v < -3 || v > 3 : v < 0 || v > 2);
}

/** setLzSaiEngine: no loaded engine → the hint; KataGo → SetKataEngines; Leela Zero / Sai →
 *  SetLeelaEngines. Java opens SetLeelaEngines for every other engine too, whose options would
 *  not apply; those get Java's not-Leela/Sai notice instead. A KataGo an engine match is using
 *  still opens the window, locked (its preferences can be saved). `locatePda` (the toolbar's "…"
 *  beside 激进度) shows the KataGo window located at its 激进度 row, as function search locates a
 *  setting. */
export async function openEngineParameters(locatePda = false): Promise<void> {
  const foreground = state.view?.engine.foreground;
  if (!foreground?.ready && !(foreground?.katago && matchActive())) { await message(t("Message.title"), t("LizzieFrame.setParamNoEngineHint")); return; }
  if (foreground.katago) { await openKataEngines(locatePda); return; }
  if (foreground.leela_sai) { await openLeelaEngines(); return; }
  await message(t("Message.title"), t("LizzieFrame.setParamsWarning"));
}

/** SetKataEngines.Hint2 (LinkLabel), a note under the group: its red part is drawn as a warning
 *  and its 这里 link opens the KataGo parameter help; the link's own colour is the link style's. */
function hint2(): HTMLElement {
  const el = document.createElement("p");
  el.className = "ds-note kata-params-hint";
  const source = t("SetKataEngines.Hint2").replace(/^<html>|<\/html>$/g, "");
  const parsed = new DOMParser().parseFromString(source, "text/html").body;
  for (const font of parsed.querySelectorAll("font")) {
    const span = document.createElement("span");
    if (font.getAttribute("color") === "red") span.className = "kata-params-warn";
    span.append(...font.childNodes);
    font.replaceWith(span);
  }
  for (const link of parsed.querySelectorAll("a")) {
    const open = document.createElement("button");
    open.type = "button";
    open.className = "ds-link";
    open.title = link.getAttribute("href") ?? "";
    open.append(...link.childNodes);
    open.onclick = async () => {
      try { await invoke("open_katago_parameter_help"); } catch { /* Java ignores a browser that cannot open. */ }
    };
    link.replaceWith(open);
  }
  el.append(...parsed.childNodes);
  return el;
}

/** One SetKataEngines row: 修改, the value, 自动加载 and 在工具栏中控制; `options` is the line that
 *  holds the two check boxes. */
interface Row { el: HTMLElement; options: HTMLElement; edit: HTMLInputElement; value: HTMLInputElement; autoLoad: HTMLInputElement; inMenu: HTMLInputElement }
/** SetKataEngines.draft: a row's 修改 and value, and its 自动加载 and value, as text. */
interface Draft { value: string; auto: string }
function draft(r: Row): Draft {
  return { value: `${r.edit.checked} ${r.value.value}`, auto: `${r.autoLoad.checked} ${r.value.value}` };
}

/** A parameter's row: its name with Java's range hint under it and 自动加载 / 在工具栏中控制 on a
 *  line under the hint; the value and 修改 (a switch) at the end, so every row of the group ends
 *  on the same line. */
function paramRow(host: HTMLElement, param: KataParam, label: string, enabled: boolean, text: string, autoLoad: boolean, inMenu: boolean): Row {
  const [name, hint] = paramCaption(label);
  const auto = checkbox(t("SetKataEngines.lblAutoLoad"), autoLoad);
  const menu = checkbox(t("SetKataEngines.lblShowInMenu"), inMenu);
  const edit = switchBox(enabled), value = input(text);
  value.dataset.key = `kataParams.${param.toLowerCase()}`;
  edit.dataset.key = `kataParams.${param.toLowerCase()}Edit`;
  auto.input.dataset.key = `kataParams.${param.toLowerCase()}AutoLoad`;
  menu.input.dataset.key = `kataParams.${param.toLowerCase()}InMenu`;
  value.inputMode = "decimal";
  value.setAttribute("aria-label", name);
  edit.setAttribute("aria-label", name);
  const el = row(host, name, hint, value, edit);
  const options = document.createElement("span");
  options.className = "engine-param-options";
  options.append(auto.label, menu.label);
  el.firstElementChild!.append(options);
  const r: Row = { el, options, edit, value, autoLoad: auto.input, inMenu: menu.input };
  const paint = () => r.value.classList.toggle("invalid", kataValueInvalid(param, r.value.value));
  r.value.addEventListener("input", paint);
  paint();
  // 修改 off clears and disables 自动加载; a checked 自动加载 turns 修改 on when opening.
  const editChanged = () => {
    r.value.disabled = !r.edit.checked;
    r.autoLoad.disabled = !r.edit.checked;
    if (!r.edit.checked) r.autoLoad.checked = false;
  };
  r.edit.onchange = editChanged;
  if (autoLoad) r.edit.checked = true;
  editChanged();
  return r;
}

async function openKataEngines(locatePda: boolean): Promise<void> {
  const view = state.view;
  if (!view) return;
  const s = view.settings.engine;
  const p = s.kata_params;
  const pdaEngine = kataGoPda();
  const body = document.createElement("div");
  body.className = "engine-params";

  const pdaNow = current("Pda", s.kata_pda_enabled, s.kata_pda);
  const pda = paramRow(body, "Pda", t("SetKataEngines.lblPDA"), pdaNow.enabled, pdaNow.text, p.autoLoadPda, p.showPda);
  if (pdaEngine) {
    // SetKataEngines.java:591-605: a KataGoPda engine's PDA is set from the toolbar's own panel;
    // the row shows that instead of its controls and check boxes.
    const note = document.createElement("span");
    note.className = "kata-params-pda-engine";
    note.textContent = t("SetKataEngines.lblPdaEngineUseMenu");
    pda.el.lastElementChild!.replaceChildren(note);
    pda.options.remove();
  }
  // 激进度's 黑方／白方 on a line under the row's check boxes while its 激进度 is not 0, then the note
  // on dynamic PDA. The choice is a draft like the rows: 确定 applies it. Until the user picks one
  // here, the line follows the toolbar's choice.
  let side: { line: HTMLElement; choice: Segmented<Stone> } | null = null;
  let sideTouched = false;
  if (!pdaEngine) {
    const choice = segmented<Stone>("kata-params-pda-side", [["Black", pdaSide("Black").name], ["White", pdaSide("White").name]], p.pdaFavoredSide);
    choice.el.setAttribute("aria-label", product("pdaSideName"));
    choice.inputs.forEach((radio, k) => {
      const value: Stone = k === 0 ? "Black" : "White";
      radio.dataset.key = `kataParams.pdaSide${value}`;
      radio.parentElement!.title = pdaSide(value).tip;
      // A click, also on the side already chosen: choosing the saved side gives it back to an engine
      // a GTP console write moved to the other.
      radio.onclick = () => { sideTouched = true; };
    });
    const caption = document.createElement("span");
    caption.textContent = product("pdaSideName");
    const line = document.createElement("span");
    line.className = "engine-param-options kata-params-pda-side";
    line.append(caption, choice.el);
    const note = document.createElement("span");
    note.className = "ds-row-sub";
    note.dataset.key = "kataParams.pdaDynamicNote";
    note.textContent = product("pdaDynamicNote");
    pda.el.firstElementChild!.append(line, note);
    side = { line, choice };
    pda.value.addEventListener("input", () => refreshOpen?.());
  }
  const wrnNow = current("Wrn", p.wrnEnabled, p.wrn);
  const wrn = paramRow(body, "Wrn", t("SetKataEngines.lblWRN"), wrnNow.enabled, wrnNow.text, p.autoLoadWrn, p.showWrn);
  // SetKataEngines.refreshParameterEditors: until an engine match gave its parameters back
  // (EngineGameModule.ordinaryParametersHidden) both rows are locked, with
  // EngineGameParameterControls.explainAdvancedLock's words; a genmove game also holds 广度
  // (SetKataEngines.java:586-589). Java puts the words in each control's tooltip only, which a
  // disabled control does not show here, so they are also a line under the rows.
  const lockNote = groupNote(body, t("EngineGameParameters.useGamePanel"));
  lockNote.dataset.key = "kataParams.useGamePanel";
  const lock = () => {
    const v = state.view;
    const engineGame = matchActive(v);
    const wrnOwned = engineGame || v?.game?.kind === "Genmove";
    const tip = engineGame ? t("EngineGameParameters.useGamePanel") : "";
    for (const [r, owned] of [[pda, engineGame], [wrn, wrnOwned]] as const) {
      if (r.edit.disabled !== owned) r.edit.disabled = owned;
      const value = owned || !r.edit.checked;
      if (r.value.disabled !== value) r.value.disabled = value;
      for (const c of [r.edit, r.value]) if (c.title !== tip) c.title = tip;
      // A locked row cannot be corrected, so it is not marked invalid (an unsaved value is empty).
      const invalid = !owned && kataValueInvalid(r === pda ? "Pda" : "Wrn", r.value.value);
      if (r.value.classList.contains("invalid") !== invalid) r.value.classList.toggle("invalid", invalid);
    }
    if (lockNote.hidden === engineGame) lockNote.hidden = !engineGame;
    if (!side) return;
    // A 五子棋 or Caro engine takes no side: the line is not shown.
    const hidden = !pdaSideShown(pda.edit.checked, pda.value.value) || !pdaSideEngine();
    if (side.line.hidden !== hidden) side.line.hidden = hidden;
    // Like the toolbar's, the side cannot change while the 激进度 is unavailable (an engine match,
    // GMA, another holder); 确定 refuses a side changed before that.
    const sideHeld = engineGame || (v?.engine.kata_params.pda_unavailable ?? null) !== null;
    for (const radio of side.choice.inputs) if (radio.disabled !== sideHeld) radio.disabled = sideHeld;
    const saved = v?.settings.engine.kata_params.pdaFavoredSide;
    if (!sideTouched && saved && side.choice.value() !== saved) side.choice.inputs[saved === "Black" ? 0 : 1].checked = true;
  };
  lock();
  for (const r of [pda, wrn]) r.edit.addEventListener("change", lock);

  // 搜索线程数（本次运行） (SetKataEngines.java:491-528, 754-762, 836-888): the numSearchThreads
  // of the KataGo process this window was opened for; another process makes every step stale.
  const threadsNow = view.engine.search_threads;
  const process = threadsNow?.process ?? null;
  const remote = threadsNow?.remote ?? false;
  const threadTooltip = remote ? t("SetKataEngines.threadRemoteTooltip") : t("SetKataEngines.threadLocalTooltip");
  /** The process's override state; another process's is unknown (overrideState of a stale row). */
  const threadState = () => {
    const v = state.view?.engine.search_threads;
    return v && v.process === process ? v.state : "Unknown";
  };
  const [threadName, threadHint] = paramCaption(t("SetKataEngines.lblNumSearchThreads"));
  const threads = document.createElement("span");
  threads.textContent = threadName;
  threads.title = threadTooltip;
  const threadOn = threadState() === "On";
  const threadCheck = switchBox(threadOn);
  threadCheck.dataset.key = "kataParams.threadsEdit";
  threadCheck.setAttribute("aria-label", threadName);
  const threadValue = input("");
  threadValue.inputMode = "numeric";
  threadValue.setAttribute("aria-label", threadName);
  threadValue.dataset.key = "kataParams.threads";
  threadValue.disabled = !threadOn;
  threadValue.value = threadsNow?.confirmed?.toString() ?? "";
  threadValue.title = t("SetKataEngines.threadUnknown");
  // The read status is a line under the row's hint; it is gone while there is nothing to say.
  const threadStatus = document.createElement("span");
  threadStatus.className = "ds-row-sub kata-params-thread-status";
  threadStatus.setAttribute("role", "status");
  threadStatus.dataset.key = "kataParams.threadsStatus";
  threadStatus.textContent = process === null ? ""
    : threadsNow?.confirmed == null ? t("SetKataEngines.threadReading") : t("SetKataEngines.threadRefreshing");
  let threadEdited = false;
  threadValue.addEventListener("input", () => { threadEdited = true; });
  const threadTooltips = () => {
    const title = process !== null && threadState() === "Unknown" ? t("SetKataEngines.threadProvenanceUnknown") : threadTooltip;
    threadCheck.title = threadValue.title = title;
  };
  threadTooltips();
  // A remote engine's override cannot be unchecked: its source is the server's.
  threadCheck.onchange = () => {
    if (remote && !threadCheck.checked && threadState() === "On") {
      threadCheck.checked = true;
      void threadError("SetKataEngines.threadRemoteRestoreUnsupported");
    }
    threadValue.disabled = !threadCheck.checked;
  };
  const keepThreadOverride = () => {
    if (threadState() === "On") { threadCheck.checked = true; threadValue.disabled = false; }
  };
  // The value and the override switch at the end of the row, like the parameters above.
  row(body, threads, threadHint, threadValue, threadCheck).firstElementChild!.append(threadStatus);
  groupNote(body, t("SetKataEngines.lblHint"));
  body.append(hint2());

  // A 搜索线程数 step in progress keeps the window open and its buttons disabled.
  let busy = false;
  let open = true;
  const dialog = formPanel(t("SetKataEngines.title"), body, async () => !busy);
  refreshOpen = lock;
  void dialog.closed.then(() => {
    open = false;
    refreshOpen = null;
  });
  // applyExistingSettings saves only what changed since the window loaded it (loadedPda,
  // loadedAutoPda, …), so an unchanged copy never overwrites newer engine or saved values; a
  // checked 广度 or 自动加载 whose text is not a number in 0..2 is not taken
  // (OrdinaryBreadth.validDraft). While an engine match holds the parameters only the
  // preferences are saved.
  const drafts = (): Record<KataParam, Draft> => ({ Pda: draft(pda), Wrn: draft(wrn) });
  const loaded = drafts();
  const edits = (param: KataParam, r: Row): KataParamEdit => {
    const now = draft(r);
    const valid = param === "Pda" || !kataValueInvalid("Wrn", r.value.value);
    return {
      enabled: r.edit.checked,
      value: parseJavaDouble(r.value.value),
      auto_load: r.autoLoad.checked,
      edited: !matchActive() && now.value !== loaded[param].value && (!r.edit.checked || valid),
      auto_load_edited: now.auto !== loaded[param].auto && (!r.autoLoad.checked || valid),
    };
  };
  const rows = (): KataEngineParamsEdit => ({
    pda: pdaEngine ? null : edits("Pda", pda),
    // The side chosen in the row, the saved one included: it gives that side back to an engine a
    // GTP console write moved to the other.
    pda_side: side && sideTouched && pdaSideEngine() ? side.choice.value() : null,
    wrn: edits("Wrn", wrn),
    show_pda: pda.inMenu.checked,
    show_wrn: wrn.inMenu.checked,
  });
  // applyExistingSettings reads the rows once the 搜索线程数 step ended (SetKataEngines.java:653-660):
  // rows edited while it ran are saved again. A toolbar group takes a row only when the engine
  // got it (setUseGfPda / setUseWrn).
  const finish = async (committed: KataEngineParamsEdit, at: Record<KataParam, Draft>) => {
    for (const [param, edit] of [["Pda", committed.pda], ["Wrn", committed.wrn]] as const) {
      if (edit?.edited) loaded[param].value = at[param].value;
      if (edit?.auto_load_edited) loaded[param].auto = at[param].auto;
    }
    const now = rows();
    const shown = { pda: [pda.edit.checked, pda.value.value] as const, wrn: [wrn.edit.checked, wrn.value.value] as const };
    const again = [now.pda, now.wrn].some((e) => e?.edited || e?.auto_load_edited) || now.pda_side !== committed.pda_side;
    if (again || now.show_pda !== committed.show_pda || now.show_wrn !== committed.show_wrn) {
      const result = await run({ type: "SaveKataEngineParams", params: now });
      if (!result || result.type === "Refused") return;
    }
    if (!pdaEngine && (committed.pda?.edited || now.pda?.edited)) kataToolbarUse.Pda?.(...shown.pda);
    if (committed.wrn.edited || now.wrn.edited) kataToolbarUse.Wrn?.(...shown.wrn);
    await dialog.close();
  };
  /** One step of the row; resolves to how it ended, `null` when it did not run. */
  const threadStep = async (op: SearchThreadsCommand) => {
    busy = apply.disabled = cancel.disabled = true;
    try {
      const result = await run({ type: "SearchThreads", op });
      return result?.type === "SearchThreads" ? { ticket: result.ticket, status: await threadSettled(result.ticket) } : null;
    } finally {
      busy = apply.disabled = cancel.disabled = false;
    }
  };
  // confirmSettings: the core decides between saving, setting and restoring.
  const apply = primaryButton(t("SetKataEngines.btnApply"), async () => {
    if (busy) return;
    const params = rows();
    const at = drafts();
    if (process === null) {
      // No KataGo process: only the other rows (Java runtimeThreads == null).
      if (threadCheck.checked) { await threadError("SetKataEngines.threadStale"); return; }
      const result = await run({ type: "SaveKataEngineParams", params });
      if (result && result.type !== "Refused") await finish(params, at);
      return;
    }
    const step = await threadStep({ type: "Confirm", process, enabled: threadCheck.checked, text: threadValue.value, edited: threadEdited, params });
    let status = step?.status ?? null;
    if (step && status?.type === "ConfirmRestore") {
      const recommended = status.recommended === null ? t("SetKataEngines.threadSourceUnknown") : String(status.recommended);
      const warning = format(t("SetKataEngines.threadRestoreConfirm"), THREAD_SOURCES[status.source](), recommended);
      if (!(await confirm(t("SetKataEngines.title"), warning))) {
        threadCheck.checked = true;
        threadValue.disabled = false;
        return;
      }
      status = (await threadStep({ type: "Restore", ticket: step.ticket }))?.status ?? null;
      if (status?.type === "Failed") threadTooltips();
    }
    if (!status || !open) return;
    if (status.type === "Done") { await finish(params, at); return; }
    if (status.type !== "Failed") return;
    if (status.message_key === "SetKataEngines.threadRemoteRestoreUnsupported" || status.message_key === "SetKataEngines.threadRestoreFailed") keepThreadOverride();
    await threadError(status.message_key, status.detail);
    if (status.message_key === "SetKataEngines.threadInvalid") threadValue.focus();
  });
  apply.dataset.key = "kataParams.apply";
  const cancel = button(t("SetKataEngines.btnCancel"), () => void dialog.close());
  cancel.dataset.key = "kataParams.cancel";
  footer(body, { primary: apply, cancel });
  if (locatePda) locateControl(pda.value.disabled ? pda.edit : pda.value, pda.el);

  // Opening reads the process's value; a value the user typed meanwhile stays.
  if (process !== null) {
    const read = async () => {
      const result = await run({ type: "SearchThreads", op: { type: "Read", process } });
      const status = result?.type === "SearchThreads" ? await threadSettled(result.ticket) : null;
      if (!status || !open) return;
      if (status.type === "Failed" && status.message_key === "SetKataEngines.threadStale") {
        if (!threadEdited) threadValue.value = "";
        threadStatus.textContent = t("SetKataEngines.threadReadFailed");
        threadStatus.title = t("SetKataEngines.threadStale");
      } else if (status.type === "Done") {
        threadStatus.textContent = "";
        threadStatus.title = "";
        if (status.threads !== null && !threadEdited) threadValue.value = String(status.threads);
      } else {
        threadStatus.textContent = t("SetKataEngines.threadReadFailed");
        threadStatus.title = t("SetKataEngines.threadReadFailedHint");
      }
      threadTooltips();
    };
    void read();
  }
  await dialog.closed;
}
