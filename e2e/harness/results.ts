// Scenario results: what each scenario process writes and what the runner reads back.

/** PASS and SKIP pass the run; FAIL (the product) and BLOCKED (the environment) fail it. */
export type Status = "PASS" | "FAIL" | "BLOCKED" | "SKIP";

/** The page's error counts from its `ui` report (acceptance builds only). */
export interface PageErrors {
  uncaught: number;
  rejectedInvokes: number;
  recent: { kind: string; text: string }[];
}

export interface ScenarioResult {
  scenario: string;
  /** The scenario's test file, relative to the repository. */
  file: string;
  status: Status;
  /** Why it failed, was blocked or is quarantined; null for a pass. */
  reason: string | null;
  /** A quarantined scenario's issue link. */
  link: string | null;
  durationMs: number;
  /** The last page error counts read, or null when no page report was read. */
  pageErrors: PageErrors | null;
  /** Processes of the scenario still alive after its cleanup (`<pid> <name>`). */
  residualProcesses: string[];
  /** Evidence files kept in the scenario's directory. */
  evidence: string[];
}

export const RESULT_FILE = "result.json";

/** The environment cannot run the scenario (assets, display, window manager, tools). */
export class Blocked extends Error {
  override name = "Blocked";
}
