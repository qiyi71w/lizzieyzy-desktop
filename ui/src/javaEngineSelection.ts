// Preview and report share the same ordered, expandable rows. Only checkbox state is a draft.
import type { EngineProblem, JavaEngineRow, JavaEnginesPreview } from "./contract/generated";
import { button, footer, groupTitle, input, primaryButton, row } from "./engine/controls";
import { icon } from "./design/icons";
import { product, t } from "./i18n";
import { engineImportCounts } from "./javaEngineText";
import { tagged } from "./setup/card";

type Explain = (problem: EngineProblem) => string;

/** The guide supplies its own Back, primary action and Skip controls. */
export interface ImportAction {
  label: string;
  enabled: boolean;
  status?: HTMLElement[];
  perform(): Promise<void>;
}
export type ImportNavigation = { close(): Promise<void> } | { guide(action: ImportAction | null): void };

function span(text: string, className = ""): HTMLSpanElement {
  const el = document.createElement("span");
  el.className = className;
  el.textContent = text;
  return el;
}

function content(body: HTMLElement): HTMLElement {
  const pane = document.createElement("div");
  pane.className = "java-selection";
  body.replaceChildren(pane);
  body.scrollTop = 0;
  return pane;
}

function entry(pane: HTMLElement, e: JavaEngineRow, explain: Explain, check?: HTMLInputElement, start?: HTMLButtonElement) {
  const line = document.createElement("div");
  line.className = "ds-row java-selection-row";
  const name = e.name || e.summary || product("importEngines");
  const details = document.createElement("p");
  details.className = "java-selection-command";
  details.hidden = true;
  details.textContent = [e.command, ...e.problems.map(explain)].filter(Boolean).join("\n");
  const title = button(name, () => {
    details.hidden = !details.hidden;
    title.setAttribute("aria-expanded", String(!details.hidden));
  });
  title.className = "java-selection-name";
  title.dataset.key = `import-name-${e.index}`;
  title.setAttribute("aria-expanded", "false");
  title.prepend(icon("chevron-right"));
  const main = span("", "ds-row-text");
  main.append(title);
  const notes = [e.summary];
  if (e.shared_with.length) notes.push(product("jei_shared", e.shared_with.map(i => i + 1).join(", ")));
  if (e.depends_on_java && (check || e.added_id)) notes.push(product("jei_dependency"));
  if (e.skip) notes.push(product(`jei_${e.skip}`));
  main.append(span(notes.filter(Boolean).join(" · "), "ds-row-sub"));
  const action = span("");
  if (check) {
    check.setAttribute("aria-label", name);
    check.dataset.key = `import-check-${e.index}`;
    line.append(check);
  }
  line.append(span(String(e.index + 1), "java-selection-index"), main, action);
  if (start) line.append(start);
  line.append(details);
  pane.append(line);
  const update = () => {
    const add = check ? check.checked : !!e.added_id;
    tagged(action, add ? "ready" : "neutral");
    action.textContent = product(check ? (add ? "jei_add" : "jei_skip") : (add ? "jei_added" : "jei_skipped"));
  };
  update();
  return update;
}

export function engineSelection(
  body: HTMLElement, preview: JavaEnginesPreview, folder: string, program: string | null,
  back: () => void, nav: ImportNavigation, explain: Explain, apply: (selected: number[]) => Promise<void>,
): void {
  const pane = content(body);
  const change = button(product("jei_change"), back);
  change.dataset.key = "import-change";
  row(pane, product("importFolder"), folder, change);
  if (program) row(pane, product("importProgramFolder"), preview.program_dir_refused ? product("importProgramRefused", program) : program);
  const rows = preview.rows;
  const checks = rows.map(e => {
    const check = input("", "checkbox");
    check.disabled = !!e.skip;
    check.checked = !check.disabled;
    return check;
  });
  const selected = () => rows.filter((_, i) => checks[i].checked).map(e => e.index);
  const count = span("", "java-import-counts");
  count.setAttribute("role", "status");
  const perform = async () => {
    if (body.inert || submit?.disabled) return;
    await apply(selected());
    if (submit?.isConnected) submit.focus();
  };
  const submit = "close" in nav ? primaryButton("", perform) : null;
  const eligible = checks.some(c => !c.disabled);
  const select = (all: boolean) => {
    checks.forEach(c => { c.checked = all && !c.disabled; });
    updates.forEach(update => update());
    refresh();
  };
  const tools = document.createElement("div");
  tools.className = "engine-actions java-selection-tools";
  const all = button(product("jei_all"), () => select(true), eligible);
  const none = button(product("jei_none"), () => select(false), eligible);
  all.dataset.key = "import-all";
  none.dataset.key = "import-none";
  tools.append(span(product("importEngines")), all, none);
  if (rows.length) pane.append(tools);
  else pane.append(span(product("jei_empty"), "java-selection-empty"));
  const updates = rows.map((e, i) => {
    const update = entry(pane, e, explain, checks[i]);
    checks[i].onchange = () => { update(); refresh(); };
    return update;
  });
  if (rows.length) pane.append(span(product("jei_references"), "java-selection-empty"));
  const prompt = span("", "java-selection-prompt");
  const refresh = () => {
    const n = checks.filter(c => c.checked).length;
    count.textContent = engineImportCounts(rows, n);
    prompt.textContent = !n && eligible ? product("jei_choose") : "";
    const label = product("jei_apply", n);
    if (submit) {
      submit.disabled = !n;
      submit.textContent = label;
    } else if ("guide" in nav) nav.guide({ label, enabled: !!n, status: [count, prompt], perform });
  };
  refresh();
  if (submit && "close" in nav) {
    submit.dataset.key = "import-apply";
    const previous = button(product("importBack"), back);
    previous.dataset.key = "import-back";
    footer(body, { start: [previous, count, prompt], primary: submit, cancel: button(product("cancel"), nav.close) });
  }
  change.focus();
}

export function engineResults(body: HTMLElement, rows: JavaEngineRow[], nav: ImportNavigation, explain: Explain,
  launch: (id: string) => void, settings: () => void, resources: () => void, logs: () => void): void {
  const pane = content(body);
  groupTitle(pane, product("importDone"), engineImportCounts(rows));
  pane.append(span(product("jei_references"), "java-selection-empty"));
  for (const e of rows) {
    const id = e.added_id;
    const start = id ? button(product("jei_start"), () => launch(id)) : undefined;
    if (start) {
      start.dataset.key = `import-start-${e.index}`;
      start.setAttribute("aria-label", `${start.textContent} · ${e.name || e.index + 1}`);
    }
    entry(pane, e, explain, undefined, start);
  }
  const actions = [button(t("Menu.engineSettings"), settings), button(product("jei_resources"), resources), button(product("jei_reportLog"), logs)];
  actions.forEach((b, i) => { b.dataset.key = ["import-settings", "import-resources", "import-log"][i]; });
  if ("guide" in nav) {
    const tools = document.createElement("div");
    tools.className = "engine-actions java-selection-tools";
    tools.append(...actions);
    pane.prepend(tools);
    nav.guide(null);
  } else {
    const done = button(product("close"), nav.close);
    done.dataset.key = "import-close";
    footer(body, { start: actions, cancel: done });
    done.focus();
  }
}
