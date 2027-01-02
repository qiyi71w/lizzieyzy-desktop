// Preview and report share ordered, expandable rows. Checking and choosing an action are independent.
import type { CommandResult, EngineProblem, JavaEngineChoice, JavaEngineConflict, JavaEngineRow, JavaEnginesPreview } from "./contract/generated";
import type { JavaCredentialConsent, JavaCredentialResult } from "./contract/generated";
import { credentialChoice, type RenewedConsent } from "./javaCredential";
import { credentialName } from "./javaEngineText";
import { ask } from "./dialogs";
import { fileList, programFolder, rootRepair, type DrawFiles, type Repair } from "./javaEngineRepair";
import { configChoices } from "./javaConfigChoices";
import { categoryName } from "./engine/category";
import { button, footer, input, primaryButton, row, switchRow } from "./engine/controls";
import { registerViewHandler, run, state } from "./app";
import { dispatch } from "./contract/client";
import { failureText } from "./javaImport";
import { copyErrorText, IMPORT_COPY_STOPPED } from "./javaImportCopy";
import { icon } from "./design/icons";
import { product, t } from "./i18n";
import { engineCopyProgress, engineCopyTotals, engineImportCounts } from "./javaEngineText";
import { formatBytes } from "./bytes";
import { tagged } from "./setup/card";
import { folderChanging } from "./setup/dialog";
import "./setup/setupText";

type Explain = (problem: EngineProblem) => string;

