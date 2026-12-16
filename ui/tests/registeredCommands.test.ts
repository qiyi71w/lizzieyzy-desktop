// Page commands are registered (docs/development.md, the paragraph on the application's own
// commands): every command a page calls by a literal name through `invoke` is in the command list
// the shell registers (src-tauri/src/lib.rs), so a misspelt or unregistered name fails here, not
// only when that page runs in a build that lacks it. Commands a page names only through an
// expression are not checked.
// Run with `npm test`.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import ts from "typescript";

const ROOT = fileURLToPath(new URL("../..", import.meta.url));
const SHELL = "src-tauri/src/lib.rs";
const TAURI_CORE = "@tauri-apps/api/core";

interface Call {
  place: string;
  name: string;
}

/** The index just past the bracket that closes the one at `open`. */
function closing(code: string, open: number): number {
  let depth = 0;
  for (let i = open; i < code.length; i++) {
    if ("([{".includes(code[i])) depth++;
    else if (")]}".includes(code[i]) && --depth === 0) return i + 1;
  }
  throw new Error(`${SHELL}: unclosed ${code[open]} at offset ${open}`);
}

/** The command names of a comma-separated list of command paths: each path's last segment,
 *  leaving out attributes and a macro's `$` parts. */
function commandNames(list: string): string[] {
  return list
    .replace(/#\[[^\]]*\]/g, "")
    .split(",")
    .map((path) => path.trim())
    .filter((path) => path && !path.startsWith("$"))
    .map((path) => path.split("::").pop()!.trim());
}

/** The one command only the acceptance build registers, appended to the one list for its page
 *  report. */
const ACCEPTANCE_ONLY = "acceptance_ui_report";

/** The commands the shell registers: `shared`, the `tauri::generate_handler!` lists every build
 *  registers, and `extras`, the commands invocations of a macro wrapping such a list add to it
 *  (registered only by the build that makes that invocation). */
function registeredCommands(): { shared: Set<string>; extras: Set<string> } {
  const code = readFileSync(join(ROOT, SHELL), "utf8").replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/[^\n]*/g, "");
  const shared = new Set<string>();
  const extras = new Set<string>();
  const bodies = (pattern: RegExp) =>
    [...code.matchAll(pattern)].map((match) => {
      const open = match.index + match[0].length - 1;
      return code.slice(open + 1, closing(code, open) - 1);
    });
  for (const list of bodies(/\bgenerate_handler!\s*[([{]/g)) for (const name of commandNames(list)) shared.add(name);
  for (const match of code.matchAll(/\bmacro_rules!\s*(\w+)\s*\{/g)) {
    const open = match.index + match[0].length - 1;
    if (!/\bgenerate_handler!/.test(code.slice(open, closing(code, open)))) continue;
    for (const extra of bodies(new RegExp(`\\b${match[1]}!\\s*[([{]`, "g"))) for (const name of commandNames(extra)) extras.add(name);
  }
  return { shared, extras };
}

/** The `invoke` calls of one script that name their command with a string literal. */
function literalInvokes(file: string, source: string, firstLine = 1): Call[] {
  const sf = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true);
  const direct = new Set<string>();
  const namespaces = new Set<string>();
  for (const statement of sf.statements) {
    if (!ts.isImportDeclaration(statement) || !ts.isStringLiteral(statement.moduleSpecifier) || statement.moduleSpecifier.text !== TAURI_CORE) continue;
    const bindings = statement.importClause?.namedBindings;
    if (bindings && ts.isNamespaceImport(bindings)) namespaces.add(bindings.name.text);
    if (bindings && ts.isNamedImports(bindings)) {
      for (const element of bindings.elements) if ((element.propertyName ?? element.name).text === "invoke") direct.add(element.name.text);
    }
  }
  const calls: Call[] = [];
  const visit = (node: ts.Node): void => {
    if (ts.isCallExpression(node)) {
      const callee = node.expression;
      const [first] = node.arguments;
      const invoked =
        (ts.isIdentifier(callee) && direct.has(callee.text)) ||
        (ts.isPropertyAccessExpression(callee) && callee.name.text === "invoke" && ts.isIdentifier(callee.expression) && namespaces.has(callee.expression.text));
      if (invoked && first && ts.isStringLiteralLike(first)) {
        const line = sf.getLineAndCharacterOfPosition(first.getStart(sf)).line + firstLine;
        calls.push({ place: `${file}:${line}`, name: first.text });
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(sf);
  return calls;
}

/** The literal `invoke` calls of the pages: the interface TypeScript and the pages' inline module
 *  scripts. */
function pageInvokes(): Call[] {
  const calls: Call[] = [];
  const scripts = (readdirSync(join(ROOT, "ui/src"), { recursive: true }) as string[])
    .filter((name) => name.endsWith(".ts"))
    .sort()
    .map((name) => join("ui/src", name));
  for (const file of scripts) calls.push(...literalInvokes(file, readFileSync(join(ROOT, file), "utf8")));
  const pages = readdirSync(join(ROOT, "ui")).filter((name) => name.endsWith(".html")).sort();
  for (const page of pages) {
    const file = `ui/${page}`;
    const source = readFileSync(join(ROOT, file), "utf8");
    for (const match of source.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/gi)) {
      const firstLine = source.slice(0, match.index + match[0].indexOf(">") + 1).split("\n").length;
      calls.push(...literalInvokes(file, match[1], firstLine));
    }
  }
  return calls;
}

test("only the page report command is registered by the acceptance build alone", () => {
  const { extras } = registeredCommands();
  const unexpected = [...extras].filter((name) => name !== ACCEPTANCE_ONLY);
  assert.deepEqual(
    unexpected,
    [],
    `Commands ${SHELL} registers only in some builds: ${unexpected.join(", ")}\n` +
      `Move them into the one command list so every build registers them.\n`,
  );
});

test("every command a page invokes by a literal name is registered by every build", () => {
  const { shared } = registeredCommands();
  const calls = pageInvokes();
  assert.ok(calls.length > 0, `found no literal invoke call in the pages: this check no longer reads how they import invoke from ${TAURI_CORE}`);
  const unregistered = calls.filter((call) => !shared.has(call.name) && call.name !== ACCEPTANCE_ONLY);
  if (unregistered.length) {
    assert.fail(
      `Commands the pages invoke that ${SHELL} does not register in every build: ${unregistered.length}\n\n` +
        unregistered.map((call) => `  ${call.place}  ${call.name}`).join("\n") +
        `\n\nFix the name, or add the command to the one command list in ${SHELL}.\n`,
    );
  }
});
