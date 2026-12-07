// The Java import preview's program folder row (javaImport.ts): when it is shown and what for.
import type { ImportPreviewView } from "./contract/generated";

/** `shown`: an engine names a file that was not found (relative paths are also looked up under
 *  the program folder), a program folder was already given (also one left out as this program's
 *  own, which the row then explains), or it could find a remembered 智子 sign-in the preview did
 *  not find (`credentials`, which the row then explains; the core decides it, on Windows only). */
export function programFolderRow(p: Pick<ImportPreviewView, "engines" | "program_dir" | "program_dir_for_credentials" | "program_dir_refused">): { shown: boolean; credentials: boolean } {
  const files = p.engines.some((e) => e.problems.some((x) => x.type === "ProgramNotFound" || x.type === "FileNotFound"));
  return { shown: files || !!p.program_dir || !!p.program_dir_refused || p.program_dir_for_credentials, credentials: p.program_dir_for_credentials };
}
