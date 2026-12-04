// Reads the interface text of a checkout for interfaceText.test.ts: the string, template and
// regular expression literals of the interface TypeScript and HTML pages, the Web Viewer page and
// the shell and core Rust, and every string of the five text sources (Java strings, product
// strings, the modules' language tables, the function search catalog and the Web Viewer table),
// each with where it stands.
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative, sep } from "node:path";
import ts from "typescript";

export const LANGUAGES = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const;
export type Language = (typeof LANGUAGES)[number];
const isLanguage = (name: string | undefined): name is Language => (LANGUAGES as readonly (string | undefined)[]).includes(name);

/** A literal in code. `text` is the literal as written between its quotes (the form the kept list
 *  uses); `shown` is its value: escapes and character references read, a template's ${...} parts
 *  left out. `test` marks test code and test data; `table` marks the text and quoted keys of a
 *  language table entry. */
export interface Literal {
  file: string;
  line: number;
  text: string;
  shown: string;
  test: boolean;
  table: boolean;
}

/** One string of a text table in one language. */
export interface TableText {
  file: string;
  /** The line of a TypeScript table entry; JSON tables give the key instead. */
  line?: number;
  language: Language;
  key: string;
  text: string;
}

export interface InterfaceText {
  literals: Literal[];
  texts: TableText[];
}

function files(dir: string, extensions: string[], into: string[] = []): string[] {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name !== "node_modules" && entry.name !== "target") files(path, extensions, into);
    } else if (extensions.some((extension) => entry.name.endsWith(extension))) {
      into.push(path);
    }
  }
  return into.sort();
}

const lineAt = (source: string, offset: number) => source.slice(0, offset).split("\n").length;

// ---- TypeScript and JavaScript

function propertyName(node: ts.PropertyAssignment): string | undefined {
  const name = node.name;
  return ts.isIdentifier(name) || ts.isStringLiteral(name) || ts.isNumericLiteral(name) ? name.text : undefined;
}

/** The text an expression puts together from literals (`"a" + b`, a template), its other parts
 *  written ${…}; undefined when it has no literal. Adds the literals it uses to `pieces`. */
function composed(node: ts.Expression, pieces: Set<ts.Node>): string | undefined {
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) {
    pieces.add(node);
    return node.text;
  }
  if (ts.isTemplateExpression(node)) {
    pieces.add(node);
    return node.head.text + node.templateSpans.map((span) => (composed(span.expression, pieces) ?? "${…}") + span.literal.text).join("");
  }
  if (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isSatisfiesExpression(node)) return composed(node.expression, pieces);
  if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.PlusToken) {
    const left = composed(node.left, pieces);
    const right = composed(node.right, pieces);
    return left === undefined && right === undefined ? undefined : (left ?? "${…}") + (right ?? "${…}");
  }
  return undefined;
}

/** The texts a table value can show: the text it puts together, or for a choice (`a ? "x" : "y"`)
 *  the texts of both sides; undefined when it is not text, such as a list of names. */
function textsOf(node: ts.Expression, pieces: Set<ts.Node>): string[] | undefined {
  if (ts.isParenthesizedExpression(node)) return textsOf(node.expression, pieces);
  if (ts.isConditionalExpression(node)) {
    const whenTrue = textsOf(node.whenTrue, pieces);
    const whenFalse = textsOf(node.whenFalse, pieces);
    return whenTrue && whenFalse ? [...whenTrue, ...whenFalse] : undefined;
  }
  const text = composed(node, pieces);
  return text === undefined ? undefined : [text];
}

/** Where a property stands in a language table: a property named after a language, or a property
 *  of the object such a property holds (`ZhCn: { key: "…" }`). */
function tableEntry(node: ts.PropertyAssignment): { language: Language; key?: string } | undefined {
  const name = propertyName(node);
  if (isLanguage(name)) return { language: name };
  const table = node.parent.parent;
  if (!ts.isPropertyAssignment(table) || table.initializer !== node.parent) return undefined;
  const language = propertyName(table);
  return isLanguage(language) ? { language, key: name } : undefined;
}

interface Entry {
  language: Language;
  key: string;
  /** The literals the entry's text is put together from. */
  pieces: Set<ts.Node>;
}

