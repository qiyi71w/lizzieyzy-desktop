// Preview and report share ordered, expandable rows. Checking and choosing an action are independent.
import type { EngineProblem, JavaEngineChoice, JavaEngineConflict, JavaEngineRow, JavaEnginesPreview } from "./contract/generated";
import { ask } from "./dialogs";
import { categoryName } from "./engine/category";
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

function targetLabel(c: JavaEngineConflict): string {
  return product(c.target_id === null ? "jei_batch" : "jei_local", c.position, c.name || c.command);
}

function categoryEffect(e: JavaEngineRow, c: JavaEngineConflict): string {
  return e.category === c.category ? "" : product("jei_retain", categoryName(e.category), categoryName(c.category));
}

function settingsLabel(e: JavaEngineRow | JavaEngineConflict, category = e.category): string {
  const komi = e.komi === "followRules" ? product("engineKomiFollow") : e.komi.fixed;
  return `${categoryName(category)} · ${e.board.join("×")} · ${product("jei_Komi")}: ${komi}`;
}

function comparisonValues(c: JavaEngineConflict): HTMLElement {
  const table = document.createElement("div");
  table.className = "java-comparison-values";
  table.append(span(product("jei_source")), span(product("jei_compared")));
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
    table.append(span(product(field === "Command" ? "jei_cwd" : `jei_${field}`), "java-comparison-field"),
      span(value(source)), span(value(target)));
  }
  return table;
}

function compare(details: HTMLElement, e: JavaEngineRow, choose?: (target?: JavaEngineConflict) => void) {
  const radio = (text: string, c?: JavaEngineConflict) => {
    const label = document.createElement("label");
    const control = input("", "radio");
    control.name = `import-action-${e.index}`;
    control.checked = !c;
    if (c) control.setAttribute("aria-label", `${targetLabel(c)} · ${text}`);
    control.disabled = !!c?.occupied;
    control.dataset.key = c ? `import-replace-${e.index}-${c.position}` : `import-keep-${e.index}`;
    control.onchange = () => choose?.(c);
    label.append(control, span(text));
    details.append(label);
  };
  const source = e.conflicts[0];
  const label = product("jei_batch", e.index + 1, source.source_name || e.name || e.summary);
  if (choose) {
    details.setAttribute("role", "radiogroup");
    details.setAttribute("aria-label", label);
  } else {
    details.append(span(label, "java-comparison-name"));
  }
  details.append(span(settingsLabel(e, source.source_category)));
  if (choose) radio(product("jei_both", e.append_name || e.summary));
  for (const c of e.conflicts) {
    const differences = c.differences.map(field => product(`jei_${field}`));
    details.append(span(targetLabel(c), "java-comparison-name"),
      span([c.previous_import ? product("jei_previous") : "", differences.length ? product("jei_diff", differences.join(", ")) : product("jei_same")].filter(Boolean).join(" · ")));
    if (c.command !== e.command) details.append(span(c.command, "java-selection-command"));
    if (c.differences.some(d => d === "Board" || d === "Komi" || d === "Category")) details.append(span(settingsLabel(c)));
    if (c.values?.length) details.append(comparisonValues(c));
    if (choose && c.target_id !== null) {
      radio(product("jei_swap", c.replacement_name || e.summary), c);
      if (c.occupied) details.append(span(product("jei_busy"), "java-comparison-note"));
      else if (e.category !== c.category) details.append(span(categoryEffect(e, c), "java-comparison-note"));
    }
  }
}

