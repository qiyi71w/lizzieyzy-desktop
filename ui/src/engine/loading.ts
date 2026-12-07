// What 引擎正在加载中, 引擎未成功加载 and 引擎异常关闭 leave out for want of room: a section just above the status
// lines, part of the left column's card (or, in 双引擎模式, where there are no status lines, a box
// above the main engine's strip on the left board). While the foreground engine starts it shows
// the time since the start, the engine's last startup line, a notice when the engine tunes for the
// GPU (a first run does, for minutes) and the way to the GTP 控制台; engines report no percentage,
// so none is shown. For an engine that failed it shows why, until it is closed or another engine
// takes the seat; every new failure shows it again. When the record and the foreground engine are
// of different 引擎类别 (棋类不符, the analysis paused) it says which and offers the record's default
// engine and 引擎设置; when the chosen 智子模型 is not for the record (智子模型不适用) it names the
// weight and offers 智子模型.
//
// The elements stay while their state does and only their texts change, so the focus stays on
// 查看 GTP 控制台 while lines arrive; Enter and Space on its buttons are theirs (activation), not
// the workbench's shortcuts.
import { run, state } from "../app";
import type { AnalysisUnfit, CategoryMismatchView, DownReason, EngineDownView, EngineStartupView } from "../contract/generated";
import { cloudStartText } from "../cloud/service";
import { recordText, scopeText } from "../cloud/weights";
import { closeBox } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { openEngineSettings } from "../setup/dialog";
import { analysisUnfitText, categoryName } from "./category";
import { showConsole } from "./console";
import { diagnosisText } from "./diagnosis";
import { remoteFailureText } from "./remote";
import { tuningText } from "./tuningText";

registerProduct({
  ZhCn: {
    engineLoadingElapsed: "已用 {0}",
    engineLoadingTuning: "首次运行需要调优，可能要几分钟",
    engineLoadingConsole: "查看 GTP 控制台",
    engineExitedCode: "引擎进程已结束（退出码 {0}）",
    engineTerminated: "引擎进程已被终止",
    engineStoppedUnexpectedly: "引擎异常关闭",
  },
  ZhTw: {
    engineLoadingElapsed: "已用 {0}",
    engineLoadingTuning: "首次執行需要調校，可能要幾分鐘",
    engineLoadingConsole: "查看 GTP 控制檯",
    engineExitedCode: "引擎程序已結束（結束代碼 {0}）",
    engineTerminated: "引擎程序已被終止",
    engineStoppedUnexpectedly: "引擎異常關閉",
  },
  EnUs: {
    engineLoadingElapsed: "Elapsed {0}",
    engineLoadingTuning: "The first run tunes for this GPU, which can take several minutes",
    engineLoadingConsole: "Show GTP console",
    engineExitedCode: "The engine exited (exit code {0})",
    engineTerminated: "The engine process was terminated",
    engineStoppedUnexpectedly: "Engine stopped unexpectedly",
  },
  JaJp: {
    engineLoadingElapsed: "経過 {0}",
    engineLoadingTuning: "初回は GPU に合わせたチューニングが必要で、数分かかることがあります",
    engineLoadingConsole: "GTP コンソールを表示",
    engineExitedCode: "エンジンが終了しました（終了コード {0}）",
    engineTerminated: "エンジンのプロセスが強制終了されました",
    engineStoppedUnexpectedly: "エンジンが予期せず終了しました",
  },
  KoKr: {
    engineLoadingElapsed: "경과 {0}",
    engineLoadingTuning: "처음 실행할 때는 GPU 튜닝이 필요해 몇 분 걸릴 수 있습니다",
    engineLoadingConsole: "GTP 콘솔 보기",
    engineExitedCode: "엔진이 종료되었습니다(종료 코드 {0})",
    engineTerminated: "엔진 프로세스가 강제 종료되었습니다",
    engineStoppedUnexpectedly: "엔진이 의도치 않게 종료되었습니다",
  },
  ThTh: {
    engineLoadingElapsed: "ผ่านไป {0}",
    engineLoadingTuning: "การรันครั้งแรกต้องปรับจูนให้เข้ากับ GPU ซึ่งอาจใช้เวลาหลายนาที",
    engineLoadingConsole: "ดูคอนโซล GTP",
    engineExitedCode: "เอนจินปิดตัวลงแล้ว (รหัสออก {0})",
    engineTerminated: "กระบวนการเอนจินถูกยุติ",
    engineStoppedUnexpectedly: "เอนจินสิ้นสุดลงโดยไม่ได้ตั้งใจ",
  },
});