function scriptText(file: string, source: string, firstLine = 1): InterfaceText {
  const sf = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true);
  const literals: Literal[] = [];
  const texts: TableText[] = [];
  const lineOf = (node: ts.Node) => sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + firstLine;
  // A literal elsewhere in a table entry's value (`${n > 1 ? "moves" : "move"}`) is text of that
  // entry too, checked on its own; the entry's quoted key is not.
  const addPart = (node: ts.Node, entry: Entry | undefined, text: string) => {
    const key = ts.isPropertyAssignment(node.parent) && node.parent.name === node;
    if (entry && !key && !entry.pieces.has(node)) texts.push({ file, line: lineOf(node), language: entry.language, key: entry.key, text });
  };
  const visit = (node: ts.Node, entry: Entry | undefined): void => {
    const table = entry !== undefined;
    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node) || ts.isRegularExpressionLiteral(node)) {
      const text = ts.isRegularExpressionLiteral(node) ? node.text : node.getText(sf).slice(1, -1);
      literals.push({ file, line: lineOf(node), text, shown: node.text, test: false, table });
      if (!ts.isRegularExpressionLiteral(node)) addPart(node, entry, node.text);
      return;
    }
    if (ts.isTemplateExpression(node)) {
      // One literal for the whole template; the literals inside its ${...} parts count on their own.
      const shown = node.head.text + node.templateSpans.map((span) => "${…}" + span.literal.text).join("");
      literals.push({ file, line: lineOf(node), text: node.getText(sf).slice(1, -1), shown, test: false, table });
      addPart(node, entry, shown);
      for (const span of node.templateSpans) visit(span.expression, entry);
      return;
    }
    let inner = entry;
    if (ts.isPropertyAssignment(node)) {
      const pieces = new Set<ts.Node>();
      const shown = textsOf(node.initializer, pieces);
      const where = shown === undefined ? undefined : tableEntry(node);
      if (shown && where) {
        for (const text of shown) texts.push({ file, line: lineOf(node), language: where.language, key: where.key ?? "", text });
        inner = { language: where.language, key: where.key ?? "", pieces };
      }
    }
    ts.forEachChild(node, (child) => visit(child, inner));
  };
  visit(sf, undefined);
  return { literals, texts };
}

// ---- Rust

const TEST_PATH = /(^|\/)(tests|benches|examples)\//;

/** Whether a cfg predicate holds only when compiling tests: `test`, an `all(...)` with a part that
 *  does, or an `any(...)` whose parts all do. */
function requiresTest(predicate: string): boolean {
  const tokens = predicate.match(/"(?:\\.|[^"\\])*"|\w+|[(),=]/g) ?? [];
  let at = 0;
  const parse = (): boolean => {
    const name = tokens[at++];
    if (tokens[at] === "=") {
      at += 2;
      return false;
    }
    if (tokens[at] !== "(") return name === "test";
    at++;
    const parts: boolean[] = [];
    while (at < tokens.length && tokens[at] !== ")") {
      parts.push(parse());
      if (tokens[at] === ",") at++;
    }
    at++;
    if (name === "all") return parts.some(Boolean);
    return name === "any" && parts.length > 0 && parts.every(Boolean);
  };
  return parse();
}

/** A string's value as far as its characters go: Rust `\u{68cb}` or CSS `\68CB` read, other
 *  escapes left as written. */
function unescaped(body: string, language: "rust" | "css"): string {
  const escape = language === "rust" ? /\\(?:u\{([0-9a-fA-F]{1,6})\}|[\s\S])/g : /\\(?:([0-9a-fA-F]{1,6})\s?|[\s\S])/g;
  return body.replace(escape, (whole, hex: string | undefined) => {
    if (hex === undefined) return whole;
    const code = Number.parseInt(hex, 16);
    return code <= 0x10ffff ? String.fromCodePoint(code) : "\ufffd";
  });
}

/** The literals of a Rust file, and the out-of-line modules it declares test-only
 *  (`#[cfg(test)] mod tests;`). */
