// Preview and report share the same ordered, expandable rows. Only checkbox state is a draft.
import type { CommandResult, EngineProblem, JavaEngineRow, JavaEnginesPreview } from "./contract/generated";
import { button, footer, groupTitle, input, primaryButton, row, switchRow } from "./engine/controls";
import { registerViewHandler, run } from "./app";
import { dispatch } from "./contract/client";
import { fileLines, IMPORT_COPY_STOPPED } from "./javaImportCopy";
import { icon } from "./design/icons";
import { product, t } from "./i18n";
import { engineCopyProgress, engineCopyTotals, engineImportCounts } from "./javaEngineText";
import { formatBytes } from "./bytes";
import { tagged } from "./setup/card";

type Explain = (problem: EngineProblem) => string;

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

function entry(pane: HTMLElement, rows: JavaEngineRow[], e: JavaEngineRow, explain: Explain, check?: HTMLInputElement, start?: HTMLButtonElement) {
  const line = document.createElement("div");
  line.className = "ds-row java-selection-row";
  const name = e.name || e.summary || product("importEngines");
  const details = document.createElement("p");
  details.className = "java-selection-command";
  details.hidden = true;
  const command = document.createElement("code");
  command.textContent = e.command;
  const explanation = document.createTextNode("");
  details.append(command, explanation);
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
  const note = span("", "ds-row-sub");
  main.append(note);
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
  const update = (projected = e, copying = true) => {
    const add = check ? check.checked : !!e.added_id;
    const notes = [e.summary];
    const users = new Set(projected.files.flatMap(f => copying ? f.users : f.original_users));
    const shared = projected.files.length ? [...users] : e.shared_with;
    if (shared.length) notes.push(product("jei_shared", shared.map(i => i + 1).join(", ")));
    if (add && (copying ? projected : e).depends_on_java) notes.push(product("jei_dependency"));
    if (e.skip) notes.push(product(`jei_${e.skip}`));
    if (!check && add) notes.push(engineCopyTotals([e]));
    note.textContent = notes.filter(Boolean).join(" · ");
    const files = add ? projected.files.flatMap(f => fileLines(f, rows, copying, !check)) : [];
    const text = [...e.problems.map(explain), ...files].filter(Boolean).join("\n");
    explanation.data = text && e.command ? `\n${text}` : text;
    tagged(action, add ? "ready" : "neutral");
    action.textContent = product(check ? (add ? "jei_add" : "jei_skip") : (add ? "jei_added" : "jei_skipped"));
  };
  update();
  return update;
}

