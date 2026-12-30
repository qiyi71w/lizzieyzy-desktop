// The seam between the guide (guide.ts) and its pages, and the parts the pages share: the page's
// head and choices that are a sentence each.
import type { ImportTarget, OnboardingSource, OnboardingStep, WorkbenchView } from "../contract/generated";
import { product } from "../i18n";
import type { EngineSettingsPage } from "../setup/dialog";

/** What a page knows of the guide it is in. */
export interface GuideContext {
  /** Opened again from 设置 > 初始化设置 (no 开始, no 导入设置, nothing ticked, no progress kept). */
  reopen: boolean;
  importChoice(): OnboardingSource | null;
  setImportChoice(source: OnboardingSource): void;
  /** Whether the full import brought startup rules; unknown for old resumed guides. */
  importedRules(): boolean | null;
  importedTo(target: ImportTarget): boolean;
  /** The pages after 导入设置 are built again from the imported settings. */
  markImported(): void;
  /** The page's main button changed its text or whether it can be pressed. */
  refresh(): void;
  /** Opens 引擎设置 at `page` above the guide; resolves once it is closed again. */
  openEngineSettings(page?: EngineSettingsPage): Promise<void>;
  /** Opens 综合设置 at 下载源 above the guide; resolves once it is closed again. */
  openDownloadSource(): Promise<void>;
}

/** One page of the guide. */
export interface Step {
  element: HTMLElement;
  /** The main button's text and whether it can be pressed now. */
  primary(): { label: string; enabled: boolean; status?: HTMLElement[]; stop?: () => void };
  /** The main button: saves the page; resolves whether the guide goes on to the next page. */
  commit(): Promise<boolean>;
  /** Runs for every published view while the page is built. */
  update?(view: WorkbenchView): void;
  /** The page is shown (again). */
  shown?(): void;
  dispose?(): void;
}

export type StepFactory = (ctx: GuideContext) => Step;

/** The guide's pages in their order. */
export const STEP_ORDER: readonly OnboardingStep[] = ["Welcome", "Import", "Engine", "Rules", "Interface", "Board", "Graph", "Analysis", "Done"];

export function el<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text?: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

/** The page's title with its `extra` control at the end, and the lead under it. */
export function pageHead(host: HTMLElement, title: string, lead = "", ...extra: HTMLElement[]): HTMLElement {
  const head = el("div", "ob-head");
  head.append(el("h2", "", title), ...extra);
  host.append(head);
  const p = el("p", "ob-lead", lead);
  p.hidden = !lead;
  host.append(p);
  return p;
}

/** The 已导入 tag of a setting the import took over (accent-soft, as the mockups draw it). */
export function importedTag(): HTMLSpanElement {
  return el("span", "setup-tag ob-imported", product("obImported"));
}

/** A cached page can have both an unsaved choice and an updated saved one. Hide
 *  the badge while the draft differs; after a save the core owns its provenance. */
export function trackImportedChoice(group: HTMLElement, badge: HTMLElement, current: () => boolean): () => void {
  const host = badge.parentElement!;
  const next = badge.nextSibling;
  const update = () => {
    if (!current()) badge.remove();
    else if (!badge.parentNode) host.insertBefore(badge, next);
  };
  group.addEventListener("change", update);
  return update;
}

let reasons = 0;

/** A field refused on the main button (DESIGN.md Dialogs, 校验不通过): the returned function marks
 *  `field` red and writes `reason` as a line under its row's name, announced and tied to the field
 *  (aria-invalid, aria-errormessage, aria-describedby); null clears both, as does the field's next
 *  edit. `field` must already be in its row. */
export function fieldReason(field: HTMLInputElement): (reason: string | null) => void {
  const line = el("span", "ob-field-error");
  line.id = `ob-field-error-${++reasons}`;
  line.setAttribute("role", "alert");
  line.hidden = true;
  field.closest(".ds-row")!.querySelector(".ds-row-text")!.append(line);
  const described = field.getAttribute("aria-describedby");
  const show = (reason: string | null) => {
    field.classList.toggle("invalid", !!reason);
    line.textContent = reason ?? "";
    line.hidden = !reason;
    if (reason) {
      field.setAttribute("aria-invalid", "true");
      field.setAttribute("aria-errormessage", line.id);
      field.setAttribute("aria-describedby", [described, line.id].filter(Boolean).join(" "));
      return;
    }
    field.removeAttribute("aria-invalid");
    field.removeAttribute("aria-errormessage");
    if (described) field.setAttribute("aria-describedby", described);
    else field.removeAttribute("aria-describedby");
  };
  field.addEventListener("input", () => show(null));
  return show;
}

/** Puts the focus on a refused field with its whole row (name and reason) in view. */
export function focusRefused(field: HTMLInputElement): void {
  field.focus({ preventScroll: true });
  field.closest(".ds-row")!.scrollIntoView({ block: "nearest" });
}

/** One choice of a list whose choices are a sentence each: a radio named `name` before its title
 *  and description, `controls` at the row's end. */
export interface Choice {
  row: HTMLLabelElement;
  radio: HTMLInputElement;
  sub: HTMLSpanElement;
  controls: HTMLSpanElement;
}
export function choiceList(host: HTMLElement, label: string, name: string, items: { key: string; title: string; sub: string; controls?: HTMLElement[] }[]): Choice[] {
  const list = el("div", "ob-choices");
  list.setAttribute("role", "radiogroup");
  list.setAttribute("aria-label", label);
  const out = items.map(({ key, title, sub, controls = [] }) => {
    const row = el("label", "ds-row ob-choice");
    const radio = el("input");
    radio.type = "radio";
    radio.name = name;
    radio.value = key;
    radio.dataset.key = `guide.${name}.${key}`;
    const text = el("span", "ds-row-text");
    const titleEl = el("span", "ds-row-title", title);
    const subEl = el("span", "ds-row-sub", sub);
    text.append(titleEl, subEl);
    const end = el("span", "ds-row-control");
    end.append(...controls);
    end.hidden = controls.length === 0;
    row.append(radio, text, end);
    list.append(row);
    return { row, radio, sub: subEl, controls: end };
  });
  host.append(list);
  return out;
}