/** The guide supplies its own Back, primary action and Skip controls. */
export interface ImportAction {
  label: string;
  enabled: boolean;
  status?: HTMLElement[];
  stop?: () => void;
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

/** The entries' own group, apart from the rows before and after it. */
function entryList(pane: HTMLElement): HTMLElement {
  const list = document.createElement("div");
  list.className = "java-selection-list";
  pane.append(list);
  return list;
}

function targetLabel(c: JavaEngineConflict): string {
  return product(c.target_id === null ? "jei_batch" : "jei_local", c.position, c.name || c.command);
}

function categoryEffect(e: JavaEngineRow, c: JavaEngineConflict): string {
  return e.category === c.category ? "" : product("jei_retain", categoryName(e.category), categoryName(c.category));
}

function komiText(e: JavaEngineRow | JavaEngineConflict): string {
  return e.komi === "followRules" ? product("engineKomiFollow") : String(e.komi.fixed);
}

function commandText(command: string): HTMLElement {
  const el = document.createElement("div");
  el.className = "java-selection-command";
  const code = document.createElement("code");
  code.textContent = command;
  el.append(span(product("jei_Command"), "java-comparison-note"), code);
  return el;
}

/** What differs, a setting a line: its name, the incoming value, the value of the entry `c`. */
function comparisonTable(e: JavaEngineRow, c: JavaEngineConflict): HTMLTableElement | null {
  const table = document.createElement("table");
  table.className = "java-comparison-values";
  const line = (name: string, source: string, target: string) => {
    const tr = table.insertRow();
    const th = document.createElement("th");
    th.scope = "row";
    th.textContent = name;
    tr.append(th);
    tr.insertCell().textContent = source;
    tr.insertCell().textContent = target;
  };
  if (c.source_category !== c.category) line(product("jei_Category"), categoryName(c.source_category), categoryName(c.category));
  if (c.differences.includes("Board")) line(product("jei_Board"), e.board.join("×"), c.board.join("×"));
  if (c.differences.includes("Komi")) line(product("jei_Komi"), komiText(e), komiText(c));
  for (const [field, source, target] of c.values) {
    const value = (text: string) => {
      if (!text) return product("jei_unset");
      if (field === "Preload") return product(text === "true" ? "jei_on" : "jei_off");
      if (field === "Category") return product(text === "true" ? "jei_automatic" : "jei_manual");
      if (field === "Connection" && text.startsWith("SSH ")) {
        const [host, auth] = text.split("\n");
        return `${host} · ${product(auth === "key" ? "jei_key" : "jei_password")}`;
      }
      return text;
    };
    line(product(field === "Command" ? "jei_cwd" : `jei_${field}`), value(source), value(target));
  }
  if (!table.rows.length) return null;
  const head = table.createTHead().insertRow();
  for (const title of ["", product("jei_source"), product("jei_compared")]) {
    const th = document.createElement(title ? "th" : "td");
    th.textContent = title;
    head.append(th);
  }
  return table;
}

/** What to do with a possible duplicate: replace that entry, or (undefined) keep both. Null: the
 *  entry chosen before a repair can no longer be replaced, so the user has to choose again. */
type Target = JavaEngineConflict | null | undefined;

function compare(details: HTMLElement, e: JavaEngineRow, choose?: (target?: JavaEngineConflict) => void, initial?: Target) {
  const block = (...parts: HTMLElement[]) => {
    const el = document.createElement("div");
    el.className = "java-comparison-entry";
    el.append(...parts);
    details.append(el);
    return el;
  };
  const radio = (text: string, c?: JavaEngineConflict) => {
    const label = document.createElement("label");
    const control = input("", "radio");
    control.name = `import-action-${e.index}`;
    control.checked = c === initial;
    if (c) control.setAttribute("aria-label", `${targetLabel(c)} · ${text}`);
    control.disabled = !!c?.occupied;
    control.dataset.key = c ? `import-replace-${e.index}-${c.position}` : `import-keep-${e.index}`;
    control.onchange = () => choose?.(c);
    label.append(control, span(text));
    return label;
  };
  const source = e.conflicts[0];
  const label = product("jei_batch", e.index + 1, source.source_name || e.name || e.summary);
  if (choose) {
    details.setAttribute("role", "radiogroup");
    details.setAttribute("aria-label", label);
  }
  block(choose ? radio(product("jei_both", e.append_name || e.summary)) : span(label, "java-comparison-name"),
    span(`${categoryName(source.source_category)} · ${e.board.join("×")} · ${product("jei_Komi")}: ${komiText(e)}`, "java-comparison-note"));
  for (const c of e.conflicts) {
    const table = comparisonTable(e, c);
    // Only what the command and the table below do not show themselves.
    const shown = new Set([...table?.tBodies[0].rows ?? []].map(r => r.cells[0].textContent));
    if (c.command !== e.command) shown.add(product("jei_Command"));
    const differences = c.differences.map(field => product(`jei_${field}`)).filter(name => !shown.has(name));
    // The choice stands before its evidence, so the choices read as one list.
    const other = block(span(targetLabel(c), "java-comparison-name"));
    if (choose && c.target_id !== null) {
      other.append(radio(product("jei_swap", c.replacement_name || e.summary), c));
      if (c.occupied) other.append(span(product("jei_busy"), "java-comparison-note"));
      else if (e.category !== c.category) other.append(span(categoryEffect(e, c), "java-comparison-note"));
    }
    const facts = [c.previous_import ? product("jei_previous") : "",
      differences.length ? product("jei_diff", differences.join(", ")) : c.differences.length ? "" : product("jei_same")].filter(Boolean);
    if (facts.length) other.append(span(facts.join(" · "), "java-comparison-note"));
    if (c.command !== e.command) other.append(commandText(c.command));
    if (table) other.append(table);
  }
}

/** Password outcomes the user still has to do something about. */
const PASSWORD_TODO: Partial<Record<JavaCredentialResult, true>> = { SessionOnly: true, SessionUnverified: true, Missing: true, Unavailable: true };

function entry(list: HTMLElement, rows: JavaEngineRow[], e: JavaEngineRow, explain: Explain, check?: HTMLInputElement, start?: HTMLButtonElement,
  changed?: () => void, initial?: Target, preview?: number, repair?: Repair) {
  const line = document.createElement("div");
  line.className = "ds-row java-selection-row";
  const name = e.name || e.summary || product("importEngines");
  const details = document.createElement("div");
  details.className = "java-selection-details";
  details.hidden = true;
  if (e.command) details.append(commandText(e.command));
  // A missing file is said by its own row below, where it can be repaired.
  const listed = repair && e.references.length > 0;
  const problems = e.problems.filter(p => !(listed && "path" in p && p.path));
  if (problems.length) details.append(span(problems.map(explain).join("\n"), "java-selection-alert"));
  const files = document.createElement("div");
  files.className = "java-selection-files";
  details.append(files);
  // Built when the row is first opened; until then only what it would show is kept.
  let drawFiles: DrawFiles | undefined;
  let shownFiles: Parameters<DrawFiles> = [[], true];
  const title = button(name, () => {
    details.hidden = !details.hidden;
    if (!drawFiles) {
      drawFiles = fileList(files, e, rows, repair);
      drawFiles(...shownFiles);
    }
    title.setAttribute("aria-expanded", String(!details.hidden));
    passwordHint.hidden = !details.hidden;
  });
  title.className = "java-selection-name";
  title.dataset.key = `import-name-${e.index}`;
  title.setAttribute("aria-expanded", "false");
  const main = span("", "ds-row-text");
  main.append(title);
  const note = span("", "ds-row-sub");
  const alert = span("", "ds-row-sub java-selection-alert");
  main.append(note, alert);
  const passwordHint = span("", "ds-row-sub");
  const action = span("");
  let target = initial;
  const decision = span("", "ds-row-sub");
  if (e.conflicts.length) {
    main.append(decision);
    const comparison = document.createElement("div");
    comparison.className = "java-comparison";
    details.append(comparison);
    compare(comparison, e, check ? c => { target = c; changed?.(); } : undefined, initial);
  }
  if (check) {
    check.setAttribute("aria-label", name);
    check.dataset.key = `import-check-${e.index}`;
    line.append(check);
  }
  const grants = e.credentials.flatMap(view => {
    if (!view.available || preview === undefined || check?.disabled || !changed) return [];
    return [credentialChoice(details, preview, e, view, rows,
      () => check?.checked && target !== null ? { index: e.index, replace_id: target?.target_id ?? null } : null, changed)];
  });
  if (grants.length) main.append(passwordHint);
  line.append(span(String(e.index + 1), "java-selection-index"), main, action);
  if (start) line.append(start);
  // The name is the control; the rest of its line and the chevron at the end press it too.
  const chevron = span("", "java-selection-chevron");
  chevron.append(icon("chevron-down"));
  for (const part of [main, action, chevron]) {
    part.addEventListener("click", event => { if (!title.contains(event.target as Node)) title.click(); });
  }
  line.append(chevron, details);
  list.append(line);
  const update = (projected = e, copying = true) => {
    const chosen = check ? check.checked : !!(e.added_id || e.replaced_id);
    const notes = [e.summary];
    // What the user has to settle stands apart; a skipped entry of the report asks for nothing.
    const alerts: string[] = [];
    const todo = check || chosen ? alerts : notes;
    if (grants.length) {
      grants.forEach(g => g.update());
      passwordHint.textContent = grants.map(g => g.summary()).join(" · ");
    }
    for (const view of e.credentials) {
      if (view.result) (PASSWORD_TODO[view.result] ? alerts : notes).push(product(`jei_${view.result}`, credentialName(view)));
      else if (!view.available && check && !check.disabled) notes.push(product("jei_noSource", credentialName(view)));
    }
    const users = new Set(projected.files.flatMap(f => copying ? f.users : f.original_users));
    const shared = projected.files.length ? [...users] : e.shared_with;
    if (shared.length) notes.push(product("jei_shared", shared.map(i => i + 1).join(", ")));
    // The preview asks about configs once, below the list; the report says what became of them.
    if (!check && chosen && copying) {
      for (const { config } of projected.files) {
        const selected = config?.versions.find(v => v.choice === config.selected);
        if (selected) notes.push(product(`jeiConfig${selected.change}`));
      }
    }
    if (chosen && (copying ? projected : e).depends_on_java) notes.push(product("jei_dependency"));
    if (e.skip === "Conflict") {
      (check && !chosen ? alerts : notes).push(product(e.conflicts.some(c => !c.differences.length) ? "jei_same" : "jei_Conflict"));
    } else if (e.can_keep_missing) todo.push(product("jei_pending"));
    else if (e.skip) (e.skip === "Repair" ? todo : notes).push(product(`jei_${e.skip}`));
    if (check && chosen && target === null) alerts.push(product("jei_targetGone"));
    if (!check && chosen && (e.copied_bytes || e.reused_files)) notes.push(engineCopyTotals([e]));
    note.textContent = notes.filter(Boolean).join(" · ");
    alert.textContent = [...new Set(alerts)].join(" · ");
    shownFiles = [chosen ? projected.files : [], copying];
    drawFiles?.(...shownFiles);
    tagged(action, !chosen ? "neutral" : e.can_keep_missing || target === null ? "missing" : "ready");
    if (check) {
      action.textContent = product(!chosen ? "jei_skip" : target ? "jei_replacing" : target === null ? "jei_undecided" : "jei_add");
      if (e.conflicts.length) {
        decision.textContent = !chosen || target === null ? ""
          : target ? targetLabel(target) : product("jei_both", e.append_name || e.summary);
      }
    } else {
      action.textContent = product(!chosen ? "jei_skipped" : e.replaced_id ? "jei_replaced" : "jei_added");
      const previous = e.conflicts.find(c => c.target_id !== null && c.target_id === e.replaced_id);
      if (previous) decision.textContent = `${targetLabel(previous)} · ${categoryName(e.category)}`;
    }
  };
  update();
  return { update, target: () => target, grants };
}

export function engineSelection(
  body: HTMLElement, preview: JavaEnginesPreview, folder: string, program: string | null,
  back: (program: string | null) => void, nav: ImportNavigation, explain: Explain, signal: AbortSignal,
  apply: (id: number, selected: JavaEngineChoice[], confirmed: boolean, plan: number, copyFiles: boolean, credentials: JavaCredentialConsent[]) => Promise<CommandResult | null>,
  draft?: { selected: Set<number>; targets: Map<number, string>; copy: boolean; expanded: Set<number>; scroll: number; notice: string; focus?: string;
    approvals: Map<string, RenewedConsent>; configs: Map<string, number>; keepFocus: boolean },
): void {
  const pane = content(body);
  let leaving = false;
  const leave = () => {
    if (active === null) { clearGrants(); back(program); return; }
    leaving = true;
    stop();
  };
  const change = button(product("jei_change"), leave);
  change.dataset.key = "import-change";
  row(pane, product("importFolder"), folder, change);
  const rows = preview.rows;
  const local = rows.some(e => e.references.length);
  const repair: Repair = (edit, focus) => { if (pane.isConnected && !pane.inert && !signal.aborted && active === null) void reload("", { edit, focus }); };
  const programRow = local || program ? programFolder(pane, program, preview.program_dir_refused, repair) : null;
  const checks = rows.map(e => {
    const check = input("", "checkbox");
    check.disabled = !!e.skip && e.skip !== "Conflict" && !e.can_keep_missing;
    check.checked = !check.disabled && (draft ? (e.previous_index !== null && draft.selected.has(e.previous_index)) : !e.skip);
    return check;
  });
  const selected = (): JavaEngineChoice[] => rows.flatMap((e, i) => checks[i].checked
    ? [{ index: e.index, replace_id: entries[i].target()?.target_id ?? null }] : []);
  const count = span("", "java-import-counts");
  count.setAttribute("role", "status");
  const eligible = checks.some(c => !c.disabled);
  const select = (all: boolean) => {
    checks.forEach((c, i) => { if (!all || !rows[i].skip) c.checked = all; });
    refresh();
  };
  const tools = document.createElement("div");
  tools.className = "engine-actions java-selection-tools";
  const all = button(product("jei_all"), () => select(true), rows.some(e => !e.skip));
  const none = button(product("jei_none"), () => select(false), eligible);
  all.dataset.key = "import-all";
  none.dataset.key = "import-none";
  tools.append(span(product("importEngines")), all, none);
  if (rows.length) pane.append(tools);
  else pane.append(span(product("jei_empty"), "java-selection-empty"));
  const move = local ? rootRepair(tools, repair) : null;
  const list = entryList(pane);
  const entries = rows.map((e, i) => {
    const previous = e.previous_index === null ? undefined : draft?.targets.get(e.previous_index);
    let target: Target = previous ? e.conflicts.find(c => c.target_id === previous && !c.occupied) : undefined;
    if (previous && !target) {
      // A repaired row stays checked, but losing its target is not a decision to add it.
      if (!draft?.focus) checks[i].checked = false;
      else if (e.conflicts.length) target = null;
    }
    const update = entry(list, rows, e, explain, checks[i], undefined, () => render(), target, preview.id, repair);
    checks[i].onchange = () => void refresh();
    if ((target === null && checks[i].checked) || (e.previous_index !== null && draft?.expanded.has(e.previous_index))) {
      pane.querySelector<HTMLButtonElement>(`[data-key="import-name-${e.index}"]`)!.click();
    }
    return { ...update, wanted: () => { const chosen = update.target(); return chosen === null ? previous : chosen?.target_id; } };
  });
  const undecided = () => entries.some((entry, i) => checks[i].checked && entry.target() === null);
  const credentials = entries.flatMap(entry => entry.grants);
  if (draft?.approvals.size) for (const grant of credentials) {
    const saved = draft.approvals.get(grant.key);
    if (saved) grant.restore(saved);
  }
  const clearGrants = () => {
    signal.removeEventListener("abort", clearGrants);
    credentials.forEach(g => g.reset());
  };
  if (credentials.length) signal.addEventListener("abort", clearGrants, { once: true });
  const copy = switchRow(pane, product("importCopyEngines"), product("importCopying"), draft?.copy ?? true);
  copy.input.dataset.key = "import-copy-engines";
  // Which config the copies use is asked only while the files are copied, so under that switch.
  const configs = configChoices(pane, () => void refresh(), draft?.configs);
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
    const choices = selected();
    const targets = choices.flatMap(c => c.replace_id === null ? [] : [c.replace_id]);
    const duplicate = new Set(targets).size !== targets.length;
    const n = choices.length;
    const bytes = plan?.bytes ?? null;
    const copying = copy.input.checked && bytes !== null;
    configs.section.hidden = !copy.input.checked || !n || (!checking && !copying && !plan?.error);
    configs.section.inert = checking;
    const targetGone = undecided();
    const unconfigured = copying && configs.blocked();
    const shown = plan?.rows ?? rows;
    entries.forEach((entry, i) => entry.update(shown[i], copying));
    count.textContent = engineImportCounts(rows, choices.filter(c => entries[c.index].target() !== null));
    copy.row.hidden = !n || (!checking && bytes === null && !plan?.error);
    copy.row.querySelector(".ds-row-sub")!.textContent = checking ? product("jei_checking")
      : copying ? product(bytes ? "importCopyEnginesSub" : "importCopyEnginesCopied", formatBytes(bytes)) : product("jei_references");
    error.textContent = copyErrorText(plan?.error, copy.input.checked);
    retry.hidden = !error.textContent;
    const retained = shown.some((e, i) => checks[i].checked && ((copying ? e : rows[i]).depends_on_java
      || e.files.some(f => !copying || !f.destination)));
    note.textContent = !checking && retained && (copying || copy.row.hidden) ? product("jei_references") : "";
    prompt.textContent = duplicate ? product("jei_duplicateTarget") : targetGone ? product("jei_targetGone") : checking ? product("jei_checking")
      : unconfigured ? product("jeiConfigChoose")
      : notice || (!n && eligible ? product("jei_choose") : copying ? product("jei_space", formatBytes(bytes)) : "");
    const incomplete = credentials.some(g => g.incomplete());
    if (incomplete) prompt.textContent = product(credentials.some(g => g.pending()) ? "jei_checkPassword" : "jei_sharedRequired");
    primary(product("jei_apply", n), !!n && !duplicate && !targetGone && !unconfigured && !checking && !incomplete && !!plan && (!plan.error || !copy.input.checked));
  };
  const hold = (inert: boolean) => {
    for (const el of [tools, move?.panel, programRow, copy.row, configs.section, ...pane.querySelectorAll<HTMLElement>(".java-selection-row")]) {
      if (el) el.inert = inert;
    }
  };
  // The guide takes the page out while another step shows and brings the same one back: an answer
  // still belongs to it. Another form in `body`, a later request or `signal` ends it.
  const current = (request: number) => request === revision && body.contains(pane) && !signal.aborted;
  const refresh = async (ready?: () => void) => {
    const request = ++revision;
    const indices = selected().map(c => c.index);
    const focus = configs.focused();
    if (request > 1 && !checking) notice = "";
    plan = null;
    checking = indices.length > 0;
    render();
    if (!checking) { configs.update([], false); ready?.(); return; }
    const result = await run({ type: "PlanJavaEngines", preview: preview.id, selected: indices, configs: configs.tokens() });
    if (!current(request)) return;
    if (result?.type === "JavaEnginesPlan") plan = result;
    else {
      checking = false;
      primary(product("jei_apply", selected().length), false);
      retry.hidden = false;
      prompt.textContent = product("importStale");
      return;
    }
    // Replaying retained choices is still the same check: keep its notice and continuation.
    if (configs.update(plan.error === null ? plan.rows.flatMap(e => e.files) : null, copy.input.checked)) return refresh(ready);
    checking = false;
    render();
    ready?.();
    if (document.activeElement === document.body) focus()?.focus();
  };
  const reload = async (message: string, change?: { edit: Parameters<Repair>[0]; focus: string }, keepFocus = false) => {
    const request = ++revision;
    pane.inert = true;
    primary(product("jei_apply", selected().length), false);
    const result = change
      ? await run({ type: "RepairJavaEngines", preview: preview.id, repair: change.edit }, undefined, key => key === "product.importStale")
      : await run({ type: "PreviewJavaEngines", config_dir: folder, program_dir: program, previous: preview.id });
    if (!current(request)) return;
    pane.inert = false;
    if (result?.type === "JavaEngineInvalidRoots") {
      move?.invalid(result.old, result.new);
      return refresh();
    }
    if (change && result?.type === "Unchanged") {
      return refresh(() => {
        notice = product("jei_noChange");
        render();
        pane.querySelector<HTMLElement>(`[data-key="${change.edit.type === "Root" ? "import-move-old" : change.focus}"]`)?.focus();
      });
    }
    if (result?.type !== "JavaEnginesPreview") {
      if (!change) {
        // The core keeps this draft only for another read of the same source.
        hold(true);
        credentials.forEach(g => g.reset());
        error.textContent = result?.type === "JavaImportFailed" ? failureText(result.failure) : "";
      }
      prompt.textContent = product("importStale");
      retry.hidden = false;
      retry.focus();
      return;
    }
    const expanded = new Set(rows.filter(e => pane.querySelector(`[data-key="import-name-${e.index}"][aria-expanded=true]`)).map(e => e.index));
    const receipts = new Map(result.preview.renewed);
    const approvals = new Map(credentials.flatMap(grant => {
      const renewed = grant.renew(receipts);
      return renewed ? [[renewed.key, renewed] as const] : [];
    }));
    clearGrants();
    const next = change?.edit.type === "Program" ? change.edit.path : program;
    engineSelection(body, result.preview, folder, next, back, nav, explain, signal, apply,
      { approvals, selected: new Set(selected().map(c => c.index)),
        targets: new Map(entries.flatMap((entry, i) => {
          const id = entry.wanted();
          return id ? [[rows[i].index, id] as const] : [];
        })), copy: copy.input.checked, expanded, scroll: pane.scrollTop, notice: message, focus: change?.focus, configs: configs.draft, keepFocus });
  };
  // Another 引擎与棋谱文件夹 was chosen in the guide: the files go there, and the space they need
  // depends on what it holds.
  const place = state.view?.folder.path;
  const unfollow = registerViewHandler(({ folder }) => {
    if (signal.aborted || !body.contains(pane)) { unfollow(); return; }
    if (folder.path === place || folderChanging() || folder.problem) return;
    unfollow();
    void reload("", undefined, true);
  });
  copy.input.onchange = () => { notice = ""; render(); };
  let stopping = false;
  const stop = () => {
    if (active === null || stopping) return;
    stopping = true;
    if (!signal.aborted) primary(product("importCopyStopping"), false);
    void dispatch({ type: "CancelJavaEngineCopy", plan: active }, null);
  };
  const previous = button(product("importBack"), leave);
  previous.dataset.key = "import-back";
  const perform = async () => {
    if (body.inert || submit?.disabled || signal.aborted) return;
    if (active !== null) { stop(); return; }
    if (!plan || checking || undecided() || (copy.input.checked && configs.blocked())) return;
    const request = revision;
    const choices = selected();
    const risks = document.createElement("div");
    risks.className = "java-replacement-impact";
    for (const choice of choices) {
      const target = entries[choice.index].target();
      if (!target) continue;
      const e = rows[choice.index];
      risks.append(span([
        product("jei_batch", e.index + 1, e.name || e.summary), targetLabel(target),
        product("jei_swap", target.replacement_name || e.summary), categoryEffect(e, target),
      ].filter(Boolean).join(" · ")));
    }
    if (risks.childElementCount) risks.prepend(span(product("jei_impact")));
    const missing = choices.map(c => rows[c.index]).filter(e => e.can_keep_missing);
    for (const e of missing) {
      risks.append(span(product("jei_batch", e.index + 1, e.name || e.summary)), span(product("jei_pending")), ...e.problems.map(p => span(explain(p))));
    }
    const impacts = copy.input.checked ? configs.impacts() : [];
    for (const impact of impacts) risks.append(span(impact));
    const confirm = risks.childElementCount > 0;
    if (confirm) {
      const title = product(missing.length ? "jei_confirmMissing" : impacts.length ? "jeiConfigConfirm" : "jei_confirm");
      const action = missing.length ? product("jei_apply", choices.length) : product(impacts.length ? "importDo" : "jei_replacing");
      if (!await ask(title, risks, action, product("importBack"), true)) {
        submit?.focus();
        return;
      }
    }
    if (request !== revision || !pane.isConnected || signal.aborted) return;
    const token = plan.plan;
    const copyFiles = copy.input.checked && plan.bytes !== null;
    active = token;
    hold(true);
    retry.inert = true;
    prompt.textContent = product(copyFiles ? "importCopying" : "jei_saving");
    primary(product("jei_stop"), true, stop);
    if (submit) submit.dataset.key = "import-copy-stop";
    signal.addEventListener("abort", stop, { once: true });
    const end = registerViewHandler(view => {
      if (!copyFiles) return;
      const text = engineCopyProgress(token, view.java_import.copy);
      if (text) prompt.textContent = text;
    });
    const result = await apply(preview.id, choices, confirm, token, copyFiles, credentials.flatMap(g => g.grants()));
    end();
    signal.removeEventListener("abort", stop);
    body.inert = false;
    if (!current(request)) { clearGrants(); return; }
    active = null;
    stopping = false;
    if (submit) submit.dataset.key = "import-apply";
    if (leaving) { clearGrants(); back(program); return; }
    if (result?.type === "Refused" && result.message_key === "product.jei_reopen") {
      primary(product("jei_apply", choices.length), false);
      prompt.textContent = product("jei_reopen");
      previous.focus();
      return;
    }
    hold(false);
    retry.inert = false;
    if (result?.type === "Refused" && result.message_key === "product.folderUnavailable") {
      // Nothing was begun: the plan waits for the folder.
      render();
      return;
    }
    if (result?.type === "Refused" && result.message_key === IMPORT_COPY_STOPPED) {
      return refresh(() => {
        notice = product("importCopyStopped");
        render();
        if (submit?.isConnected && !submit.disabled) submit.focus();
      });
    } else {
      await reload(result?.type === "Refused" ? product("jei_refresh") : "");
    }
    if (submit?.isConnected && !submit.disabled) submit.focus();
  };
  const submit = "close" in nav ? primaryButton("", perform) : null;
  function primary(label: string, enabled: boolean, stop?: () => void) {
    if (submit) {
      submit.disabled = !enabled;
      submit.textContent = label;
    } else if ("guide" in nav) nav.guide({ label, enabled, status: [count, prompt], perform, stop });
  }
  if (submit && "close" in nav) {
    submit.dataset.key = "import-apply";
    footer(body, { start: [previous, count, prompt], primary: submit, cancel: button(product("cancel"), nav.close) });
  }
  if (!draft?.keepFocus) change.focus();
  if (draft) pane.scrollTop = draft.scroll;
  if (draft?.focus) pane.querySelector<HTMLElement>(`[data-key="${draft.focus}"]`)?.focus();
  void refresh(() => {
    if (draft && submit?.isConnected && !submit.disabled && document.activeElement === change) submit.focus();
  });
}

