// Interface text rules (docs/localization.md, "Checking interface text"): code shows no Chinese of
// its own outside the language tables and the kept data in keptChinese.json, and no language uses a
// spelling or a typo the terminology data (ui/src/i18n/terminology.json) rules out.
// Run with `npm test`.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { LANGUAGES, readInterfaceText, type Language, type Literal } from "./interfaceTextSources.ts";

const ROOT = fileURLToPath(new URL("../..", import.meta.url));
const KEPT_FILE = "ui/tests/keptChinese.json";
const TERMINOLOGY_FILE = "ui/src/i18n/terminology.json";
const HAN = /\p{Script=Han}/u;

interface Rule { pattern: string; replacement: string; term?: string; note?: string; exceptKeys?: string[] }
interface Terminology { languages: Record<Language, { forbidden: Rule[]; typos: Rule[] }> }
interface Kept { groups: { reason?: string; literals: Record<string, string[]> }[] }

const { literals, texts } = readInterfaceText(ROOT);
const terminology = JSON.parse(readFileSync(new URL(`../../${TERMINOLOGY_FILE}`, import.meta.url), "utf8")) as Terminology;

function report(title: string, problems: string[]): void {
  if (problems.length) assert.fail(`${title}: ${problems.length}\n\n${problems.join("\n\n")}\n`);
}

test("code shows no Chinese of its own: interface text comes from the language tables, and kept Chinese data is listed with its reason", () => {
  const kept = JSON.parse(readFileSync(new URL(`../../${KEPT_FILE}`, import.meta.url), "utf8")) as Kept;
  const keptTexts = new Map<string, Set<string>>();
  const problems: string[] = [];
  for (const [index, group] of kept.groups.entries()) {
    if (!group.reason?.trim()) {
      problems.push(`${KEPT_FILE}  rule: kept Chinese without a reason\n  group ${index + 1}: ${Object.keys(group.literals).join(", ")}\n  Fix: give the group a "reason" saying why its text stays as it is.`);
    }
    for (const [file, list] of Object.entries(group.literals)) {
      const set = keptTexts.get(file) ?? new Set();
      for (const text of list) set.add(text);
      keptTexts.set(file, set);
    }
  }
  const chinese = literals.filter((literal) => !literal.test && !literal.table && HAN.test(literal.shown));
  for (const literal of chinese.filter((literal: Literal) => !keptTexts.get(literal.file)?.has(literal.text))) {
    problems.push(
      `${literal.file}:${literal.line}  rule: Chinese text in code\n  ${JSON.stringify(literal.text)}\n` +
      `  Fix: if the interface shows this text, take it from a language table in every language (a Java key\n` +
      `  through t(), or a product string in productStrings.json or the module's registerProduct table, read\n` +
      `  through product()). If it is data the interface never translates (it matches engine or server\n` +
      `  output, or is a saved configuration value), add ${JSON.stringify(literal.text)} under\n` +
      `  ${JSON.stringify(literal.file)} in ${KEPT_FILE}, in the group whose reason fits or in a new group\n` +
      `  that gives the reason.`,
    );
  }
  for (const [file, list] of keptTexts) {
    for (const text of list) {
      if (!chinese.some((literal) => literal.file === file && literal.text === text)) {
        problems.push(`${KEPT_FILE}  rule: kept Chinese that the code no longer has\n  ${JSON.stringify(file)}: ${JSON.stringify(text)}\n  Fix: remove the entry.`);
      }
    }
  }
  report("Chinese text in code", problems);
});

/** Each string that breaks one of its language's rules of a kind. Only forbidden spellings take
 *  exceptions (`exceptKeys`); a typo is always wrong. */
function breaches(kind: "forbidden" | "typos"): string[] {
  const problems: string[] = [];
  for (const language of LANGUAGES) {
    for (const rule of terminology.languages[language][kind]) {
      const pattern = new RegExp(rule.pattern, "u");
      for (const text of texts) {
        if (text.language !== language || (kind === "forbidden" && rule.exceptKeys?.includes(text.key))) continue;
        const match = pattern.exec(text.text);
        if (!match) continue;
        const from = Math.max(0, match.index - 20);
        const context = text.text.slice(from, match.index + match[0].length + 20).replace(/\s+/g, " ");
        const name = kind === "forbidden" ? `forbidden spelling${rule.term ? ` of the term "${rule.term}"` : ""}` : "known typo";
        const place = `${text.file}${text.line === undefined ? "" : `:${text.line}`}  ${text.language} ${JSON.stringify(text.key)}`;
        const change = text.file === "ui/src/i18n/javaStrings.json"
          ? "change it through the language's CORRECTIONS in tools/extract_java_strings.py and rerun the extraction"
          : `change it in ${text.file}`;
        const exception = kind === "forbidden"
          ? ` If the spelling is right in this\n  string, add ${JSON.stringify(text.key)} to the rule's exceptKeys in ${TERMINOLOGY_FILE}.`
          : "";
        problems.push(
          `${place}  rule: ${name} /${rule.pattern}/${rule.note ? ` (${rule.note})` : ""}\n  …${context}…\n` +
          `  Fix: write ${JSON.stringify(rule.replacement)} instead: ${change}.${exception}`,
        );
      }
    }
  }
  return problems;
}

test("no language uses a spelling the terminology data forbids", () => {
  report("Forbidden spellings", breaches("forbidden"));
});

test("no language has a known typo", () => {
  report("Known typos", breaches("typos"));
});
