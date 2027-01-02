// One scenario's run: a fresh acceptance build on its own display, with its own HOME, runtime
// directory and loopback channel port, observed through the channel and driven through `Input`.

import { type ChildProcess, execFile, spawn } from "node:child_process";
import { copyFileSync, cpSync, existsSync, lstatSync, mkdirSync, openSync, readFileSync, readlinkSync, realpathSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { basename, dirname, join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { promisify } from "node:util";
import type { Command, WorkbenchView } from "../../ui/src/contract/generated.ts";
import type { EngineAssets } from "./assets.ts";
import { REPO } from "./assets.ts";
import { Channel, type WindowInfo } from "./channel.ts";
import { type Display, missingTools, startDisplay } from "./display.ts";
import { type Input, XDisplay, type XWindow, XdotoolInput } from "./input.ts";
import { alive, groupMembers, stopOwned, tree } from "./processes.ts";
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
/** The session bus GLib autolaunches on the scenario's display (`dbus-launch`, `dbus-daemon`). */
const SESSION_BUS = /^dbus-(launch|daemon)$/;

export interface Observation {
  view: WorkbenchView;
  ui: UiReport;
}

export interface SessionOptions {
  /** Configure the official KataGo as the default engine entry (`ENGINE_ID`). */
  engine?: boolean;
  /** Start from a blank HOME, without the settings file that skips the first-use guide: the
   *  application starts as on its very first use. */
  blankHome?: boolean;
  /** With `engine`: further entries of the same KataGo after the default one, each with its own
   *  id and name; scenarios select them by id. */
  moreEngines?: { id: string; name: string }[];
  /** With `engine`: KataGo, its network and its configuration are in the application's own engines
   *  and games folder (`folder`), as an engine the application installed. */
  engineInFolder?: boolean;
  /** Folders and files the application hands to the system are recorded (`opened`), not opened. */
  recordOpened?: boolean;
}

/** One start of the application: its process, ours (`child`) or one it started in its place. */
interface AppRun {
  pid: number;
  child: ChildProcess | null;
  /** How it ended, once it has. */
  exit: string | null;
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
  /** The engines and games folder at its default place. */
  readonly folder: string;
  readonly deadline: number;
  #options: SessionOptions;
  #display: Display | null = null;
  /** The display being started, so that a cleanup during the start still stops it. */
  #displayStart: Promise<Display> | null = null;
  #x: XDisplay | null = null;
  /** Every start of the application, the current one last. */
  #runs: AppRun[] = [];
  #env: NodeJS.ProcessEnv = {};
  #port = 0;
  /** The current application process has ended (`appEnded`): no channel to read any more. */
  #ended = false;
  /** The transcripts of the channels of earlier starts. */
  #earlierTranscripts: Channel["transcript"] = [];
  #main: string | null = null;
  #channel: Channel | null = null;
  #input: XdotoolInput | null = null;
  #last: Partial<Observation> = {};
  #closed = false;

  constructor(dir: string, deadline: number, options: SessionOptions) {
    this.dir = dir;
    this.home = join(dir, "home");
    this.folder = join(this.home, ".local", "share", APP_ID, "resources");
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

  /** The isolated application window for standalone rendering tools. */
  async mainWindow(): Promise<{ display: string; id: string }> {
    if (!this.#display) throw new Error("the display has not started");
    return { display: this.#display.name, id: (await this.#mainWindow()).id };
  }

  /** The current start ended on purpose (`appEnded`) and none followed: the page can no longer
   *  be read. */
  get ended(): boolean {
    return this.#ended;
  }

  get #run(): AppRun | null {
    return this.#runs.at(-1) ?? null;
  }

  /** How the current application process ended; null while it runs. */
  #exitOf(run: AppRun): string | null {
    if (run.child) return run.exit;
    return alive(run.pid) ? null : (run.exit ??= "ended");
  }

  /** Prepares HOME (settings, engine configuration), the display, and starts the application
   *  until its main window shows and its channel answers. */
  async launch(): Promise<void> {
    const missing = missingTools();
    if (missing.length) throw new Blocked(`missing programs: ${missing.join(", ")}`);
    if (!this.#options.blankHome) this.#writeSettings();
    mkdirSync(this.home, { recursive: true });
    const runtime = join(this.dir, "runtime");
    mkdirSync(runtime, { mode: 0o700 });

    // The scenario's own environment, for the display's processes and the application alike.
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
      GDK_BACKEND: "x11",
      LANG: "C.UTF-8",
      NO_AT_BRIDGE: "1",
      LIZZIEYZY_TAURI_FRAMES: join(this.dir, "frames.jsonl"),
      WEBKIT_DISABLE_COMPOSITING_MODE: "1",
    });

    if (this.#options.recordOpened) env.PATH = `${this.#recordingOpeners()}:${env.PATH}`;

    this.#displayStart = startDisplay(this.dir, this.deadline, env);
    this.#display = await this.#displayStart;
    this.#x = new XDisplay(this.#display.name);
    await this.#x.prime();

    this.#port = await freePort();
    env.DISPLAY = this.#display.name;
    env.LIZZIEYZY_TAURI_ACCEPTANCE_PORT = String(this.#port);
    this.#env = env;
    await this.#start();
  }

  #writeSettings(): void {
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
  }

  /** Starts the application process and waits for its main window, channel and first view. */
  async #start(): Promise<void> {
    // A scenario that ran out of time while starting has been cleaned up: start nothing more.
    if (this.#closed) throw new Error("the scenario has ended");
    const log = (name: string) => openSync(join(this.dir, name), "a");
    const app = spawn(runnerEnv("E2E_BINARY"), [], {
      cwd: this.dir,
      env: this.#env,
      detached: true,
      stdio: ["ignore", log("app.stdout.log"), log("app.stderr.log")],
    });
    if (!app.pid) throw new ScenarioFailure("the application did not start");
    const run: AppRun = { pid: app.pid, child: app, exit: null };
    app.once("exit", (code, signal) => (run.exit = signal ? `signal ${signal}` : `exit code ${code}`));
    app.once("error", (e) => (run.exit = e.message));
    this.#runs.push(run);
    await this.#attach(run);
  }

  /** Waits for `run`'s main window, then connects to its channel and input. */
  async #attach(run: AppRun): Promise<void> {
    this.#ended = false;
    const main = await this.until("the main window shows", async () => {
      const exit = this.#exitOf(run);
      if (exit) throw new ScenarioFailure(`the application ended before its window showed (${exit})`);
      return (await this.#x!.windowsOf(run.pid)).find((w) => w.w >= 800);
    }, 60_000);
    this.#main = main.id;
    if (this.#channel) {
      this.#earlierTranscripts.push(...this.#channel.transcript);
      this.#channel.close();
    }
    this.#channel = await Channel.open(this.#port, Math.min(this.deadline, Date.now() + 30_000));
    if (this.#closed) {
      this.#channel.close();
      throw new Error("the scenario has ended");
    }
    this.#input = new XdotoolInput(this.#x!, run.pid, () => this.#mainWindow(), () => this.ui(), (what, probe, ms) => this.until(what, probe, ms));
    await this.waitFor("the first view reaches the page", (o) => o.ui.view !== null);
    await this.#x!.activate(main.id);
  }

  /** Waits until the application, ended by the scenario's own input, has exited together with
   *  every process it started; afterwards the page can no longer be read (`ended`). Returns how
   *  it ended (`exit code 0`). The session bus GLib starts for the display (the scenario's
   *  environment has none) is the display's, not the application's: it lives on until the
   *  scenario's cleanup stops it with the display. */
  async appEnded(what: string, timeoutMs = 15_000): Promise<string> {
    const run = this.#run;
    if (!run) throw new Error("the application has not started");
    // Its processes as they are now; those that leave its process group are still its own.
    const owned = new Map<number, string>();
    const collect = () => {
      for (const [pid, name] of [...tree([run.pid]), ...groupMembers(run.pid)]) {
        if (!SESSION_BUS.test(name)) owned.set(pid, name);
      }
    };
    collect();
    const exit = await this.until(`${what}: the application exits`, async () => {
      collect();
      return this.#exitOf(run);
    }, timeoutMs);
    this.#ended = true;
    this.#channel?.close();
    const left = () => {
      collect();
      return [...owned].filter(([pid]) => alive(pid)).map(([pid, name]) => `${pid} ${name}`);
    };
    await this.until(`${what}: no process of the application is left`, async () => left().length === 0, 5_000).catch((e: unknown) => {
      throw new ScenarioFailure(`${e instanceof Error ? e.message : String(e)} (left: ${left().join(", ")})`);
    });
    return exit;
  }

  /** Starts the application again with the same HOME and display, once the previous start has
   *  ended (`appEnded`): a returning user's next start. */
  async relaunch(): Promise<void> {
    if (!this.#ended) throw new Error("relaunch: the application is still running");
    await this.#start();
  }

  /** Follows the application's own restart (it starts a new process of the same program in its
   *  process group, then exits): waits for the old process to end and the new one's main window,
   *  channel and first view. */
  async followRestart(what: string): Promise<void> {
    const old = this.#run;
    if (!old) throw new Error("the application has not started");
    const binary = realpathSync(runnerEnv("E2E_BINARY"));
    await this.until(`${what}: the application exits to restart`, async () => this.#exitOf(old), 20_000);
    const pid = await this.until(`${what}: the application starts again`, async () => {
      for (const pid of groupMembers(old.pid).keys()) {
        try {
          if (pid !== old.pid && readlinkSync(`/proc/${pid}/exe`) === binary) return pid;
        } catch {
          // Gone meanwhile.
        }
      }
      return null;
    }, 20_000);
    const run: AppRun = { pid, child: null, exit: null };
    this.#runs.push(run);
    await this.#attach(run);
  }

  /** A folder with stand-ins for the programs the application opens a path with: `xdg-open`, and
   *  under WSL `powershell.exe`, which gets it in a variable. */
  #recordingOpeners(): string {
    const bin = join(this.dir, "bin");
    mkdirSync(bin);
    const log = join(this.dir, "opened.log");
    writeFileSync(join(bin, "xdg-open"), `#!/bin/sh\nprintf '%s\\n' "$1" >> '${log}'\n`, { mode: 0o755 });
    writeFileSync(join(bin, "powershell.exe"), `#!/bin/sh\nprintf '%s\\n' "$OPEN_RS_TARGET" >> '${log}'\n`, { mode: 0o755 });
    return bin;
  }

  /** With `recordOpened`: the paths the application handed to the system so far. */
  opened(): string[] {
    const log = join(this.dir, "opened.log");
    return existsSync(log) ? readFileSync(log, "utf8").split("\n").filter(Boolean) : [];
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
    let { katago, network } = engine;
    let cfgPath = join(this.dir, "gtp.cfg");
    if (this.#options.engineInFolder) {
      const program = join(this.folder, "engines", "katago");
      const weights = join(this.folder, "weights");
      const configs = join(this.folder, "configs");
      for (const dir of [weights, configs]) mkdirSync(dir, { recursive: true });
      // Without the links beside the program (an AppImage's icons): a folder with one does not move.
      cpSync(dirname(katago), program, { recursive: true, filter: (from) => !lstatSync(from).isSymbolicLink() });
      cpSync(network, join(weights, basename(network)));
      [katago, network, cfgPath] = [join(program, basename(katago)), join(weights, basename(network)), join(configs, "gtp.cfg")];
    }
    writeFileSync(cfgPath, cfg);
    const quote = (p: string) => (/\s/.test(p) ? `"${p}"` : p);
    return {
      id: ENGINE_ID,
      // Longer than the status lines are wide, as an entry named after its network is.
      name: "KataGo (g170-b6c96-s175395328-d26788732 end-to-end test network)",
      command: `${quote(katago)} gtp -model ${quote(network)} -config ${quote(cfgPath)}`,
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
      // Writing the note can fail for the same reason (a full disk); cleanup still goes on.
      try {
        writeFileSync(join(this.dir, "evidence-error.txt"), `${e instanceof Error ? (e.stack ?? e.message) : String(e)}\n`);
      } catch {}
    }
    this.#channel?.close();
    // A display still starting finishes by the scenario's deadline; it is stopped like the others.
    const display = this.#display ?? (await this.#displayStart?.catch(() => null)) ?? null;
    try {
      // Each start's process group, and the processes the application started in its own place.
      const apps = this.#runs.flatMap((r) => (r.child ? [r.child] : []));
      const restarted = this.#runs.flatMap((r) => (r.child ? [] : [r.pid]));
      return await stopOwned([...apps, display?.wm, display?.xvfb].filter((p): p is ChildProcess => !!p), undefined, restarted);
    } finally {
      display?.release();
    }
  }

  async #keepEvidence(until: number): Promise<void> {
    const left = () => until - Date.now();
    const keep = (file: string, value: unknown) => writeFileSync(join(this.dir, file), `${JSON.stringify(value, null, 2)}\n`);
    const run = this.#run;
    const running = run && !this.#exitOf(run);
    if (this.#x && this.#display && run && running) {
      const shoot = promisify(execFile);
      const env = { ...process.env, DISPLAY: this.#display.name };
      const listed = Promise.withResolvers<XWindow[]>();
      const timer = setTimeout(() => listed.resolve([]), Math.max(0, left()));
      this.#x.windowsOf(run.pid).then(listed.resolve, () => listed.resolve([]));
      const windows = await listed.promise;
      clearTimeout(timer);
      for (const [i, w] of windows.entries()) {
        if (left() <= 0) break;
        await shoot("import", ["-window", w.id, join(this.dir, `screenshot-${i + 1}.png`)], { env, timeout: left() }).catch(
          (e: Error) => writeFileSync(join(this.dir, `screenshot-${i + 1}.error.txt`), `${e.message}\n`),
        );
      }
    }
    if (this.#channel && running) {
      // The state at the failure, read afresh within what is left of the evidence time; the last
      // observation stays when that fails.
      const view = left() > 0 ? await this.#channel.view(left()).catch(() => null) : null;
      if (view) this.#last.view = view;
      const ui = left() > 0 ? await this.#channel.ui(left()).catch(() => null) : null;
      if (ui) this.#last.ui = ui;
    }
    if (this.#last.view) keep("last-view.json", this.#last.view);
    if (this.#last.ui) keep("last-ui.json", this.#last.ui);
    const transcript = [...this.#earlierTranscripts, ...(this.#channel?.transcript ?? [])];
    if (transcript.length) writeFileSync(join(this.dir, "channel.jsonl"), transcript.map((e) => JSON.stringify(e)).join("\n") + "\n");
  }
}
