import "./barNotice.css";

/** A 提示条 above the bottom bar that goes by itself after `ms`: 整盘精析's notices and the notice of
 *  an empty record that followed its engine (engine/category.ts). */
export function barNotice(text: string, ms: number, kind: "warning" | "success"): void {
  const el = document.createElement("div"); el.className = `bar-notice ${kind}`; el.role = "status"; el.textContent = text;
  document.body.append(el); window.setTimeout(() => el.remove(), ms);
}