/** 引擎异常关闭: a foreground engine failed after it was ready. The engine-ended window's title, and
 *  the status area's for such a failure. */
export function stoppedUnexpectedlyText(): string {
  return product("engineStoppedUnexpectedly");
}

/** What the status area calls `down`: 引擎未成功加载 for a failure before the engine was ready,
 *  引擎异常关闭 for one after. */
export function downTitle(down: EngineDownView): string {
  return down.during_startup ? t("LizzieFrame.display.down") : stoppedUnexpectedlyText();
}

/** What the section shows: a starting foreground engine, why the foreground engine is down,
 *  棋类不符 with the foreground engine (`engine`, its name), or why 精析设置's analysis engine does
 *  not analyse the record, which leaves its winrate graph without automatic quick analysis
 *  (`settings` opens 精析设置). */
export type LoadingDetails =
  | { kind: "loading"; startup: EngineStartupView }
  | { kind: "down"; down: EngineDownView }
  | { kind: "mismatch"; mismatch: CategoryMismatchView; engine: string }
  | { kind: "unfit"; unfit: AnalysisUnfit; settings: () => void };

/** Where it goes, in the workbench's coordinates: its bottom edge rests on `y`. `card`: the left
 *  column's card above the status lines, which already name the state; `board`: over the left
 *  board in 双引擎模式, where it names the state itself. */
export type LoadingPlace = { x: number; y: number; w: number; place: "card" | "board" };

/** The reason in the interface's words: what this program reports by kind is worded here (as the
 *  failure dialog words remote and 智子 failures and refusals with an explanation); the engine's
 *  own text is shown as it came, credentials already masked by the core. */
function reasonText(reason: DownReason): string {
  switch (reason.type) {
    case "Output":
    case "Message":
      return reason.text;
    case "Exited":
      return reason.code === null ? product("engineTerminated") : product("engineExitedCode", reason.code);
    case "Refused":
      return tuningText(reason.key);
    case "Remote":
      return remoteFailureText(reason.failure);
    case "Cloud":
      return cloudStartText(reason.failure, "");
    case "Diagnosis":
      return diagnosisText(reason.diagnosis);
  }
}

/** `ms` as m:ss, or h:mm:ss from an hour on. */
function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const two = (n: number) => String(n).padStart(2, "0");
  const h = Math.floor(s / 3600);
  return h ? `${h}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}` : `${Math.floor(s / 60)}:${two(s % 60)}`;
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, className: string, key?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  e.className = className;
  if (key) e.dataset.key = key;
  return e;
}

function consoleLink(): HTMLButtonElement {
  const b = el("button", "ds-link engine-loading-console", "engine.loading.console");
  b.type = "button";
  b.textContent = product("engineLoadingConsole");
  b.onclick = () => void showConsole();
  return b;
}

/** The elements of one state, kept while it lasts. */
type Parts = {
  kind: LoadingDetails["kind"];
  title: HTMLElement;
  elapsed: HTMLElement;
  line: HTMLElement;
  tuning: HTMLElement;
  reason: HTMLElement;
  /** 棋类不符's 换用「…」. */
  switchTo: HTMLButtonElement;
  /** 棋类不符's 引擎设置… (智子模型… when the weight is what does not fit); the analysis engine's
   *  精析设置…. */
  settings: HTMLButtonElement;
};

let card: HTMLElement | null = null;
let parts: Parts | null = null;
let started = 0;
let timer: number | undefined;
/** The failure the user closed (its number); a later one shows again. */
let closedFailure: number | null = null;
/** The failure on show, for the close box. */
let shownFailure: number | null = null;

function tick(): void {
  if (parts?.kind === "loading") parts.elapsed.textContent = product("engineLoadingElapsed", clock(Date.now() - started));
}

