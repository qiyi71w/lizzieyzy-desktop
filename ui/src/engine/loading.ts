// What the status lines' 引擎正在加载中 and 引擎未成功加载 leave out for want of room: a card just
// above them in the same column. While the foreground engine starts it shows the time since the
// start, the engine's last startup line, a notice when the engine tunes for the GPU (a first run
// does, for minutes) and the way to the GTP 控制台; engines report no percentage, so none is shown.
// For an engine that failed it shows why, until it is closed or another engine takes the seat.
import type { EngineStartupView } from "../contract/generated";
import { closeBox } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { showConsole } from "./console";

registerProduct({
  ZhCn: {
    engineLoadingElapsed: "已用 {0}",
    engineLoadingTuning: "首次运行需要调优，可能要几分钟",
    engineLoadingConsole: "查看 GTP 控制台",
  },
  ZhTw: {
    engineLoadingElapsed: "已用 {0}",
    engineLoadingTuning: "首次執行需要調校，可能要幾分鐘",
    engineLoadingConsole: "查看 GTP 控制檯",
  },
  EnUs: {
    engineLoadingElapsed: "Elapsed {0}",
    engineLoadingTuning: "The first run tunes for this GPU, which can take several minutes",
    engineLoadingConsole: "Show GTP Console",
  },
  JaJp: {
    engineLoadingElapsed: "経過 {0}",
    engineLoadingTuning: "初回は GPU に合わせたチューニングが必要で、数分かかることがあります",
    engineLoadingConsole: "GTP コンソールを表示",
  },
  KoKr: {
    engineLoadingElapsed: "경과 {0}",
    engineLoadingTuning: "처음 실행할 때는 GPU 튜닝이 필요해 몇 분 걸릴 수 있습니다",
    engineLoadingConsole: "GTP 콘솔 보기",
  },
  ThTh: {
    engineLoadingElapsed: "ผ่านไป {0}",
    engineLoadingTuning: "การรันครั้งแรกต้องปรับจูนให้เข้ากับ GPU ซึ่งอาจใช้เวลาหลายนาที",
    engineLoadingConsole: "ดู GTP คอนโซล",
  },
});

/** What the card shows: a starting foreground engine, or why the foreground engine is down. */
export type LoadingDetails = { kind: "loading"; startup: EngineStartupView } | { kind: "down"; reason: string };

/** `ms` as m:ss, or h:mm:ss from an hour on. */
function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const two = (n: number) => String(n).padStart(2, "0");
  const h = Math.floor(s / 3600);
  return h ? `${h}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}` : `${Math.floor(s / 60)}:${two(s % 60)}`;
}

let card: HTMLElement | null = null;
let shownSig = "";
let elapsed: HTMLElement | null = null;
let started = 0;
let timer: number | undefined;
/** The failure reason the user closed; shown again for another failure. */
let closedReason: string | null = null;

function tick(): void {
  if (elapsed) elapsed.textContent = product("engineLoadingElapsed", clock(Date.now() - started));
}

function consoleLink(): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "ds-link";
  b.dataset.key = "engine.loading.console";
  b.textContent = product("engineLoadingConsole");
  b.onclick = () => void showConsole();
  return b;
}

function build(el: HTMLElement, d: LoadingDetails): void {
  el.replaceChildren();
  elapsed = null;
  if (d.kind === "loading") {
    el.setAttribute("aria-label", t("LizzieFrame.display.loading"));
    const head = document.createElement("div");
    head.className = "engine-loading-head";
    elapsed = document.createElement("span");
    elapsed.className = "engine-loading-elapsed";
    elapsed.dataset.key = "engine.loading.elapsed";
    head.append(elapsed, consoleLink());
    el.append(head);
    if (d.startup.line) {
      const line = document.createElement("div");
      line.className = "engine-loading-line";
      line.dataset.key = "engine.loading.line";
      line.textContent = d.startup.line;
      line.title = d.startup.line;
      el.append(line);
    }
    if (d.startup.tuning) {
      const note = document.createElement("div");
      note.className = "engine-loading-tuning";
      note.dataset.key = "engine.loading.tuning";
      note.textContent = product("engineLoadingTuning");
      el.append(note);
    }
    started = d.startup.started_ms;
    tick();
  } else {
    el.setAttribute("aria-label", t("LizzieFrame.display.down"));
    const head = document.createElement("div");
    head.className = "engine-loading-head";
    const reason = document.createElement("div");
    reason.className = "engine-loading-reason";
    reason.dataset.key = "engine.loading.reason";
    reason.textContent = d.reason;
    reason.title = d.reason;
    head.append(reason, closeBox(() => {
      closedReason = d.reason;
      hide();
    }));
    el.append(head, consoleLink());
  }
}

function hide(): void {
  if (card) card.hidden = true;
  shownSig = "";
  elapsed = null;
  window.clearInterval(timer);
  timer = undefined;
}

/** Shows `details` in a card whose bottom edge rests on `above` (the status lines' rectangle in
 *  the workbench), or hides it: no details, or the status lines are not drawn. */
export function showLoadingDetails(details: LoadingDetails | null, above: { x: number; y: number; w: number } | null): void {
  if (details?.kind !== "down") closedReason = null;
  const d = details?.kind === "down" && details.reason === closedReason ? null : details;
  card ??= document.getElementById("engineLoading");
  if (!card) return;
  if (!d || !above) {
    hide();
    return;
  }
  const sig = JSON.stringify(d);
  if (sig !== shownSig) {
    shownSig = sig;
    build(card, d);
  }
  if (elapsed && timer === undefined) timer = window.setInterval(tick, 1000);
  if (!elapsed && timer !== undefined) {
    window.clearInterval(timer);
    timer = undefined;
  }
  card.style.left = `${above.x + 8}px`;
  card.style.width = `${Math.max(0, above.w - 16)}px`;
  card.style.top = `${above.y}px`;
  card.hidden = false;
}

/** The card as shown, for automation: its texts and client box; null while hidden. */
export function loadingDetailsReport(): { elapsed: string | null; line: string | null; tuning: string | null; reason: string | null; console: string | null; box: { x: number; y: number; w: number; h: number } } | null {
  if (!card || card.hidden) return null;
  const text = (key: string) => card!.querySelector<HTMLElement>(`[data-key="${key}"]`)?.textContent ?? null;
  const r = card.getBoundingClientRect();
  return {
    elapsed: text("engine.loading.elapsed"),
    line: text("engine.loading.line"),
    tuning: text("engine.loading.tuning"),
    reason: text("engine.loading.reason"),
    console: text("engine.loading.console"),
    box: { x: r.left, y: r.top, w: r.width, h: r.height },
  };
}