function rustText(file: string, source: string, testFile: boolean): { literals: Literal[]; testModules: string[] } {
  const literals: Literal[] = [];
  const testModules: string[] = [];
  let i = 0;
  let line = 1;
  let depth = 0; // braces
  let nesting = 0; // parentheses and brackets
  // Brace depths of the test-only blocks open here, and the nesting of a test attribute that waits
  // for the end of its item (a `;`, a `,` or the enclosing block's `}`) or its block (a `{`).
  const testBlocks: number[] = [];
  let pending: number | undefined;
  const advance = (count: number) => {
    for (let k = 0; k < count && i < source.length; k++) {
      if (source[i] === "\n") line++;
      i++;
    }
  };
  const push = (startLine: number, text: string, shown: string, test: boolean) =>
    literals.push({ file, line: startLine, text, shown, test, table: false });
  const inTest = () => testFile || pending !== undefined || testBlocks.length > 0;
  while (i < source.length) {
    const c = source[i];
    const next = source[i + 1];
    const before = source[i - 1] ?? "";
    if (c === "/" && next === "/") {
      while (i < source.length && source[i] !== "\n") i++;
      continue;
    }
    if (c === "/" && next === "*") {
      let level = 0;
      do {
        if (source[i] === "/" && source[i + 1] === "*") { level++; advance(2); }
        else if (source[i] === "*" && source[i + 1] === "/") { level--; advance(2); }
        else advance(1);
      } while (level > 0 && i < source.length);
      continue;
    }
    if (c === "#") {
      const attribute = /^#(!?)\[\s*(?:cfg\s*\(([^\]]*)\)|(test|[\w:]*::test))\s*\]/.exec(source.slice(i, i + 200));
      if (attribute && (attribute[3] !== undefined || requiresTest(attribute[2]))) {
        // An inner attribute makes its file, or the block it stands in, test-only.
        if (!attribute[1]) pending = nesting;
        else if (depth === 0) testFile = true;
        else testBlocks.push(depth);
      }
      advance(1);
      continue;
    }
    if (pending !== undefined && c === "m" && !/\w/.test(before)) {
      const module = /^mod\s+(\w+)\s*;/.exec(source.slice(i, i + 100));
      if (module) testModules.push(module[1]);
    }
    const raw = /^(?:b|c)?r(#*)"/.exec(source.slice(i, i + 40));
    if (raw && !/\w/.test(before)) {
      const startLine = line;
      const test = inTest();
      advance(raw[0].length);
      const end = source.indexOf(`"${raw[1]}`, i);
      const body = source.slice(i, end);
      advance(end - i + 1 + raw[1].length);
      push(startLine, body, body, test);
      continue;
    }
    if (c === '"' || ((c === "b" || c === "c") && next === '"' && !/\w/.test(before))) {
      const startLine = line;
      const test = inTest();
      advance(c === '"' ? 1 : 2);
      let body = "";
      while (i < source.length && source[i] !== '"') {
        if (source[i] === "\\") { body += source[i] + source[i + 1]; advance(2); }
        else { body += source[i]; advance(1); }
      }
      advance(1);
      push(startLine, body, unescaped(body, "rust"), test);
      continue;
    }
    if (c === "'") {
      const char = /^'(\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'/su.exec(source.slice(i, i + 16));
      if (char) {
        push(line, char[1], unescaped(char[1], "rust"), inTest());
        advance(char[0].length);
        continue;
      }
    }
    if (c === "(" || c === "[") nesting++;
    else if (c === ")" || c === "]") nesting--;
    else if (c === "{") {
      depth++;
      if (pending === nesting) {
        testBlocks.push(depth);
        pending = undefined;
      }
    } else if (c === "}") {
      if (testBlocks.at(-1) === depth) testBlocks.pop();
      depth--;
      pending = undefined;
    } else if ((c === ";" || c === ",") && pending === nesting) {
      pending = undefined;
    }
    advance(1);
  }
  return { literals, testModules };
}

// ---- HTML and CSS

function cssLiterals(file: string, source: string, offset = 0, whole = source): Literal[] {
  const literals: Literal[] = [];
  const blanked = source.replace(/\/\*[\s\S]*?\*\//g, (comment) => comment.replace(/[^\n]/g, " "));
  for (const match of blanked.matchAll(/"((?:\\.|[^"\\\n])*)"|'((?:\\.|[^'\\\n])*)'/g)) {
    const text = match[1] ?? match[2];
    literals.push({ file, line: lineAt(whole, offset + match.index), text, shown: unescaped(text, "css"), test: false, table: false });
  }
  return literals;
}

function htmlText(file: string, source: string): InterfaceText {
  const literals: Literal[] = [];
  const texts: TableText[] = [];
  const add = (offset: number, text: string) => {
    const shown = text.replace(/&#(?:[xX]([0-9a-fA-F]{1,6})|(\d{1,7}));?/g, (_, hex: string | undefined, decimal: string | undefined) => {
      const code = hex ? Number.parseInt(hex, 16) : Number(decimal);
      return code <= 0x10ffff ? String.fromCodePoint(code) : "\ufffd";
    });
    literals.push({ file, line: lineAt(source, offset), text, shown, test: false, table: false });
  };
  const blanked = source.replace(/<!--[\s\S]*?-->/g, (comment) => comment.replace(/[^\n]/g, " "));
  const lower = blanked.toLowerCase();
  const addTextNode = (from: number, to: number) => {
    const node = blanked.slice(from, to);
    if (node.trim()) add(from + node.search(/\S/), node.trim());
  };
  const tags = /<(\/?)([A-Za-z][\w-]*)((?:"[^"]*"|'[^']*'|[^'">])*)>/g;
  let at = 0;
  for (let tag = tags.exec(blanked); tag; tag = tags.exec(blanked)) {
    addTextNode(at, tag.index);
    for (const attribute of tag[3].matchAll(/[\w:-]+\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/g)) {
      add(tag.index, attribute[1] ?? attribute[2] ?? attribute[3]);
    }
    at = tags.lastIndex;
    const element = tag[2].toLowerCase();
    if (!tag[1] && (element === "script" || element === "style")) {
      const found = lower.indexOf(`</${element}`, at);
      const close = found < 0 ? source.length : found;
      const body = source.slice(at, close);
      if (element === "style") {
        literals.push(...cssLiterals(file, body, at, source));
      } else {
        const script = scriptText(file, body, lineAt(source, at));
        literals.push(...script.literals);
        texts.push(...script.texts);
      }
      at = tags.lastIndex = close;
    }
  }
  addTextNode(at, blanked.length);
  return { literals, texts };
}

