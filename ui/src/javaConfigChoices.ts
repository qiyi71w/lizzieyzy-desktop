import type { ConfigHistoryView, ImportFileView } from "./contract/generated";
import { product } from "./i18n";
import { configChange, configUsers } from "./javaImportCopy";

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
  const impacts = () => [...groups.values()].flatMap(g => g.versions.filter(v =>
    v.change === "Missing" && g.selected === v.choice).map(v => product("jeiConfigImpact", configUsers(v)) + "\n" + v.path));
  const blocked = () => [...groups.values()].some(g => !g.selected);
  const update = (files: ImportFileView[], copying: boolean) => {
    const previous = new Set(groups.keys());
    groups = new Map();
    section.replaceChildren();
    section.hidden = !copying;
    for (const file of files) {
      const g = file.config;
      if (!g || groups.has(g.identity)) continue;
      groups.set(g.identity, g);
      if (g.versions.length === 1 && ["Equal", "Unchanged"].includes(g.versions[0].change)) continue;
      const field = document.createElement("fieldset");
      const legend = document.createElement("legend");
      legend.textContent = product("jeiConfigBatch", file.source);
      field.append(legend);
      const option = (n: number, token: string, text: string) => {
        const radio = document.createElement("input");
        radio.type = "radio";
        radio.name = `import-config-${groups.size}`;
        radio.dataset.key = `${radio.name}-${n}`;
        radio.checked = token === g.selected;
        radio.onchange = () => { draft.set(g.identity, n); refresh(); };
        const label = document.createElement("label");
        label.append(radio, text);
        field.append(label);
      };
      g.versions.forEach((v, i) => {
        const state = document.createElement("span");
        state.textContent = configChange(v);
        const path = document.createElement("span");
        path.className = "java-selection-command";
        path.textContent = v.path;
        field.append(state, path);
        option(i + 1, v.choice, product(v.change === "Missing" ? "jeiConfigRestore" : "jeiConfigShare"));
      });
      option(0, g.source_choice, product("jeiConfigSeparate"));
      if (!g.selected) legend.setAttribute("role", "status");
      section.append(field);
    }
    // Only replay a previously deliberate choice for unchanged source, target,
    // users and baselines. A changed option set has a different identity.
    for (const id of draft.keys()) if (!groups.has(id)) draft.delete(id);
    return [...draft.keys()].some(id => !previous.has(id));
  };
  return { section, tokens, update, impacts, blocked, draft };
}