function build(root: HTMLElement, kind: LoadingDetails["kind"]): Parts {
  const p: Parts = {
    kind,
    title: el("div", "engine-loading-title"),
    elapsed: el("span", "engine-loading-elapsed", "engine.loading.elapsed"),
    line: el("div", "engine-loading-line", "engine.loading.line"),
    tuning: el("span", "engine-loading-tuning", "engine.loading.tuning"),
    reason: el("div", "engine-loading-reason", "engine.loading.reason"),
    switchTo: el("button", "ds-link", "engine.mismatch.switch"),
    settings: el("button", "ds-link", "engine.mismatch.settings"),
  };
  const head = el("div", "engine-loading-head");
  if (kind === "loading") {
    root.setAttribute("aria-label", t("LizzieFrame.display.loading"));
    p.title.textContent = t("LizzieFrame.display.loading");
    head.append(p.elapsed, consoleLink());
    p.tuning.textContent = product("engineLoadingTuning");
    root.replaceChildren(p.title, head, p.line, p.tuning);
  } else if (kind === "mismatch") {
    p.settings.type = p.switchTo.type = "button";
    const actions = el("div", "engine-loading-actions");
    actions.append(p.switchTo, p.settings);
    root.replaceChildren(p.title, p.reason, actions);
  } else if (kind === "unfit") {
    p.settings.type = "button";
    p.settings.dataset.key = "engine.unfit.settings";
    const actions = el("div", "engine-loading-actions");
    actions.append(p.settings);
    root.replaceChildren(p.reason, actions);
  } else {
    const close = closeBox(() => {
      closedFailure = shownFailure;
      hide();
    });
    head.append(p.reason, close);
    root.replaceChildren(p.title, head, consoleLink());
  }
  return p;
}

function hide(): void {
  if (card) card.hidden = true;
  parts = null;
  shownFailure = null;
  window.clearInterval(timer);
  timer = undefined;
}

function setText(e: HTMLElement, text: string): void {
  if (e.textContent !== text) e.textContent = text;
  if (e.title !== text) e.title = text;
}

/** Shows `details` at `at`, or hides the section: no details, or nowhere to show them. */
export function showLoadingDetails(details: LoadingDetails | null, at: LoadingPlace | null): void {
  card ??= document.getElementById("engineLoading");
  if (!card) return;
  if (details?.kind !== "down") closedFailure = null;
  if (!details || !at || (details.kind === "down" && details.down.failure === closedFailure)) {
    hide();
    return;
  }
  // A state change rebuilds; within one state only the texts change, so the focus stays.
  if (parts?.kind !== details.kind) parts = build(card, details.kind);
  const p = parts;
  if (details.kind === "loading") {
    started = details.startup.started_ms;
    tick();
    timer ??= window.setInterval(tick, 1000);
    const line = details.startup.line ?? "";
    setText(p.line, line);
    p.line.hidden = !line;
    p.tuning.hidden = !details.startup.tuning;
  } else if (details.kind === "mismatch") {
    window.clearInterval(timer);
    timer = undefined;
    const m = details.mismatch;
    const record = state.view?.document;
    // 智子模型不适用: the categories agree, the chosen weight is not for the record.
    const weight = m.weight !== null && record ? m.weight : null;
    const title = weight !== null ? product("zhiziWeightMismatchTitle") : product("categoryMismatchTitle");
    if (p.title.textContent !== title) p.title.textContent = title;
    if (card.getAttribute("aria-label") !== title) card.setAttribute("aria-label", title);
    let line: string;
    if (weight !== null && record) {
      line = product("zhiziWeightMismatchLine", weight, scopeText(weight), recordText(record));
    } else {
      line = product("categoryMismatchLine", categoryName(m.record), details.engine, categoryName(m.engine));
      if (m.default_index === null) line += product("categoryMismatchNone", categoryName(m.record));
    }
    setText(p.reason, line);
    const index = m.default_index;
    p.switchTo.hidden = index === null;
    if (index !== null) {
      const text = product("categoryMismatchSwitch", m.default_name ?? "");
      if (p.switchTo.textContent !== text) p.switchTo.textContent = p.switchTo.title = text;
      p.switchTo.onclick = () => void run({ type: "SwitchEngine", index });
    }
    const settings = `${weight !== null ? t("RemoteCompute.weightModel") : product("engineSettingsTitle")}…`;
    if (p.settings.textContent !== settings) p.settings.textContent = p.settings.title = settings;
    p.settings.onclick = () => void openEngineSettings(weight !== null ? "remote" : "engines");
  } else if (details.kind === "unfit") {
    window.clearInterval(timer);
    timer = undefined;
    const reason = analysisUnfitText(details.unfit);
    if (card.getAttribute("aria-label") !== reason) card.setAttribute("aria-label", reason);
    setText(p.reason, reason);
    const settings = `${t("Menu.flashAnalyzeSettings")}…`;
    if (p.settings.textContent !== settings) p.settings.textContent = p.settings.title = settings;
    p.settings.onclick = details.settings;
  } else {
    window.clearInterval(timer);
    timer = undefined;
    shownFailure = details.down.failure;
    const title = downTitle(details.down);
    if (p.title.textContent !== title) p.title.textContent = title;
    if (card.getAttribute("aria-label") !== title) card.setAttribute("aria-label", title);
    setText(p.reason, reasonText(details.down.reason));
  }
  card.dataset.place = at.place;
  p.title.hidden = at.place !== "board" || details.kind === "unfit";
  card.style.left = `${at.x}px`;
  card.style.width = `${Math.max(0, at.w)}px`;
  card.style.top = `${at.y}px`;
  card.hidden = false;
}

