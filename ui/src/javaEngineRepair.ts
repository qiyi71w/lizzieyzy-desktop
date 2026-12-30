// Draft actions only. Rust decides which local operands refer to the same file and
// re-resolves the command, conflicts and copy plan before we display the next preview.
import { run } from "./app";
import type { JavaEngineReference, JavaEngineRepair, JavaEngineRow } from "./contract/generated";
import { button, checkbox, input, row } from "./engine/controls";
import { product } from "./i18n";

export type Repair = (repair: JavaEngineRepair, focus: string) => void;

async function folder(from: HTMLButtonElement): Promise<string | null> {
  const result = await run({ type: "ChooseJavaFolder", program: true });
  if (!from.isConnected) return null;
  from.focus();
  return result?.type === "FolderChosen" ? result.path : null;
}

export function programFolder(pane: HTMLElement, program: string | null, refused: string | null, repair: Repair) {
  const browse = button(product("browse"), async () => {
    const path = await folder(browse);
    if (path) repair({ type: "Program", path }, "import-program-change");
  });
  browse.dataset.key = "import-program-change";
  return row(pane, product("importProgramFolder"), refused ? product("importProgramRefused", refused) : program || product("jei_optional"), browse);
}

export function rootRepair(tools: HTMLElement, repair: Repair) {
  const panel = document.createElement("div");
  panel.className = "java-root-repair";
  panel.hidden = true;
  const toggle = button(product("jei_move"), () => {
    panel.hidden = !panel.hidden;
    toggle.setAttribute("aria-expanded", String(!panel.hidden));
    if (panel.hidden) toggle.focus();
    else old.path.focus();
  });
  toggle.dataset.key = "import-move";
  toggle.setAttribute("aria-expanded", "false");
  tools.append(toggle);
  tools.after(panel);
  const move = button(product("jei_recheck"), () => repair({ type: "Root", old: old.path.value, new: next.path.value }, "import-move"));
  move.dataset.key = "import-move-apply";
  const update = () => { move.disabled = !old.path.value || !next.path.value; };
  function field(key: "old" | "new") {
    const path = input("");
    const label = document.createElement("label");
    label.textContent = product(`jei_${key}`);
    path.dataset.key = `import-move-${key}`;
    const error = document.createElement("span");
    error.className = "java-root-error";
    error.id = `${path.dataset.key}-error`;
    error.setAttribute("role", "alert");
    error.hidden = true;
    const invalid = (bad: boolean) => {
      if (bad) {
        path.setAttribute("aria-invalid", "true");
        path.setAttribute("aria-describedby", error.id);
        error.textContent = product(key === "old" ? "jei_badOld" : "jei_badNew");
      } else {
        path.removeAttribute("aria-invalid");
        path.removeAttribute("aria-describedby");
        error.textContent = "";
      }
      error.hidden = !bad;
    };
    const changed = () => { invalid(false); update(); };
    path.oninput = changed;
    label.append(path, error);
    const browse = button(product("browse"), async () => {
      const picked = await folder(browse);
      if (picked) { path.value = picked; changed(); }
    });
    browse.dataset.key = `${path.dataset.key}-browse`;
    browse.setAttribute("aria-label", `${browse.textContent} · ${label.textContent}`);
    panel.append(label, browse);
    return { path, invalid };
  }
  const old = field("old");
  const next = field("new");
  const note = document.createElement("span");
  note.textContent = product("jei_moveHint");
  const cancel = button(product("cancel"), () => toggle.click());
  const actions = document.createElement("div");
  actions.className = "engine-actions";
  actions.append(cancel, move);
  panel.append(note, actions);
  panel.onkeydown = event => {
    if (event.isComposing || (event.key !== "Escape" && !(event.key === "Enter" && event.target instanceof HTMLInputElement))) return;
    event.stopPropagation();
    event.preventDefault();
    if (event.key === "Escape") toggle.click(); else move.click();
  };
  update();
  return { panel, invalid(badOld: boolean, badNew: boolean) {
    old.invalid(badOld);
    next.invalid(badNew);
    (badOld ? old : next).path.focus();
  } };
}

export function fileRepairs(details: HTMLElement, e: JavaEngineRow, rows: JavaEngineRow[], repair: Repair, single: Set<JavaEngineReference>) {
  e.references.forEach((file, reference) => {
    const line = document.createElement("div");
    line.className = "java-file-repair";
    const name = document.createElement("span");
    const fileText = product(`importFile${file.kind}`, file.path);
    name.textContent = file.missing ? product("jei_missing", fileText) : fileText;
    const only = checkbox(product("jei_this"), single.has(file));
    const key = `import-repair-${e.index}-${reference}`;
    const browse = button(product("browse"), async () => {
      const result = await run({ type: "ChooseJavaFile", title: fileText });
      if (!browse.isConnected) return;
      browse.focus();
      if (result?.type === "FileChosen") repair({ type: "File", index: e.index, reference, path: result.path, only: only.input.checked }, key);
    });
    browse.dataset.key = key;
    browse.setAttribute("aria-label", `${browse.textContent} · ${name.textContent}`);
    line.append(name, browse);
    if (file.users.length) {
      const others = document.createElement("span");
      others.className = "java-comparison-note";
      const names = file.users.map(i => `${i + 1}. ${rows[i].name || rows[i].summary}`);
      others.textContent = product("jei_together", names.join(", "));
      only.input.dataset.key = key + "-only";
      only.input.onchange = () => { if (only.input.checked) single.add(file); else single.delete(file); };
      only.input.setAttribute("aria-label", `${only.label.textContent} · ${fileText}`);
      line.append(others, only.label);
    }
    details.append(line);
  });
}
