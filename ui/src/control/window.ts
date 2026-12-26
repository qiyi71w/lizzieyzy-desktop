// 独立棋局控制面板 window (Controller.java): eight large buttons in a 4 x 2 grid filling the window.
// Each press goes to the main window, which owns the record and runs the command. The browsing
// buttons show the shared step icons, keep Java's arrow text as their unseen text and are named
// (accessible name and tooltip) by what they do; 返回主分支 and 涂鸦 show their icon beside their
// name, or above it when the two do not fit side by side. Every window resize sizes each button's
// glyph as Java's setBtnFont sizes its font: min(0.9 x content width / Java text length,
// 0.5 x content height), the icon's side and, on a named button, its name's font size. The icons
// fill that side as Java's characters fill their font size: each set (the six arrows, the two
// named buttons' icons) is drawn in a square frame fitted to its strokes instead of the shared
// 16-unit grid with its margin, scaled uniformly and centred, the stroke kept at 1.5/16 of the frame.
import { frameReport, mountProductBar } from "../chrome/windowBar";
import { emitTo } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { icon, type IconName } from "../design/icons";
import { product, registerProduct, setLanguage, t } from "../i18n";
import { CONTROL_DATA_EVENT, CONTROL_INPUT_EVENT, type ControlButton, type ControlInput, type ControlPayload } from "./model";
import "../design/window";
import "../chrome/compactTool.css";
import "./control.css";

registerProduct({
  ZhCn: { controlFirstMove: "跳到第一手", controlLastMove: "跳到最后一手", controlBackFive: "后退 5 手", controlForwardFive: "前进 5 手" },
  ZhTw: { controlFirstMove: "跳到第一手", controlLastMove: "跳到最後一手", controlBackFive: "後退 5 手", controlForwardFive: "前進 5 手" },
  EnUs: { controlFirstMove: "Go to first move", controlLastMove: "Go to last move", controlBackFive: "Back 5 moves", controlForwardFive: "Forward 5 moves" },
  JaJp: { controlFirstMove: "初手へ移動", controlLastMove: "最終手へ移動", controlBackFive: "5手戻る", controlForwardFive: "5手進む" },
  KoKr: { controlFirstMove: "첫 수로 이동", controlLastMove: "마지막 수로 이동", controlBackFive: "5수 뒤로", controlForwardFive: "5수 앞으로" },
  ThTh: { controlFirstMove: "ไปตาแรก", controlLastMove: "ไปตาสุดท้าย", controlBackFive: "ย้อนกลับ 5 ตา", controlForwardFive: "ไปข้างหน้า 5 ตา" },
});

/** Java's buttons and texts in GridLayout order, with their icon, and for an icon-only button its
 *  name (null: the drawn text names it). Texts are read at each render, after the language is set;
 *  literal t() calls keep the keys in the Java string extraction. */
const BUTTONS: [ControlButton, IconName, () => string, (() => string) | null][] = [
  ["first", "step-first", () => "|<", () => product("controlFirstMove")],
  ["last", "step-last", () => ">|", () => product("controlLastMove")],
  ["back5", "step-back-ten", () => "<<", () => product("controlBackFive")],
  ["forward5", "step-forward-ten", () => ">>", () => product("controlForwardFive")],
  ["back1", "step-back", () => "<", () => t("Accessibility.previousMove")],
  ["forward1", "step-forward", () => ">", () => t("Accessibility.nextMove")],
  ["backToMain", "back-to-main", () => t("Controller.btnBackToMain"), null],
  ["painting", "paint-brush", () => t("Controller.btnDrawPainting"), null],
];

