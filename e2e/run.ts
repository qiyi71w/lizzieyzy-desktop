// End-to-end smoke entry: npm run e2e -- --binary <acceptance build> [--test-name-pattern <regex>]
//
// Prepares and verifies the engine assets, runs the scenarios (two at a time, each in its own
// process with its own display), then prints each scenario's result and duration, also to the
// GitHub job summary when there is one. Exits non-zero when any scenario failed or was blocked.

import { spawn } from "node:child_process";
import { appendFileSync, existsSync, mkdtempSync, readdirSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { prepareAssets, REPO } from "./harness/assets.ts";
import { Blocked, RESULT_FILE, type ScenarioResult } from "./harness/results.ts";

const { values } = parseArgs({
  options: {
    binary: { type: "string" },
    "test-name-pattern": { type: "string" },
  },
});
if (!values.binary) {
  console.error("usage: npm run e2e -- --binary <path to an acceptance build> [--test-name-pattern <regex>]");
  process.exit(2);
}
const binary = resolve(values.binary);
if (!existsSync(binary)) {
  console.error(`no such program: ${binary}`);
  process.exit(2);
}
const pattern = values["test-name-pattern"];

// Evidence never goes into the repository: the runner's temporary folder on CI, else the system's.
const evidence = mkdtempSync(join(process.env.RUNNER_TEMP ?? tmpdir(), "lizzieyzy-e2e-"));
console.log(`evidence: ${evidence}`);

const env: NodeJS.ProcessEnv = { ...process.env, E2E_BINARY: binary, E2E_EVIDENCE_DIR: evidence };
if (pattern) env.E2E_TEST_NAME_PATTERN = pattern;
try {
  env.E2E_ASSETS = JSON.stringify(await prepareAssets((line) => console.log(`assets: ${line}`)));
} catch (e) {
  if (!(e instanceof Blocked)) throw e;
  // Scenarios that need the engine report BLOCKED; the others still run.
  console.log(`assets: BLOCKED: ${e.message}`);
  env.E2E_ASSETS_BLOCKED = e.message;
}

const scenarios = join(REPO, "e2e", "scenarios");
const files = readdirSync(scenarios).filter((f) => f.endsWith(".test.ts")).sort().map((f) => join(scenarios, f));
const args = ["--test", "--test-concurrency=2", "--test-reporter=spec", ...(pattern ? [`--test-name-pattern=${pattern}`] : []), ...files];
const code = await new Promise<number>((done) => spawn(process.execPath, args, { cwd: REPO, env, stdio: "inherit" }).on("exit", (c) => done(c ?? 1)));

const results: ScenarioResult[] = readdirSync(evidence, { withFileTypes: true })
  .filter((d) => d.isDirectory() && existsSync(join(evidence, d.name, RESULT_FILE)))
  .map((d) => JSON.parse(readFileSync(join(evidence, d.name, RESULT_FILE), "utf8")) as ScenarioResult)
  .sort((a, b) => a.scenario.localeCompare(b.scenario));

const seconds = (ms: number) => `${(ms / 1000).toFixed(1)} s`;
const rows = results.map((r) => `| ${r.scenario} | ${r.status} | ${seconds(r.durationMs)} | ${(r.reason ?? "").replace(/\|/g, "\\|").replace(/\n/g, " ").slice(0, 300)}${r.link ? ` (${r.link})` : ""} |`);
const lines = ["## End-to-end smoke tests", "", "| Scenario | Result | Duration | Note |", "| --- | --- | --- | --- |", ...rows];
// Blocked assets fail the run even when no selected scenario needed the engine.
if (env.E2E_ASSETS_BLOCKED) lines.push("", `Engine assets BLOCKED: ${env.E2E_ASSETS_BLOCKED}`);
const failed = results.filter((r) => r.status === "FAIL" || r.status === "BLOCKED");
// A test file that crashed before recording its scenario leaves only the test runner's failure.
const unrecorded = code !== 0 && failed.length === 0;
if (unrecorded) lines.push("", "The test runner failed without a scenario result; see the job log.");
if (failed.length || unrecorded || env.E2E_ASSETS_BLOCKED) lines.push("", "Evidence is kept in the run's artifact.");
console.log(`\n${lines.join("\n")}\n`);
console.log(`results and evidence: ${evidence}`);
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${lines.join("\n")}\n`);
if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `evidence=${evidence}\n`);
process.exitCode = failed.length || code !== 0 || env.E2E_ASSETS_BLOCKED ? 1 : 0;
