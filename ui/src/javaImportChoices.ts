// What the user chose in a preview of the LizzieYzy Next (Java) settings (javaImport.ts), for the
// next preview of the same settings. Confirming replacements is not among it: what is replaced, like
// where the files go, is the new preview's own.
import type { ImportPreviewView } from "./contract/generated";

export interface ImportChoices {
  /** Whether the engine files are copied. */
  copy: boolean;
  /** What the switches turned on are about (`switchSubjects`). */
  on: ReadonlySet<string>;
  /** The configs chosen (javaConfigChoices.ts), which drops those a later plan no longer offers. */
  configs: Map<string, number>;
  /** The program folder entered but not previewed yet. */
  program: string | null;
}

/** The switches `p` offers that stay off until the user turns them on, by key, each with what it
 *  is about: consent to copy one password is none for another that takes its place in the list. */
export function switchSubjects(p: ImportPreviewView): Map<string, string> {
  const subjects = new Map<string, string>();
  const add = (key: string, ...about: string[]) => subjects.set(key, JSON.stringify([key, ...about]));
  for (const e of p.engines) if (e.credential && e.status === "Imported") add(`import-credential-${e.index}`, e.name, e.command);
  if (p.commentary_credential) add("import-commentary-key", p.commentary_credential.source, p.commentary_credential.base_url);
  if (p.analysis_ssh_credential) add("import-analysis-ssh-password", p.analysis_ssh_credential);
  if (p.cloud_credentials?.token) add("import-cloud-token", p.cloud_credentials.identifier);
  if (p.cloud_credentials?.password) add("import-cloud-password", p.cloud_credentials.identifier);
  if (p.contribution_credential) add("import-contribution-credentials");
  if (p.quick_link_credential) add("import-quick-link-credentials");
  if (p.recovery.some((s) => s.status === "Imported")) add("import-recovery");
  return subjects;
}

/** The keys of the switches `p` starts with turned on: those left on `before` and still offered. */
export function keptSwitches(p: ImportPreviewView, before: ImportChoices | null): Set<string> {
  return new Set([...switchSubjects(p)].filter(([, about]) => before?.on.has(about)).map(([key]) => key));
}