export function engineSelection(
  body: HTMLElement, preview: JavaEnginesPreview, folder: string, program: string | null,
  back: () => void, close: () => Promise<void>, explain: Explain, signal: AbortSignal,
  apply: (id: number, selected: number[], copyPlan: number | null) => Promise<CommandResult | null>,
  draft?: { selected: Set<number>; copy: boolean; expanded: Set<number>; scroll: number; notice: string },
): void {
  const pane = content(body);
  let leaving = false;
  const leave = () => {
    if (active === null) { back(); return; }
    leaving = true;
    stop();
  };
  const change = button(product("jei_change"), leave);
  change.dataset.key = "import-change";
  row(pane, product("importFolder"), folder, change);
  if (program) row(pane, product("importProgramFolder"), preview.program_dir_refused ? product("importProgramRefused", program) : program);
  const rows = preview.rows;
  const checks = rows.map(e => {
    const check = input("", "checkbox");
    check.disabled = !!e.skip;
    check.checked = !check.disabled && (!draft || (e.previous_index !== null && draft.selected.has(e.previous_index)));
    return check;
  });
  const selected = () => rows.filter((_, i) => checks[i].checked).map(e => e.index);
  const count = span("", "java-import-counts");
  count.setAttribute("role", "status");
  const eligible = checks.some(c => !c.disabled);
  const select = (all: boolean) => {
    checks.forEach(c => { c.checked = all && !c.disabled; });
    void refresh();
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
    const update = entry(pane, rows, e, explain, checks[i]);
    checks[i].onchange = () => void refresh();
    if (draft && e.previous_index !== null && draft.expanded.has(e.previous_index)) {
      pane.querySelector<HTMLButtonElement>(`[data-key="import-name-${e.index}"]`)!.click();
    }
    return update;
  });
  const copy = switchRow(pane, product("importCopyEngines"), product("importCopying"), draft?.copy ?? true);
  copy.input.dataset.key = "import-copy-engines";
  const note = span("", "java-selection-empty");
  const error = span("", "java-import-error");
  const retry = button(product("importPreview"), () => reload(""));
  retry.dataset.key = "import-refresh";
  const prompt = span("", "java-selection-prompt");
  prompt.setAttribute("role", "status");
  pane.append(note, error, retry);
  let plan: Extract<CommandResult, { type: "JavaEnginesPlan" }> | null = null;
  let revision = 0;
  let checking = false;
  let active: number | null = null;
  let notice = draft?.notice ?? "";

  const render = () => {
    const n = selected().length;
    const bytes = plan?.bytes ?? null;
    const copying = copy.input.checked && bytes !== null;
    const shown = plan?.rows ?? rows;
    updates.forEach((update, i) => update(shown[i], copying));
    count.textContent = engineImportCounts(rows, n);
    copy.row.hidden = !n || (!checking && bytes === null && !plan?.error);
    copy.row.querySelector(".ds-row-sub")!.textContent = checking ? product("jei_checking")
      : copying ? product(bytes ? "importCopyEnginesSub" : "importCopyEnginesCopied", formatBytes(bytes)) : product("jei_references");
    error.textContent = plan?.error ? product("importCopyError", plan.error) : "";
    retry.hidden = !error.textContent;
    const retained = shown.some((e, i) => checks[i].checked && ((copying ? e : rows[i]).depends_on_java
      || e.files.some(f => !copying || !f.destination)));
    note.textContent = !checking && retained && (copying || copy.row.hidden) ? product("jei_references") : "";
    prompt.textContent = !n && eligible ? product("jei_choose") : checking ? product("jei_checking")
      : notice || (copying ? product("jei_space", formatBytes(bytes)) : "");
    submit.disabled = !n || checking || (!!plan?.error && copy.input.checked);
    submit.textContent = product("jei_apply", n);
  };
  const refresh = async () => {
    const request = ++revision;
    const indices = selected();
    if (request > 1 && !checking) notice = "";
    plan = null;
    checking = indices.length > 0;
    render();
    if (!checking) return;
    const result = await run({ type: "PlanJavaEngines", preview: preview.id, selected: indices });
    if (request !== revision || !pane.isConnected) return;
    checking = false;
    if (result?.type === "JavaEnginesPlan") plan = result;
    else { submit.disabled = true; retry.hidden = false; prompt.textContent = product("importStale"); return; }
    render();
  };
  const reload = async (message: string) => {
    const request = ++revision;
    pane.inert = true;
    submit.disabled = true;
    const result = await run({ type: "PreviewJavaEngines", config_dir: folder, program_dir: program, previous: preview.id });
    if (request !== revision || !pane.isConnected) return;
    pane.inert = false;
    if (result?.type !== "JavaEnginesPreview") {
      prompt.textContent = product("importStale");
      retry.hidden = false;
      retry.focus();
      return;
    }
    const expanded = new Set(rows.filter(e => pane.querySelector(`[data-key="import-name-${e.index}"][aria-expanded=true]`)).map(e => e.index));
    engineSelection(body, result.preview, folder, program, back, close, explain, signal, apply,
      { selected: new Set(selected()), copy: copy.input.checked, expanded, scroll: pane.scrollTop, notice: message });
  };
  copy.input.onchange = () => { notice = ""; render(); };
  const stop = () => {
    if (active === null || submit.disabled) return;
    submit.disabled = true;
    submit.textContent = product("importCopyStopping");
    void dispatch({ type: "CancelJavaEngineCopy", plan: active }, null);
  };
  const previous = button(product("importBack"), leave);
  previous.dataset.key = "import-back";
  const submit = primaryButton("", async () => {
    if (body.inert || submit.disabled) return;
    if (active !== null) { stop(); return; }
    const token = copy.input.checked && plan?.bytes != null ? plan.plan : null;
    active = token;
    const held = [tools, copy.row, retry, ...pane.querySelectorAll<HTMLElement>(".java-selection-row")];
    held.forEach(el => { el.inert = true; });
    body.inert = token === null;
    if (token !== null) {
      submit.textContent = product("jei_stop");
      submit.dataset.key = "import-copy-stop";
      prompt.textContent = product("importCopying");
      signal.addEventListener("abort", stop, { once: true });
    }
    const end = registerViewHandler(view => {
      if (token === null) return;
      const text = engineCopyProgress(token, view.java_import.copy);
      if (text) prompt.textContent = text;
    });
    const result = await apply(preview.id, selected(), token);
    end();
    signal.removeEventListener("abort", stop);
    body.inert = false;
    if (!pane.isConnected) return;
    active = null;
    submit.dataset.key = "import-apply";
    held.forEach(el => { el.inert = false; });
    if (leaving) { back(); return; }
    if (result?.type === "Refused" && result.message_key === "product.jei_reopen") {
      held.forEach(el => { el.inert = true; });
      submit.disabled = true;
      submit.textContent = product("jei_apply", selected().length);
      prompt.textContent = product("jei_reopen");
      previous.focus();
      return;
    }
    if (result?.type === "Refused" && result.message_key === IMPORT_COPY_STOPPED) {
      await refresh();
      notice = product("importCopyStopped");
      render();
    } else {
      await reload(result?.type === "Refused" ? product("jei_refresh") : "");
    }
    if (submit.isConnected && !submit.disabled) submit.focus();
  });
  submit.dataset.key = "import-apply";
  footer(body, { start: [previous, count, prompt], primary: submit, cancel: button(product("cancel"), close) });
  change.focus();
  if (draft) pane.scrollTop = draft.scroll;
  void refresh().then(() => {
    if (draft && submit.isConnected && !submit.disabled && document.activeElement === change) submit.focus();
  });
}

