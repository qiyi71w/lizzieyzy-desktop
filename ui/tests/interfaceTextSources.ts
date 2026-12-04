// Reads the interface text of a checkout for interfaceText.test.ts: the string literals of the
// interface TypeScript and HTML pages, the shell and core Rust and the Web Viewer page, and every
// string of the five text sources (Java strings, product strings, the modules' registerProduct
// tables, the function search catalog and the Web Viewer table), each with where it stands.
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import ts from "typescript";

export const LANGUAGES = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const;
export type Language = (typeof LANGUAGES)[number];
const isLanguage = (name: string): name is Language => (LANGUAGES as readonly string[]).includes(name);

/** A string literal in code. `text` is the literal as written between its quotes (the form the
 *  kept list uses); `shown` is its value, escapes read and a template's ${...} parts left out.
 *  `test` marks test code and test data; `language` marks a literal inside a language table (a
 *  property named after a language), with the key it is the text of. */
export interface Literal {
  file: string;
  line: number;
  text: string;
  shown: string;
  test: boolean;
  language?: Language;
  key?: string;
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

/** The language table a literal belongs to: its nearest enclosing property named after a
 *  language, and the property under it that holds the literal. */
function tableOf(node: ts.Node): { language: Language; key?: string } | undefined {
  let key: string | undefined;
  for (let parent = node.parent; parent; parent = parent.parent) {
    if (!ts.isPropertyAssignment(parent)) continue;
    const name = propertyName(parent);
    if (name !== undefined && isLanguage(name)) return { language: name, key };
    key ??= name;
  }
  return undefined;
}

function scriptLiterals(file: string, source: string, firstLine = 1): Literal[] {
  const sf = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true);
  const found: Literal[] = [];
  const add = (node: ts.Node, shown: string) => {
    const table = tableOf(node);
    // A quoted key of a language table names a string; it is not one.
    if (table && ts.isPropertyAssignment(node.parent) && node.parent.name === node) return;
    const line = sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + firstLine;
    const text = ts.isRegularExpressionLiteral(node) ? node.text : node.getText(sf).slice(1, -1);
    found.push({ file, line, text, shown, test: false, ...table });
  };
  const visit = (node: ts.Node): void => {
    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node) || ts.isRegularExpressionLiteral(node)) {
      add(node, node.text);
    } else if (ts.isTemplateExpression(node)) {
      // One literal for the whole template; the literals inside its ${...} parts count on their own.
      add(node, node.head.text + node.templateSpans.map((span) => "${…}" + span.literal.text).join(""));
      for (const span of node.templateSpans) visit(span.expression);
      return;
    }
    ts.forEachChild(node, visit);
  };
  visit(sf);
  return found;
}

// ---- Rust

const TEST_PATH = /(^|\/)(tests|benches|examples)\//;

/** Whether a #[cfg(...)] predicate holds only in test builds. */
function testOnly(predicate: string): boolean {
  const withoutNegations = predicate.replace(/not\s*\(\s*test\s*\)/g, "");
  return /\btest\b/.test(withoutNegations) && !/^\s*any\s*\(/.test(predicate);
}

function rustLiterals(file: string, source: string, testFile: boolean): Literal[] {
  const found: Literal[] = [];
  let i = 0;
  let line = 1;
  let depth = 0;
  // Brace depths at which a test-only item opened, and whether a test attribute waits for its item.
  const testItems: number[] = [];
  let pendingTest = false;
  const advance = (count: number) => {
    for (let k = 0; k < count && i < source.length; k++) {
      if (source[i] === "\n") line++;
      i++;
    }
  };
  const inTest = () => testFile || pendingTest || testItems.length > 0;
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
    if (c === "#" && next === "[") {
      const attribute = /^#\[\s*(cfg\s*\(([^\]]*)\)|test|[\w:]*::test)\s*\]/.exec(source.slice(i, i + 200));
      if (attribute && (attribute[2] === undefined || testOnly(attribute[2]))) pendingTest = true;
      advance(2);
      continue;
    }
    const raw = /^(?:b|c)?r(#*)"/.exec(source.slice(i, i + 40));
    if (raw && !/[\w]/.test(before)) {
      const startLine = line;
      const test = inTest();
      advance(raw[0].length);
      const end = source.indexOf(`"${raw[1]}`, i);
      const body = source.slice(i, end);
      advance(end - i + 1 + raw[1].length);
      found.push({ file, line: startLine, text: body, shown: body, test });
      continue;
    }
    if (c === '"' || ((c === "b" || c === "c") && next === '"' && !/[\w]/.test(before))) {
      const startLine = line;
      const test = inTest();
      advance(c === '"' ? 1 : 2);
      let body = "";
      while (i < source.length && source[i] !== '"') {
        if (source[i] === "\\") { body += source[i] + source[i + 1]; advance(2); }
        else { body += source[i]; advance(1); }
      }
      advance(1);
      found.push({ file, line: startLine, text: body, shown: body, test });
      continue;
    }
    if (c === "'") {
      const char = /^'(\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'/su.exec(source.slice(i, i + 16));
      if (char) {
        found.push({ file, line, text: char[1], shown: char[1], test: inTest() });
        advance(char[0].length);
        continue;
      }
    }
    if (c === "{") {
      depth++;
      if (pendingTest) { testItems.push(depth); pendingTest = false; }
    } else if (c === "}") {
      if (testItems.at(-1) === depth) testItems.pop();
      depth--;
    } else if (c === ";" && pendingTest) {
      pendingTest = false;
    }
    advance(1);
  }
  return found;
}

// ---- HTML and CSS

function cssLiterals(file: string, source: string, offset = 0, whole = source): Literal[] {
  const found: Literal[] = [];
  const blanked = source.replace(/\/\*[\s\S]*?\*\//g, (comment) => comment.replace(/[^\n]/g, " "));
  for (const match of blanked.matchAll(/"((?:\\.|[^"\\\n])*)"|'((?:\\.|[^'\\\n])*)'/g)) {
    const text = match[1] ?? match[2];
    found.push({ file, line: lineAt(whole, offset + match.index), text, shown: text, test: false });
  }
  return found;
}

