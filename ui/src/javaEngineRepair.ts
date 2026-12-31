// Draft actions only. Rust decides which local operands refer to the same file and
// re-resolves the command, conflicts and copy plan before we display the next preview.
import { run } from "./app";
import type { ImportFileView, JavaEngineRepair, JavaEngineRow } from "./contract/generated";
import { options } from "./dialogs";
import { button, input, row } from "./engine/controls";
import { product } from "./i18n";
import { fileLines } from "./javaImportCopy";

export type Repair = (repair: JavaEngineRepair, focus: string) => void;
/** Writes what the current plan does with an entry's files. */
export type DrawFiles = (files: ImportFileView[], copying: boolean) => void;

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

function fileRow(text: string) {
  const line = document.createElement("div");
  line.className = "java-file";
  const main = document.createElement("div");
  const name = document.createElement("span");
  name.textContent = text;
  const notes = document.createElement("div");
  notes.className = "java-comparison-note";
  main.append(name, notes);
  line.append(main);
  return { line, name, note: (lines: string[]) => { notes.textContent = lines.join("\n"); } };
}

/** The files `e` names, a row each: its path, where it goes and who shares it, and in the preview
 *  (`repair`) the button that chooses another file. The returned function writes what the current
 *  plan does with them; the buttons stay, and with them the focus. */
export function fileList(host: HTMLElement, e: JavaEngineRow, rows: JavaEngineRow[], repair?: Repair): DrawFiles {
  const named = repair ? references(host, e, rows, repair) : [];
  let others: HTMLElement[] = [];
  return (files, copying) => {
    const left = new Set(files);
    for (const { file, note } of named) {
      const planned = files.find(f => f.kind === file.kind && f.source === file.path);
      if (planned) left.delete(planned);
      note(planned ? fileLines(planned, rows, copying, !repair).slice(1) : []);
    }
    for (const line of others) line.remove();
    others = [...left].map(f => {
      const [text, ...lines] = fileLines(f, rows, copying, !repair);
      const { line, note } = fileRow(text);
      note(lines);
      return line;
    });
    host.append(...others);
  };
}

function references(host: HTMLElement, e: JavaEngineRow, rows: JavaEngineRow[], repair: Repair) {
  return e.references.map((file, reference) => {
    const fileText = product(`importFile${file.kind}`, file.path);
    const { line, name, note } = fileRow(file.missing ? product("jei_missing", fileText) : fileText);
    if (file.missing) name.className = "java-selection-alert";
    const key = `import-repair-${e.index}-${reference}`;
    const browse = button(product("browse"), async () => {
      const result = await run({ type: "ChooseJavaFile", title: fileText });
      if (!browse.isConnected) return;
      browse.focus();
      if (result?.type !== "FileChosen") return;
      let only = false;
      if (file.users.length) {
        // Unchecked entries count too: they keep naming the old file unless it changes for them.
        const users = file.users.map(i => `#${i + 1} ${rows[i].name || rows[i].summary}`).join("\n");
        const choice = await options(product("jei_alsoTitle"), product("jei_alsoUses", users), [
          [product("jei_changeAll"), `${key}-all`], [product("jei_changeOne", e.index + 1), `${key}-only`], [product("cancel"), `${key}-cancel`],
        ], 0, "info");
        if (choice !== 0 && choice !== 1) return;
        only = choice === 1;
      }
      repair({ type: "File", index: e.index, reference, path: result.path, only }, key);
    });
    browse.dataset.key = key;
    browse.setAttribute("aria-label", `${browse.textContent} · ${name.textContent}`);
    line.append(browse);
    host.append(line);
    return { file, note };
  });
}