// ---- Sources

// The catalog's root bundle ("") is its English text, which search also matches.
const CATALOG_LOCALES: Record<string, Language> = { "": "EnUs", zh_CN: "ZhCn", zh_TW: "ZhTw", en_US: "EnUs", ja_JP: "JaJp", ko: "KoKr", th_TH: "ThTh" };
const WEB_LANGUAGES: Record<string, Language> = { "zh-CN": "ZhCn", "zh-TW": "ZhTw", en: "EnUs", ja: "JaJp", ko: "KoKr", th: "ThTh" };

/** Every literal of the interface TypeScript and HTML pages, the Web Viewer page and the shell
 *  and core Rust, and every string of the five text sources in every interface language. Paths
 *  are relative to the checkout and use `/`. */
export function readInterfaceText(root: string): InterfaceText {
  const read = (path: string) => [relative(root, path).split(sep).join("/"), readFileSync(path, "utf8").replace(/\r\n/g, "\n")] as const;
  const literals: Literal[] = [];
  const texts: TableText[] = [];
  const add = (found: InterfaceText) => {
    literals.push(...found.literals);
    texts.push(...found.texts);
  };

  for (const path of [...files(join(root, "ui/src"), [".ts"]), ...files(join(root, "src-tauri/web"), [".js"])]) add(scriptText(...read(path)));
  for (const path of files(join(root, "src-tauri/web"), [".css"])) literals.push(...cssLiterals(...read(path)));
  const pages = [...files(join(root, "src-tauri/web"), [".html"]), ...readdirSync(join(root, "ui")).filter((name) => name.endsWith(".html")).map((name) => join(root, "ui", name))];
  for (const path of pages) add(htmlText(...read(path)));

  const testModules = new Set<string>();
  const rust = [...files(join(root, "src-tauri/src"), [".rs"]), ...files(join(root, "crates"), [".rs"])].map((path) => {
    const [file, source] = read(path);
    const found = rustText(file, source, TEST_PATH.test(file));
    // The modules a.rs declares live in a/; those of mod.rs, lib.rs or main.rs beside it.
    const base = /(^|\/)(mod|lib|main)\.rs$/.test(file) ? dirname(file) : file.slice(0, -".rs".length);
    for (const module of found.testModules) testModules.add(`${base}/${module}.rs`).add(`${base}/${module}/mod.rs`);
    return { file, literals: found.literals };
  });
  for (const { file, literals: found } of rust) {
    literals.push(...(testModules.has(file) ? found.map((literal) => ({ ...literal, test: true })) : found));
  }

  const readJson = (file: string) => JSON.parse(readFileSync(join(root, file), "utf8"));
  const addTables = (file: string, tables: Partial<Record<Language, Record<string, string>>>) => {
    for (const language of LANGUAGES) {
      for (const [key, text] of Object.entries(tables[language] ?? {})) texts.push({ file, language, key, text });
    }
  };
  for (const file of ["ui/src/i18n/javaStrings.json", "ui/src/i18n/productStrings.json"]) addTables(file, readJson(file).strings);
  const catalogFile = "crates/lizzie-core/src/function_search/catalog.json";
  for (const bundle of readJson(catalogFile).bundles as { locale: string; strings: Record<string, string> }[]) {
    const language = CATALOG_LOCALES[bundle.locale];
    if (language) addTables(catalogFile, { [language]: bundle.strings });
  }
  const webFile = "src-tauri/web/text.json";
  const web = readJson(webFile) as Record<string, Record<string, string>>;
  addTables(webFile, Object.fromEntries(Object.entries(web).map(([tag, table]) => [WEB_LANGUAGES[tag], table])));
  return { literals, texts };
}