function htmlLiterals(file: string, source: string): Literal[] {
  const found: Literal[] = [];
  const blanked = source.replace(/<!--[\s\S]*?-->/g, (comment) => comment.replace(/[^\n]/g, " "));
  const tags = /<(\/?)([A-Za-z][\w-]*)((?:"[^"]*"|'[^']*'|[^'">])*)>/g;
  let at = 0;
  for (let tag = tags.exec(blanked); tag; tag = tags.exec(blanked)) {
    const textNode = blanked.slice(at, tag.index);
    const text = textNode.trim();
    if (text) found.push({ file, line: lineAt(source, at + textNode.search(/\S/)), text, shown: text, test: false });
    for (const attribute of tag[3].matchAll(/[\w:-]+\s*=\s*(?:"([^"]*)"|'([^']*)')/g)) {
      const value = attribute[1] ?? attribute[2];
      found.push({ file, line: lineAt(source, tag.index), text: value, shown: value, test: false });
    }
    at = tags.lastIndex;
    const element = tag[2].toLowerCase();
    if (!tag[1] && (element === "script" || element === "style")) {
      const close = blanked.indexOf(`</${element}`, at);
      const body = source.slice(at, close);
      found.push(
        ...(element === "script"
          ? scriptLiterals(file, body, lineAt(source, at))
          : cssLiterals(file, body, at, source)),
      );
      at = tags.lastIndex = close;
    }
  }
  return found;
}

// ---- Sources

/** Every string literal of the interface TypeScript, the Web Viewer page and the interface's HTML
 *  pages, and the shell and core Rust, with paths relative to the checkout. */
export function codeLiterals(root: string): Literal[] {
  const read = (path: string) => [relative(root, path), readFileSync(path, "utf8")] as const;
  const literals: Literal[] = [];
  for (const path of files(join(root, "ui/src"), [".ts"])) literals.push(...scriptLiterals(...read(path)));
  for (const path of files(join(root, "src-tauri/web"), [".js"])) literals.push(...scriptLiterals(...read(path)));
  for (const path of files(join(root, "src-tauri/web"), [".css"])) literals.push(...cssLiterals(...read(path)));
  const pages = [...files(join(root, "src-tauri/web"), [".html"]), ...readdirSync(join(root, "ui")).filter((name) => name.endsWith(".html")).map((name) => join(root, "ui", name))];
  for (const path of pages) literals.push(...htmlLiterals(...read(path)));
  const rust = [...files(join(root, "src-tauri/src"), [".rs"]), ...files(join(root, "crates"), [".rs"])].map(read);
  // The files of test-only modules declared out of line: `#[cfg(test)] mod tests;`.
  const testModules = new Set<string>();
  for (const [file, source] of rust) {
    const base = /(^|\/)(mod|lib|main)\.rs$/.test(file) ? dirname(file) : file.slice(0, -".rs".length);
    for (const module of source.matchAll(/#\[\s*cfg\s*\(([^\]]*)\)\s*\]\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;/g)) {
      if (testOnly(module[1])) testModules.add(`${base}/${module[2]}.rs`).add(`${base}/${module[2]}/mod.rs`);
    }
  }
  for (const [file, source] of rust) literals.push(...rustLiterals(file, source, TEST_PATH.test(file) || testModules.has(file)));
  return literals;
}

const CATALOG_LOCALES: Record<string, Language> = { zh_CN: "ZhCn", zh_TW: "ZhTw", en_US: "EnUs", ja_JP: "JaJp", ko: "KoKr", th_TH: "ThTh" };
const WEB_LANGUAGES: Record<string, Language> = { "zh-CN": "ZhCn", "zh-TW": "ZhTw", en: "EnUs", ja: "JaJp", ko: "KoKr", th: "ThTh" };

/** Every string of the six text tables in every interface language. */
export function tableTexts(root: string, literals: Literal[]): TableText[] {
  const texts: TableText[] = [];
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
  for (const literal of literals) {
    if (literal.language && literal.file.startsWith("ui/src/")) {
      texts.push({ file: literal.file, line: literal.line, language: literal.language, key: literal.key ?? "", text: literal.shown });
    }
  }
  return texts;
}
