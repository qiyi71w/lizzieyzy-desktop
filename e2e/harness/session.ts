// One scenario's run: a fresh acceptance build on its own display, with its own HOME, runtime
// directory and loopback channel port, observed through the channel and driven through `Input`.

import { type ChildProcess, execFile, spawn } from "node:child_process";
import { copyFileSync, mkdirSync, openSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { basename, join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { promisify } from "node:util";
import type { Command, WorkbenchView } from "../../ui/src/contract/generated.ts";
import type { EngineAssets } from "./assets.ts";
import { REPO } from "./assets.ts";
import { Channel, type WindowInfo } from "./channel.ts";
import { type Display, missingTools, startDisplay } from "./display.ts";
import { type Input, XDisplay, type XWindow, XdotoolInput } from "./input.ts";
import { stopOwned } from "./processes.ts";
import type { UiReport } from "./report.ts";
import { Blocked, type PageErrors } from "./results.ts";

/** The application identifier of source builds (src-tauri/tauri.conf.json): its settings folder. */
const APP_ID = "cn.lizzieyzy.desktop";
/** The engine entry KataGo scenarios configure; they select it by this id. */
export const ENGINE_ID = "e2e-katago";
/** KataGo search threads: two scenarios share a 4-core runner. */
const SEARCH_THREADS = 2;
const POLL_MS = 200;
const DEFAULT_WAIT_MS = 15_000;

export interface Observation {
  view: WorkbenchView;
  ui: UiReport;
}

export interface SessionOptions {
  /** Configure the official KataGo as the default engine entry (`ENGINE_ID`). */
  engine?: boolean;
  /** With `engine`: further entries of the same KataGo after the default one, each with its own
   *  id and name; scenarios select them by id. */
  moreEngines?: { id: string; name: string }[];
}

/** What the runner hands each scenario process (e2e/run.ts). */
function runnerEnv(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`${name} is not set: run the scenarios through npm run e2e`);
  return value;
}

function freePort(): Promise<number> {
  const { promise, resolve, reject } = Promise.withResolvers<number>();
  const server = createServer();
  server.once("error", reject);
  server.listen(0, "127.0.0.1", () => {
    const { port } = server.address() as { port: number };
    server.close(() => resolve(port));
  });
  return promise;
}

export class ScenarioFailure extends Error {
  override name = "ScenarioFailure";
}

export class Session {
  readonly dir: string;
  readonly home: string;
  readonly deadline: number;
  #options: SessionOptions;
  #display: Display | null = null;
  /** The display being started, so that a cleanup during the start still stops it. */
  #displayStart: Promise<Display> | null = null;
  #x: XDisplay | null = null;
  #app: ChildProcess | null = null;
  #appExit: string | null = null;
  #main: string | null = null;
  #channel: Channel | null = null;
  #input: XdotoolInput | null = null;
  #last: Partial<Observation> = {};
  #closed = false;

  constructor(dir: string, deadline: number, options: SessionOptions) {
    this.dir = dir;
    this.home = join(dir, "home");
    this.deadline = deadline;
    this.#options = options;
    mkdirSync(dir, { recursive: false });
  }

  /** The page errors last read from the page report. */
  get pageErrors(): PageErrors | null {
    return this.#last.ui?.pageErrors ?? null;
  }

  get input(): Input {
    if (!this.#input) throw new Error("the application has not started");
    return this.#input;
  }

  /** Prepares HOME (settings, engine configuration), the display, and starts the application
   *  until its main window shows and its channel answers. */
  async launch(): Promise<void> {
    const missing = missingTools();
    if (missing.length) throw new Blocked(`missing programs: ${missing.join(", ")}`);
    const settings: Record<string, unknown> = {};
    if (this.#options.engine) {
      const entry = this.#engineEntry();
      const more = (this.#options.moreEngines ?? []).map(({ id, name }) => ({ ...entry, id, name, isDefault: false }));
      settings.engine = { engines: [entry, ...more], startup: "Default" };
    }
    // Any settings file counts as a returning user: the first-use guide stays closed.
    const config = join(this.home, ".config", APP_ID);
    mkdirSync(config, { recursive: true });
    writeFileSync(join(config, "config.json"), `${JSON.stringify(settings, null, 2)}\n`);
    const runtime = join(this.dir, "runtime");
    mkdirSync(runtime, { mode: 0o700 });

    this.#displayStart = startDisplay(this.dir, this.deadline);
    this.#display = await this.#displayStart;
    this.#x = new XDisplay(this.#display.name);
    await this.#x.prime();

    const port = await freePort();
    const env: NodeJS.ProcessEnv = {};
    for (const [k, v] of Object.entries(process.env)) {
      if (!/^(E2E_|LIZZIEYZY_|WAYLAND_|DBUS_|XDG_|LC_|LANGUAGE$|PULSE_SERVER$|DISPLAY$)/.test(k)) env[k] = v;
    }
    Object.assign(env, {
      HOME: this.home,
      XDG_CONFIG_HOME: join(this.home, ".config"),
      XDG_DATA_HOME: join(this.home, ".local", "share"),
      XDG_CACHE_HOME: join(this.home, ".cache"),
      XDG_STATE_HOME: join(this.home, ".local", "state"),
      XDG_RUNTIME_DIR: runtime,
      DISPLAY: this.#display.name,
      GDK_BACKEND: "x11",
      LANG: "C.UTF-8",
      NO_AT_BRIDGE: "1",
      WEBKIT_DISABLE_COMPOSITING_MODE: "1",
      LIZZIEYZY_TAURI_ACCEPTANCE_PORT: String(port),
    });
    // A scenario that ran out of time while starting has been cleaned up: start nothing more.
    if (this.#closed) throw new Error("the scenario has ended");
    const app = spawn(runnerEnv("E2E_BINARY"), [], {
      cwd: this.dir,
      env,
      detached: true,
      stdio: ["ignore", openSync(join(this.dir, "app.stdout.log"), "w"), openSync(join(this.dir, "app.stderr.log"), "w")],
    });
    this.#app = app;
    app.once("exit", (code, signal) => (this.#appExit = signal ? `signal ${signal}` : `exit code ${code}`));
    app.once("error", (e) => (this.#appExit = e.message));

    const main = await this.until("the main window shows", async () => {
      if (this.#appExit) throw new ScenarioFailure(`the application ended before its window showed (${this.#appExit})`);
      return (await this.#x!.windowsOf(app.pid!)).find((w) => w.w >= 800);
    }, 60_000);
    this.#main = main.id;
    this.#channel = await Channel.open(port, Math.min(this.deadline, Date.now() + 30_000));
    if (this.#closed) {
      this.#channel.close();
      throw new Error("the scenario has ended");
    }
    this.#input = new XdotoolInput(this.#x, app.pid!, () => this.#mainWindow(), () => this.ui(), (what, probe, ms) => this.until(what, probe, ms));
    await this.waitFor("the first view reaches the page", (o) => o.ui.view !== null);
    await this.#x.activate(main.id);
  }

  #engineEntry(): object {
    const assets = process.env.E2E_ASSETS;
    if (!assets) throw new Blocked(`engine assets unavailable: ${process.env.E2E_ASSETS_BLOCKED ?? "not prepared"}`);
    const engine = JSON.parse(assets) as EngineAssets;
    const logs = join(this.dir, "gtp-logs");
    mkdirSync(logs);
    // KataGo's example GTP configuration with this scenario's log folder and thread count.
    const cfg = readFileSync(engine.gtpExample, "utf8")
      .replace(/^logDir = .*$/m, `logDir = ${logs}`)
      .replace(/^logSearchInfo = .*$/m, "logSearchInfo = false")
      .replace(/^numSearchThreads = .*$/m, `numSearchThreads = ${SEARCH_THREADS}`);
    const cfgPath = join(this.dir, "gtp.cfg");
    writeFileSync(cfgPath, cfg);
    const quote = (p: string) => (/\s/.test(p) ? `"${p}"` : p);
    return {
      id: ENGINE_ID,
      name: "KataGo",
      command: `${quote(engine.katago)} gtp -model ${quote(engine.network)} -config ${quote(cfgPath)}`,
      isDefault: true,
    };
  }

  async #mainWindow(): Promise<XWindow> {
    const w = this.#main && (await this.#x!.geometry(this.#main));
    if (!w) throw new ScenarioFailure("the main window has closed");
    return w;
  }

  /** Copies a repository file (a record fixture) into this scenario's directory. */
  fixture(repoPath: string): string {
    const dir = join(this.dir, "records");
    mkdirSync(dir, { recursive: true });
    const to = join(dir, basename(repoPath));
    copyFileSync(join(REPO, repoPath), to);
    return to;
  }

  /** The settings file as the application last wrote it; null while it does not read as JSON
   *  (a write in progress). Observation only. */
  savedSettings(): Record<string, unknown> | null {
    try {
      return JSON.parse(readFileSync(join(this.home, ".config", APP_ID, "config.json"), "utf8")) as Record<string, unknown>;
    } catch {
      return null;
    }
  }

  /** Setup only: a command through the channel, never a tested step. */
  async command(command: Command): Promise<unknown> {
    return this.#channel!.command(command);
  }

  async view(): Promise<WorkbenchView> {
    const view = await this.#channel!.view();
    this.#last.view = view;
    return view;
  }

  /** The page report; any page error counted so far fails the scenario. */
  async ui(): Promise<UiReport> {
    const ui = await this.#channel!.ui();
    this.#last.ui = ui;
    const errors = ui.pageErrors;
    if (!errors) throw new ScenarioFailure("the page report has no pageErrors: not an acceptance build that counts page errors");
    if (errors.uncaught || errors.rejectedInvokes) {
      throw new ScenarioFailure(
        `page errors: uncaught ${errors.uncaught}, rejectedInvokes ${errors.rejectedInvokes}: ` +
          errors.recent.map((r) => `${r.kind}: ${r.text}`).join(" | "),
      );
    }
    return ui;
  }

  async windows(): Promise<WindowInfo[]> {
    return this.#channel!.windows();
  }

  async observe(): Promise<Observation> {
    const view = await this.view();
    return { view, ui: await this.ui() };
  }

  /** Polls `probe` until it gives a value, for at most `timeoutMs` and never past the scenario's
   *  deadline. Errors from the probe (a page error, a closed window) end the wait at once. */
  async until<T>(what: string, probe: () => Promise<T | null | undefined | false>, timeoutMs = DEFAULT_WAIT_MS): Promise<T> {
    const until = Math.min(Date.now() + timeoutMs, this.deadline);
    for (;;) {
      if (this.#closed) throw new Error("the scenario has ended");
      const got = await probe();
      if (got) return got;
      if (Date.now() >= until) {
        const why = Date.now() >= this.deadline ? "the scenario's time limit" : `${Math.round(timeoutMs / 1000)} s`;
        throw new ScenarioFailure(`waited ${why} for: ${what}`);
      }
      await sleep(POLL_MS);
    }
  }

  /** Waits until both the core view and the page report satisfy `probe`. */
  async waitFor<T>(what: string, probe: (o: Observation) => T | null | undefined | false, timeoutMs = DEFAULT_WAIT_MS): Promise<T> {
    return this.until(what, async () => probe(await this.observe()), timeoutMs);
  }

  /** Stops everything the scenario started. A failed scenario first keeps its evidence, by
   *  `evidenceUntil`: each application window's screenshot, the last core view and page report,
   *  the channel transcript. Cleanup runs even when keeping the evidence fails. Returns the
   *  processes left alive. */
  async close(failed: boolean, evidenceUntil: number): Promise<string[]> {
    this.#closed = true;
    try {
      if (failed) await this.#keepEvidence(evidenceUntil);
    } catch (e) {
      writeFileSync(join(this.dir, "evidence-error.txt"), `${e instanceof Error ? (e.stack ?? e.message) : String(e)}\n`);
    }
    this.#channel?.close();
    // A display still starting finishes by the scenario's deadline; it is stopped like the others.
    const display = this.#display ?? (await this.#displayStart?.catch(() => null)) ?? null;
    try {
      return await stopOwned([this.#app, display?.wm, display?.xvfb].filter((p): p is ChildProcess => !!p));
    } finally {
      display?.release();
    }
  }

  async #keepEvidence(until: number): Promise<void> {
    const left = () => until - Date.now();
    const keep = (file: string, value: unknown) => writeFileSync(join(this.dir, file), `${JSON.stringify(value, null, 2)}\n`);
    if (this.#x && this.#display && this.#app?.pid && !this.#appExit) {
      const shoot = promisify(execFile);
      const env = { ...process.env, DISPLAY: this.#display.name };
      const listed = Promise.withResolvers<XWindow[]>();
      const timer = setTimeout(() => listed.resolve([]), Math.max(0, left()));
      this.#x.windowsOf(this.#app.pid).then(listed.resolve, () => listed.resolve([]));
      const windows = await listed.promise;
      clearTimeout(timer);
      for (const [i, w] of windows.entries()) {
        if (left() <= 0) break;
        await shoot("import", ["-window", w.id, join(this.dir, `screenshot-${i + 1}.png`)], { env, timeout: left() }).catch(
          (e: Error) => writeFileSync(join(this.dir, `screenshot-${i + 1}.error.txt`), `${e.message}\n`),
        );
      }
    }
    if (this.#channel && !this.#appExit) {
      // The state at the failure, read afresh within what is left of the evidence time; the last
      // observation stays when that fails.
      const view = left() > 0 ? await this.#channel.view(left()).catch(() => null) : null;
      if (view) this.#last.view = view;
      const ui = left() > 0 ? await this.#channel.ui(left()).catch(() => null) : null;
      if (ui) this.#last.ui = ui;
    }
    if (this.#last.view) keep("last-view.json", this.#last.view);
    if (this.#last.ui) keep("last-ui.json", this.#last.ui);
    if (this.#channel) writeFileSync(join(this.dir, "channel.jsonl"), this.#channel.transcript.map((e) => JSON.stringify(e)).join("\n") + "\n");
  }
}