export function engineResults(body: HTMLElement, rows: JavaEngineRow[], close: () => Promise<void>, explain: Explain,
  launch: (id: string) => void, settings: () => void, resources: () => void, logs: () => void): void {
  const pane = content(body);
  groupTitle(pane, product("importDone"), engineImportCounts(rows));
  const added = rows.filter(e => e.added_id);
  const dependencies = added.filter(e => e.depends_on_java).map(e => e.name || e.index + 1);
  pane.append(span(engineCopyTotals(added), "java-selection-empty"));
  if (dependencies.length) pane.append(span(product("jei_depends", dependencies.join(", ")), "java-selection-empty"));
  if (dependencies.length || added.some(e => e.files.some(f => !f.destination))) {
    pane.append(span(product("jei_references"), "java-selection-empty"));
  }
  for (const e of rows) {
    const id = e.added_id;
    const start = id ? button(product("jei_start"), () => launch(id)) : undefined;
    if (start) {
      start.dataset.key = `import-start-${e.index}`;
      start.setAttribute("aria-label", `${start.textContent} · ${e.name || e.index + 1}`);
    }
    entry(pane, rows, e, explain, undefined, start);
  }
  const done = button(product("close"), close);
  done.dataset.key = "import-close";
  const actions = [button(t("Menu.engineSettings"), settings), button(product("jei_resources"), resources), button(product("jei_reportLog"), logs)];
  actions.forEach((b, i) => { b.dataset.key = ["import-settings", "import-resources", "import-log"][i]; });
  footer(body, { start: actions, cancel: done });
  done.focus();
}
