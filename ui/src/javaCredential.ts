import { run } from "./app";
import type { JavaCredentialConsent, JavaCredentialView, JavaEngineChoice, JavaEngineRow } from "./contract/generated";
import { input } from "./engine/controls";
import { product } from "./i18n";
import { credentialImpact, credentialName } from "./javaEngineText";

export type RenewedConsent = { key: string; token: number; shared: boolean; overwrite: boolean; target: string | null };

/** Independent of row selection, resource copying and replacement confirmation. */
export function credentialChoice(details: HTMLElement, preview: number, row: JavaEngineRow, view: JavaCredentialView,
  rows: JavaEngineRow[], choice: () => JavaEngineChoice | null, changed: () => void) {
  const name = credentialName(view);
  const key = `${row.index}-${view.kind}`;
  const block = document.createElement("div");
  block.className = "java-comparison-entry";
  details.append(block);
  const checkbox = (label: string, id: string) => {
    const box = input("", "checkbox");
    box.dataset.key = `import-${id}-${key}`;
    const line = document.createElement("label");
    const text = document.createElement("span");
    text.textContent = label;
    line.append(box, text);
    block.append(line);
    return { line, box };
  };
  const copy = checkbox(product("jei_copyPassword", name), "password");
  const note = document.createElement("span");
  note.className = "java-comparison-note";
  note.setAttribute("role", "status");
  block.append(note);
  const consent = checkbox(product("jei_overwrite", name), "overwrite");
  const impact = credentialImpact(view, rows);
  let revision = 0;
  let token: number | null = null;
  let overwrite = false;
  let target: string | null = null;
  let failure = false;
  const revoke = (token: number) => void run({ type: "RevokeJavaCredential", preview, token });
  const reset = () => {
    revision++;
    if (token !== null) revoke(token);
    token = null;
    copy.box.checked = consent.box.checked = overwrite = failure = false;
  };
  const update = () => {
    const selected = choice();
    if (!selected || target !== selected.replace_id) reset();
    copy.box.disabled = !selected;
    consent.line.hidden = token === null || !(overwrite || impact);
    note.textContent = [failure ? product("jei_store") : !copy.box.checked ? product("jei_parameters")
      : token === null ? product("jei_checkPassword") : overwrite ? product("jei_saved") : "", impact].filter(Boolean).join(" ");
  };
  copy.box.onchange = async () => {
    const current = choice();
    if (!copy.box.checked || !current) { reset(); changed(); return; }
    const request = ++revision;
    target = current.replace_id;
    failure = false;
    changed();
    const result = await run({ type: "CheckJavaCredential", preview, choice: current, kind: view.kind }, null,
      key => key === "product.jei_store");
    // Leaving the form resets this choice; the guide only sets the page aside.
    if (request !== revision) {
      if (result?.type === "JavaCredentialChecked") revoke(result.token);
      return;
    }
    if (result?.type === "JavaCredentialChecked") {
      token = result.token;
      overwrite = result.overwrite;
    } else {
      copy.box.checked = false;
      failure = true;
    }
    changed();
  };
  consent.box.onchange = changed;
  return {
    update, reset,
    key,
    renew: (receipts: Map<number, number>): RenewedConsent | undefined => {
      if (token === null || !copy.box.checked) return;
      const next = receipts.get(token);
      if (next !== undefined) return { key, token: next, shared: consent.box.checked, overwrite, target };
    },
    restore: (draft: RenewedConsent) => {
      if (draft.key !== key || choice()?.replace_id !== draft.target) return;
      token = draft.token;
      overwrite = draft.overwrite;
      target = draft.target;
      copy.box.checked = true;
      consent.box.checked = draft.shared;
    },
    summary: () => product(copy.box.checked ? "jei_copyPassword" : "jei_passwordOption", name),
    pending: () => copy.box.checked && token === null,
    incomplete: () => copy.box.checked && (token === null || (!consent.line.hidden && !consent.box.checked)),
    grants: (): JavaCredentialConsent[] => token === null ? [] : [{ token, shared: consent.box.checked }],
  };
}
