import type { CapturedProblem } from "../contract/generated";
import { stepper } from "../design/stepper";
import { formPanel } from "../dialogs";
import { button, footer, groupNote, input, primaryButton, row } from "../engine/controls";
import { product } from "../i18n";
import { crossing, paintPlacement } from "./placementBoard";
import { offset, placedProblem } from "./placementModel";
import "./calibration/text";
import "./placementText";
import "./placement.css";

/** A field stays blank until the user types or picks a crossing. Detected offsets
 *  are shown in the same order but take no input, including from the board. */
function axis(host: HTMLElement, key: string, name: string, known: number | null, max: number) {
  const field = input(known ?? "");
  field.dataset.key = key;
  field.inputMode = "numeric";
  field.required = known === null;
  field.disabled = known !== null;
  field.min = "0";
  field.max = String(max);
  const line = row(host, name, known === null ? `0–${max}` : product("placementFixed"), stepper(field));
  const hint = line.querySelector<HTMLElement>(".ds-row-sub")!;
  hint.id ||= `${key}-hint`;
  field.setAttribute("aria-describedby", `${hint.id} placement-count placement-error`);
  return {
    field,
    error(): string {
      const invalid = field.value !== "" && offset(known, field.value, max) === null;
      field.setAttribute("aria-invalid", String(invalid));
      return invalid ? product("captureRange", name, 0, max) : "";
    },
  };
}

export async function confirmPlacement(problem: CapturedProblem): Promise<CapturedProblem | null> {
  const { size, width, height, stones } = problem;
  const body = document.createElement("div");
  body.className = "placement";
  const layout = document.createElement("div");
  layout.className = "placement-layout";
  const board = document.createElement("canvas");
  board.dataset.key = "placement.board";
  board.className = "placement-board";
  board.style.aspectRatio = `${size.width} / ${size.height}`;
  board.style.maxWidth = `${Math.min(1, size.width / size.height) * 460}px`;
  const controls = document.createElement("div");
  const crop = document.createElement("canvas");
  crop.className = "placement-crop";
  crop.style.aspectRatio = `${width} / ${height}`;
  crop.style.width = `${Math.min(width * 22, 136 * width / height)}px`;
  crop.setAttribute("aria-hidden", "true");
  const summary = document.createElement("div");
  summary.className = "placement-summary";
  summary.textContent = product("calibSummary", width, height, stones.filter(s => s === 1).length, stones.filter(s => s === 2).length);
  const click = document.createElement("p");
  click.textContent = product("placementClick", size.width, size.height);
  board.setAttribute("aria-label", click.textContent);
  controls.append(crop, summary, click);
  const count = groupNote(controls, product("placementCount"));
  count.id = "placement-count";
  const left = axis(controls, "placement.x", product("placementLeft"), problem.x, size.width - width);
  const top = axis(controls, "placement.y", product("placementTop"), problem.y, size.height - height);
  const error = groupNote(controls, "");
  error.id = "placement-error";
  error.setAttribute("role", "alert");
  layout.append(board, controls);
  body.append(layout);

  let result: CapturedProblem | null = null;
  const primary = primaryButton(product("calibDone"), () => {
    result = placedProblem(problem, left.field.value, top.field.value);
    if (result) void dialog.close();
  });
  primary.dataset.key = "placement.confirm";
  const cancel = button(product("cancel"), () => void dialog.close());
  cancel.dataset.key = "placement.cancel";
  footer(body, { primary, cancel });

  function update() {
    const draft = placedProblem(problem, left.field.value, top.field.value);
    primary.disabled = draft === null;
    error.textContent = [left.error(), top.error()].filter(Boolean).join(" ");
    paintPlacement(board, draft ?? problem, false);
  }
  controls.addEventListener("input", update);
  board.addEventListener("mousedown", event => event.preventDefault());
  board.addEventListener("click", event => {
    const { x, y } = crossing(board, size, event);
    if (problem.x === null) left.field.value = String(x);
    if (problem.y === null) top.field.value = String(y);
    update();
  });
  const dialog = formPanel(product("placementTitle"), body);
  const observer = new ResizeObserver(() => {
    paintPlacement(crop, problem, true);
    update();
  });
  observer.observe(board);
  observer.observe(crop);
  update();
  await dialog.closed;
  observer.disconnect();
  return result;
}
