import type { ConfigHistoryView, ImportFileView } from "./contract/generated";
import { product } from "./i18n/index.ts";
import { asksConfig, configChange, configQuestion, configUsers } from "./javaImportCopy.ts";

// One decision per physical source across all checked commands. The draft remembers
// the radio, never a path. A refreshed preview issues its own option tokens.
export function configChoices(host: HTMLElement, refresh: () => void, draft = new Map<string, number>()) {
  const section = document.createElement("div");
  section.className = "java-config-choices";
  host.append(section);
  let groups = new Map<string, ConfigHistoryView>();
  const tokens = () => [...groups].flatMap(([id, group]) => {
    const n = draft.get(id);
    return n === undefined ? [] : [n === 0 ? group.source_choice : group.versions[n - 1].choice];
  });
  // The radio can be ahead of the plan's own selection: a failed plan does not answer it.
  const impacts = () => [...groups].flatMap(([id, g]) => g.versions.filter((v, i) =>
    v.change === "Missing" && (draft.has(id) ? draft.get(id) === i + 1 : g.selected === v.choice))
    .map(v => product("jeiConfigImpact", configUsers(v)) + "\n" + v.path));
  const blocked = () => [...groups.values()].some(g => !g.selected);
  const focused = () => {
    const token = section.contains(document.activeElement) ? (document.activeElement as HTMLInputElement).value : null;
    return () => token ? [...section.querySelectorAll("input")].find(input => input.value === token) : undefined;
  };
  // `files` is null for a plan that failed. It lists no configs, which says nothing about them:
  // the versions shown and the choices made stay for the next plan.
  const update = (files: ImportFileView[] | null, copying: boolean) => {
    section.hidden = !copying;
    if (!files) return false;
    const previous = new Set(groups.keys());
    groups = new Map();
    section.replaceChildren();
    for (const file of files) {
      const g = file.config;
      if (!g || groups.has(g.identity)) continue;
      groups.set(g.identity, g);
      if (!asksConfig(g)) continue;
      const field = document.createElement("fieldset");
      const legend = document.createElement("legend");
      const group = `import-config-${groups.size}`;
      legend.id = `${group}-title`;
      legend.textContent = configQuestion(file.source, g.versions);
      field.setAttribute("role", "radiogroup");
      field.setAttribute("aria-labelledby", legend.id);
      field.append(legend);
      // Each choice says what it does: the guide's whole-row choices (onboarding.css .ob-choice).
      const line = (tag: "label" | "div", text: HTMLElement[], radio?: HTMLInputElement) => {
        const el = document.createElement(tag);
        el.className = "ds-row ob-choice";
        const main = document.createElement("span");
        main.className = "ds-row-text";
        main.append(...text);
        if (radio) el.append(radio);
        el.append(main);
        field.append(el);
      };
      const part = (text: string, className: string) => {
        const el = document.createElement("span");
        el.className = className;
        el.textContent = text;
        return el;
      };
      const option = (n: number, token: string, text: string, effect: string, path: string) => {
        const radio = document.createElement("input");
        radio.type = "radio";
        radio.name = group;
        radio.value = token;
        const description = part(effect, "ds-row-sub");
        description.id = `${group}-effect-${n}`;
        radio.setAttribute("aria-label", text + " · " + path);
        radio.setAttribute("aria-describedby", description.id);
        radio.dataset.key = `${radio.name}-${n}`;
        radio.checked = token === g.selected;
        radio.onchange = () => { draft.set(g.identity, n); refresh(); };
        line("label", [part(text, "ds-row-title"), description, part(path, "ds-row-sub")], radio);
      };
      g.versions.forEach((v, i) => {
        if (v.change === "Unavailable") return line("div", [part(configChange(v), "ds-row-sub"), part(v.path, "ds-row-sub")]);
        const missing = v.change === "Missing";
        const key = missing ? "jeiConfigRestore" : "jeiConfigShare";
        const effect = product(key + "Sub", configUsers(v));
        // The question tells the state of a single version; several each tell their own.
        option(i + 1, v.choice, product(key), g.versions.length > 1 && !missing ? product(`jeiConfig${v.change}`) + " · " + effect : effect, v.path);
      });
      option(0, g.source_choice, product("jeiConfigJava"), product("jeiConfigJavaSub"), file.source);
      if (!g.selected) legend.setAttribute("role", "status");
      section.append(field);
    }
    // Only replay a previously deliberate choice for unchanged source, target,
    // users and baselines. A changed option set has a different identity.
    for (const id of draft.keys()) if (!groups.has(id)) draft.delete(id);
    return [...draft.keys()].some(id => !previous.has(id));
  };
  return { section, tokens, update, impacts, blocked, draft, focused };
}