/** Enter and Space on the section's buttons press them; they do not reach the workbench's
 *  shortcuts (Space would toggle the analysis, Enter report an unavailable key). */
export function startLoadingDetails(): void {
  const root = document.getElementById("engineLoading");
  if (!root) return;
  const own = (e: KeyboardEvent) => {
    if ((e.key === "Enter" || e.key === " ") && e.target instanceof HTMLButtonElement && !e.ctrlKey && !e.altKey && !e.metaKey) e.stopPropagation();
  };
  root.addEventListener("keydown", own);
  root.addEventListener("keyup", own);
}

/** The section as shown, for automation: its accessible name and texts and client box, and each
 *  shown text's box, computed colour (for contrast measurements on the rendered section) and
 *  whether it is cut short (`cut`); null while hidden. */
export function loadingDetailsReport(): {
  name: string | null; place: string | null; title: string | null; elapsed: string | null; line: string | null; tuning: string | null;
  reason: string | null; reasonTitle: string | null; console: string | null; switchTo: string | null; settings: string | null;
  box: { x: number; y: number; w: number; h: number };
  texts: { key: string; color: string; box: { x: number; y: number; w: number; h: number }; cut: boolean }[];
} | null {
  if (!card || card.hidden) return null;
  const shown = (key: string) => {
    const e = card!.querySelector<HTMLElement>(`[data-key="${key}"]`);
    return e && !e.hidden ? e.textContent : null;
  };
  const r = card.getBoundingClientRect();
  const reason = card.querySelector<HTMLElement>('[data-key="engine.loading.reason"]');
  return {
    name: card.getAttribute("aria-label"),
    place: card.dataset.place ?? null,
    title: parts && !parts.title.hidden ? parts.title.textContent : null,
    elapsed: shown("engine.loading.elapsed"),
    line: shown("engine.loading.line"),
    tuning: shown("engine.loading.tuning"),
    reason: shown("engine.loading.reason"),
    reasonTitle: reason?.title ?? null,
    console: shown("engine.loading.console"),
    switchTo: shown("engine.mismatch.switch"),
    settings: shown("engine.mismatch.settings") ?? shown("engine.unfit.settings"),
    box: { x: r.left, y: r.top, w: r.width, h: r.height },
    texts: [...card.querySelectorAll<HTMLElement>(".engine-loading-title, [data-key]")]
      .filter((e) => !e.hidden && e.textContent && e.getClientRects().length > 0)
      .map((e) => {
        const b = e.getBoundingClientRect();
        return {
          key: e.dataset.key ?? "engine.loading.title", color: getComputedStyle(e).color, box: { x: b.left, y: b.top, w: b.width, h: b.height },
          cut: e.scrollWidth > e.clientWidth + 1 || e.scrollHeight > e.clientHeight + 1,
        };
      }),
  };
}