function entry(pane: HTMLElement, e: JavaEngineRow, explain: Explain, check?: HTMLInputElement, start?: HTMLButtonElement,
  changed?: () => void) {
  const line = document.createElement("div");
  line.className = "ds-row java-selection-row";
  const name = e.name || e.summary || product("importEngines");
  const details = document.createElement("div");
  details.className = "java-comparison";
  details.hidden = true;
  details.append(span([e.command, ...e.problems.map(explain)].filter(Boolean).join("\n"), "java-selection-command"));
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
  if (e.depends_on_java && (check || e.added_id || e.replaced_id)) notes.push(product("jei_dependency"));
  if (e.skip === "Conflict" && e.conflicts.some(c => !c.differences.length)) notes.push(product("jei_same"));
  else if (e.skip) notes.push(product(`jei_${e.skip}`));
  main.append(span(notes.filter(Boolean).join(" · "), "ds-row-sub"));
  const action = span("");
  let target: JavaEngineConflict | undefined;
  const decision = span("", "ds-row-sub");
  if (e.conflicts.length) {
    main.append(decision);
    compare(details, e, check ? c => { target = c; changed?.(); } : undefined);
  }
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
    const chosen = check ? check.checked : !!(e.added_id || e.replaced_id);
    tagged(action, chosen ? "ready" : "neutral");
    if (check) {
      action.textContent = product(!chosen ? "jei_skip" : target ? "jei_replacing" : "jei_add");
      if (e.conflicts.length) {
        decision.textContent = target ? targetLabel(target) : product("jei_both", e.append_name || e.summary);
      }
    } else {
      action.textContent = product(!chosen ? "jei_skipped" : e.replaced_id ? "jei_replaced" : "jei_added");
      const previous = e.conflicts.find(c => c.target_id !== null && c.target_id === e.replaced_id);
      if (previous) decision.textContent = `${targetLabel(previous)} · ${categoryName(e.category)}`;
    }
  };
  update();
  return { update, target: () => target };
}

export function engineSelection(
  body: HTMLElement, preview: JavaEnginesPreview, folder: string, program: string | null,
  back: () => void, nav: ImportNavigation, explain: Explain, apply: (selected: JavaEngineChoice[], confirmed: boolean) => Promise<void>,
): void {
  const pane = content(body);
  const change = button(product("jei_change"), back);
  change.dataset.key = "import-change";
  row(pane, product("importFolder"), folder, change);
  if (program) row(pane, product("importProgramFolder"), preview.program_dir_refused ? product("importProgramRefused", program) : program);
  const rows = preview.rows;
  const checks = rows.map(e => {
    const check = input("", "checkbox");
    check.disabled = !!e.skip && e.skip !== "Conflict";
    check.checked = !e.skip;
    return check;
  });
  const selected = (): JavaEngineChoice[] => rows.flatMap((e, i) => checks[i].checked
    ? [{ index: e.index, replace_id: entries[i].target()?.target_id ?? null }] : []);
  const count = span("", "java-import-counts");
  count.setAttribute("role", "status");
  const perform = async () => {
    if (body.inert || submit?.disabled) return;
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
    const confirm = risks.childElementCount > 0;
    if (confirm) {
      risks.prepend(span(product("jei_impact")));
      if (!await ask(product("jei_confirm"), risks, product("jei_replacing"), product("importBack"), true)) {
        submit?.focus();
        return;
      }
    }
    await apply(choices, confirm);
    if (submit?.isConnected) submit.focus();
  };
  const submit = "close" in nav ? primaryButton("", perform) : null;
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
  const entries = rows.map((e, i) => {
    checks[i].onchange = () => refresh();
    return entry(pane, e, explain, checks[i], undefined, () => refresh());
  });
  if (rows.length) pane.append(span(product("jei_references"), "java-selection-empty"));
  const prompt = span("", "java-selection-prompt");
  prompt.setAttribute("role", "alert");
  const refresh = () => {
    entries.forEach(e => e.update());
    const choices = selected();
    const targets = choices.flatMap(c => c.replace_id === null ? [] : [c.replace_id]);
    const duplicate = new Set(targets).size !== targets.length;
    count.textContent = engineImportCounts(rows, choices);
    prompt.textContent = duplicate ? product("jei_duplicateTarget") : !choices.length && eligible ? product("jei_choose") : "";
    const enabled = !!choices.length && !duplicate;
    const label = product("jei_apply", choices.length);
    if (submit) {
      submit.disabled = !enabled;
      submit.textContent = label;
    } else if ("guide" in nav) nav.guide({ label, enabled, status: [count, prompt], perform });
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
    const id = e.added_id ?? e.replaced_id;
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