export function bootControlPanel(): void {
  const send = (input: ControlInput) => void emitTo("main", CONTROL_INPUT_EVENT, input);
  const bar = document.createElement("div");
  const grid = document.createElement("div");
  grid.id = "cp-grid";
  const buttons = BUTTONS.map(([key, glyph, text, name]) => {
    const b = document.createElement("button");
    b.dataset.key = `control.${key}`;
    const symbol = icon(glyph);
    const label = document.createElement("span");
    label.className = name ? "cp-unseen" : "cp-label";
    b.append(symbol, label);
    b.onclick = () => send({ type: "button", button: key });
    grid.append(b);
    return { b, symbol, label, text, name };
  });
  document.body.append(bar, grid);

  const ICON_STROKE = 1.5 / 16;
  const frame = (symbols: SVGSVGElement[]) => {
    const boxes = symbols.map((s) => s.getBBox());
    const x0 = Math.min(...boxes.map((r) => r.x));
    const y0 = Math.min(...boxes.map((r) => r.y));
    const x1 = Math.max(...boxes.map((r) => r.x + r.width));
    const y1 = Math.max(...boxes.map((r) => r.y + r.height));
    // The geometry plus half a stroke on each side (round caps and joins) fills the frame.
    const side = Math.max(x1 - x0, y1 - y0) / (1 - ICON_STROKE);
    for (const s of symbols) {
      s.setAttribute("viewBox", `${(x0 + x1 - side) / 2} ${(y0 + y1 - side) / 2} ${side} ${side}`);
      s.style.strokeWidth = `${side * ICON_STROKE}`;
    }
  };
  frame(buttons.filter((x) => x.name).map((x) => x.symbol));
  frame(buttons.filter((x) => !x.name).map((x) => x.symbol));

  /** The button's content box (Java: size less the insets), as laid out. */
  const content = (b: HTMLElement) => {
    const s = getComputedStyle(b);
    return {
      width: b.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight),
      height: b.clientHeight - parseFloat(s.paddingTop) - parseFloat(s.paddingBottom),
    };
  };
  const fit = () => {
    for (const { b, text } of buttons) {
      const c = content(b);
      const size = Math.max(0, Math.min((0.9 * c.width) / text().length, 0.5 * c.height));
      b.style.setProperty("--cp-glyph", `${size}px`);
    }
  };

  const tenth = (v: number) => Math.round(v * 10) / 10;
  let lastReport = "";
  const report = () => {
    const report = {
      frame: frameReport(),
      width: window.innerWidth,
      height: window.innerHeight,
      buttons: buttons.map(({ b, symbol, label, name }) => {
        const r = b.getBoundingClientRect();
        const c = content(b);
        const g = symbol.getBoundingClientRect();
        const l = name ? null : label.getBoundingClientRect();
        return {
          key: b.dataset.key!,
          text: b.textContent ?? "",
          x: Math.round(r.left + r.width / 2),
          y: Math.round(r.top + r.height / 2),
          width: Math.round(r.width),
          height: Math.round(r.height),
          content: { width: tenth(c.width), height: tenth(c.height) },
          icon: { x: tenth(g.left), y: tenth(g.top), width: tenth(g.width), height: tenth(g.height) },
          label: l && {
            fontSize: tenth(parseFloat(getComputedStyle(label).fontSize)),
            x: tenth(l.left), y: tenth(l.top), width: tenth(l.width), height: tenth(l.height),
          },
        };
      }),
    };
    const text = JSON.stringify(report);
    if (text === lastReport) return;
    lastReport = text;
    send({ type: "report", report });
  };
  // Controller.componentResized: refit, then report the buttons as drawn.
  new ResizeObserver(() => {
    fit();
    report();
  }).observe(grid);

  const render = (p: ControlPayload) => {
    setLanguage(p.language);
    if (!bar.hasChildNodes()) void mountProductBar(bar, t("Controller.title")).then(report);
    for (const { b, label, text, name } of buttons) {
      label.textContent = text();
      if (name) { b.setAttribute("aria-label", name()); b.title = name(); }
    }
    fit();
    report();
  };

  document.addEventListener("contextmenu", (e) => e.preventDefault());
  const self = getCurrentWebviewWindow();
  void self.listen<ControlPayload>(CONTROL_DATA_EVENT, (e) => render(e.payload)).then(() => send({ type: "ready" }));
}
