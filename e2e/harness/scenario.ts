// Declares a scenario: one node:test test that runs one fresh application session within the
// 90 s hard limit, records its result (PASS, FAIL, BLOCKED or SKIP) and cleans up after it.

import { readFileSync, readdirSync, rmSync, mkdirSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { test } from "node:test";
import { REPO } from "./assets.ts";
import { Blocked, RESULT_FILE, type ScenarioResult, type Status } from "./results.ts";
import { Session, type SessionOptions } from "./session.ts";
import { checkFrames } from "./windowFrame.ts";

/** A scenario's whole budget: launch, steps, failure evidence and cleanup. */
export const HARD_LIMIT_MS = 90_000;
/** Kept back from the steps for the failure evidence (screenshots, last view and report). */
const EVIDENCE_MS = 8_000;
/** Kept back at the end for stopping the scenario's processes (2 s grace, then SIGKILL). */
const STOP_MS = 4_000;
/** node:test's own limit, a backstop beyond the budget. */
const BACKSTOP_MS = HARD_LIMIT_MS + 10_000;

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

  test(name, { timeout: BACKSTOP_MS }, async () => {
    const started = Date.now();
    const stepsUntil = started + HARD_LIMIT_MS - EVIDENCE_MS - STOP_MS;
    const session = new Session(dir, stepsUntil, options);
    let status: Status = "PASS";
    let reason: string | null = null;
    let residual: string[] = [];
    try {
      const run = (async () => {
        await session.launch();
        await body(session);
        // The page errors as they stand at the end, read after the last step; a scenario that
        // ends with the application's own exit (`appEnded`) read them last before it.
        if (!session.ended) await session.ui();
        checkFrames(readFileSync(join(dir, "frames.jsonl"), "utf8"), "linux");
      })();
      // The steps may keep running past their time until their next wait notices the session
      // closed; what they do then no longer counts.
      run.catch(() => {});
      const limit = Promise.withResolvers<never>();
      const stepsMs = stepsUntil - started;
      const timer = setTimeout(() => limit.reject(new Error(`the steps exceeded their ${stepsMs / 1000} s of the ${HARD_LIMIT_MS / 1000} s scenario limit`)), stepsMs);
      try {
        await Promise.race([run, limit.promise]);
      } catch (e) {
        status = e instanceof Blocked ? "BLOCKED" : "FAIL";
        reason = e instanceof Error ? e.message : String(e);
      } finally {
        clearTimeout(timer);
      }
      residual = await session.close(status !== "PASS", started + HARD_LIMIT_MS - STOP_MS);
      if (residual.length && status === "PASS") {
        status = "FAIL";
        reason = `processes left after cleanup: ${residual.join(", ")}`;
      }
    } catch (e) {
      if (status === "PASS") status = "FAIL";
      reason = `${reason ? `${reason}; ` : ""}cleanup failed: ${e instanceof Error ? e.message : String(e)}`;
    } finally {
      // A passing scenario keeps only its result; a failing one its whole directory.
      if (status === "PASS") for (const entry of readdirSync(dir)) rmSync(join(dir, entry), { recursive: true, force: true });
      const evidence = status === "PASS" ? [] : readdirSync(dir).sort();
      writeResult(dir, { ...base, status, reason, durationMs: Date.now() - started, pageErrors: session.pageErrors, residualProcesses: residual, evidence });
    }
    if (status !== "PASS") throw new Error(`${status}: ${reason}`);
  });
}
