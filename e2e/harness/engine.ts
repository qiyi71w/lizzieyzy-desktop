// The configured engines as scenarios see them: an entry ready in front, selected by its id, and
// what the engines received. KataGo logs every GTP command it reads as a `Controller:` line
// (logAllGTPCommunication, on in the scenario's configuration) into the scenario's own log
// folder, one file per engine process.

import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { Observation, Session } from "./session.ts";

const CONTROLLER = /: Controller: (?:\d+ )?(.*)$/;

/** The id of the entry `index` of the configured engine list. */
export function entryId(o: Observation, index: number | null | undefined): string | undefined {
  return index == null ? undefined : o.view.settings.engine.engines[index]?.id;
}

/** Waits until the entry `id` is the engine in front and ready (it starts with the application). */
export function engineReady(s: Session, id: string): Promise<Observation> {
  return s.waitFor(`engine entry ${id} ready in front`, (o) => o.view.engine.foreground?.ready && entryId(o, o.view.engine.foreground.index) === id && o, 60_000);
}

/** The GTP commands this scenario's engines received so far, without their ids, file by file
 *  (each engine's in its order). */
export function gtpCommands(s: Session): string[] {
  const dir = join(s.dir, "gtp-logs");
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((f) => f.endsWith(".log"))
    .sort()
    .flatMap((f) => readFileSync(join(dir, f), "utf8").split("\n"))
    .flatMap((line) => CONTROLLER.exec(line)?.[1].trim() ?? []);
}

/** Waits until a command this scenario's engines received satisfies `match`; returns it. */
export function receivedCommand(s: Session, what: string, match: (command: string) => boolean, timeoutMs?: number): Promise<string> {
  return s.until(`the engine received ${what}`, async () => gtpCommands(s).find(match), timeoutMs);
}
