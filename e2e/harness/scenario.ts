// Declares a scenario: one node:test test that runs one fresh application session under the
// 90 s hard limit, records its result (PASS, FAIL, BLOCKED or SKIP) and cleans up after it.

import { readdirSync, rmSync, mkdirSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { test } from "node:test";
import { REPO } from "./assets.ts";
import { Blocked, RESULT_FILE, type ScenarioResult, type Status } from "./results.ts";
import { Session, type SessionOptions } from "./session.ts";

/** A scenario's hard limit, launch and cleanup included. */
export const HARD_LIMIT_MS = 90_000;
/** Cleanup after the hard limit: stopping processes and keeping evidence. */
const CLEANUP_MS = 20_000;

export interface ScenarioOptions extends SessionOptions {
  /** A flaky scenario kept out of runs until fixed: why, and the issue tracking it. It is
   *  reported as SKIP; quarantined scenarios stay in the source. */
  quarantine?: { reason: string; link: string };
}

/** The scenario's directory name under the evidence root. */
function slug(name: string): string {
  return name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
}

function writeResult(dir: string, result: ScenarioResult): void {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, RESULT_FILE), `${JSON.stringify(result, null, 2)}\n`);
}

export function scenario(name: string, options: ScenarioOptions, body: (s: Session) => Promise<void>): void {
  const root = process.env.E2E_EVIDENCE_DIR;
  if (!root) throw new Error("E2E_EVIDENCE_DIR is not set: run the scenarios through npm run e2e");
  const dir = join(root, slug(name));
  const file = relative(REPO, process.argv[1] ?? "");
  const base = { scenario: name, file, link: null, durationMs: 0, pageErrors: null, residualProcesses: [], evidence: [] };

  if (options.quarantine) {
    const { reason, link } = options.quarantine;
    test(name, { skip: `quarantined: ${reason} (${link})` }, () => {});
    const pattern = process.env.E2E_TEST_NAME_PATTERN;
    if (!pattern || new RegExp(pattern).test(name)) writeResult(dir, { ...base, status: "SKIP", reason, link });
    return;
  }

  test(name, { timeout: HARD_LIMIT_MS + CLEANUP_MS }, async () => {
    const started = Date.now();
    const session = new Session(dir, started + HARD_LIMIT_MS, options);
    let status: Status = "PASS";
    let reason: string | null = null;
    const run = (async () => {
      await session.launch();
      await body(session);
      // The page errors as they stand at the end, read after the last step.
      await session.ui();
    })();
    // The body keeps running past the limit until its next wait notices the session closed.
    run.catch(() => {});
    const limit = Promise.withResolvers<never>();
    const timer = setTimeout(() => limit.reject(new Error(`exceeded the ${HARD_LIMIT_MS / 1000} s scenario limit`)), HARD_LIMIT_MS);
    try {
      await Promise.race([run, limit.promise]);
    } catch (e) {
      status = e instanceof Blocked ? "BLOCKED" : "FAIL";
      reason = e instanceof Error ? e.message : String(e);
    } finally {
      clearTimeout(timer);
    }
    const residual = await session.close(status !== "PASS");
    if (residual.length && status === "PASS") {
      status = "FAIL";
      reason = `processes left after cleanup: ${residual.join(", ")}`;
    }
    // A passing scenario keeps only its result; a failing one its whole directory.
    if (status === "PASS") for (const entry of readdirSync(dir)) rmSync(join(dir, entry), { recursive: true, force: true });
    const evidence = status === "PASS" ? [] : readdirSync(dir).sort();
    writeResult(dir, { ...base, status, reason, durationMs: Date.now() - started, pageErrors: session.pageErrors, residualProcesses: residual, evidence });
    if (status !== "PASS") throw new Error(`${status}: ${reason}`);
  });
}