export function engineResults(body: HTMLElement, rows: JavaEngineRow[], nav: ImportNavigation, explain: Explain,
  launch: (id: string) => void, settings: () => void, resources: () => void, logs: () => void): void {
  const pane = content(body);
  const added = rows.filter(e => e.added_id || e.replaced_id);
  const dependencies = added.filter(e => e.depends_on_java).map(e => e.name || e.index + 1);
  const head = document.createElement("div");
  head.className = "java-selection-head";
  head.append(span(product("importDone"), "java-import-section"), span(engineImportCounts(rows), "java-import-counts"),
    span(engineCopyTotals(added), "java-comparison-note"));
  pane.append(head);
  const pending = added.filter(e => e.can_keep_missing);
  if (pending.length) pane.append(span(product("jei_toRepair", pending.map(e => e.name || e.index + 1).join(", ")), "java-selection-empty java-selection-alert"));
  if (dependencies.length) pane.append(span(product("jei_depends", dependencies.join(", ")), "java-selection-empty"));
  if (dependencies.length || added.some(e => e.files.some(f => !f.destination))) {
    pane.append(span(product("jei_references"), "java-selection-empty"));
  }
  const list = entryList(pane);
  for (const e of rows) {
    const id = e.added_id ?? e.replaced_id;
    const start = id && !e.can_keep_missing ? button(product("jei_start"), () => launch(id)) : undefined;
    if (start) {
      start.dataset.key = `import-start-${e.index}`;
      start.setAttribute("aria-label", `${start.textContent} · ${e.name || e.index + 1}`);
    }
    entry(list, rows, e, explain, undefined, start);
  }
  const actions = [button(t("Menu.engineSettings"), settings), button(product("setupOpenFolder"), resources), button(t("Menu.diagnosticsAndLogs"), logs)];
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
