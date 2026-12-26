// The input interface: the only way scenarios operate the application, and the only module that
// runs xdotool. Controls are found by their key in the page report; points come from the page
// report's client coordinates. Pauses after an input only let it land; scenarios then wait for
// the expected state through the acceptance channel.

import { execFile } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { promisify } from "node:util";
import type { WindowInfo } from "./channel.ts";
import type { Target, UiReport } from "./report.ts";

const run = promisify(execFile);
const LAND_MS = 100;
/** How long a Return in the file chooser gets to close it before the chooser counts as still
 *  open, and how many Returns it gets. */
const CHOOSER_CLOSE_MS = 1500;
const CHOOSER_RETURNS = 3;
/** A drag moves the pointer in this many steps, each given a moment to land. */
const DRAG_STEPS = 8;
const DRAG_STEP_MS = 30;

export interface Point {
  x: number;
  y: number;
}

export interface Input {
  /** Clicks the control the page report lists under `key`. */
  click(key: string): Promise<void>;
  /** Clicks a point of the main window's client area (page report coordinates). */
  clickAt(point: Point): Promise<void>;
  /** Turns the wheel over a point of the main window. */
  wheel(point: Point, direction: "up" | "down", steps: number): Promise<void>;
  /** Presses a key or chord in xdotool's notation (`space`, `ctrl+o`, `End`). */
  key(spec: string): Promise<void>;
  /** Opens the list of the select box under `key` with a click, and waits until it shows. Returns
   *  the list's window. */
  openSelect(key: string): Promise<XWindow>;
  /** Gives the select box under `key` the keyboard focus, its value unchanged: its list opens,
   *  and Escape closes it again. */
  focusSelect(key: string): Promise<void>;
  /** Replaces the text of the field under `key`: click, select all, type. */
  type(key: string, text: string): Promise<void>;
  /** Answers the native file chooser the last input opened with `path`. */
  chooseFile(path: string): Promise<void>;
  /** Clicks a point of another application window's client area (that window's own report
   *  coordinates): the window the channel's window list places at `window.position` with
   *  `window.size`. */
  clickInWindow(window: WindowInfo, point: Point): Promise<void>;
  /** Types `text` into the control that has the keyboard focus. */
  text(text: string): Promise<void>;
  /** Drags with the left button from one point of the main window's client area to another
   *  (page report coordinates): press, move there in steps, release. */
  drag(from: Point, to: Point): Promise<void>;
}

export interface XWindow {
  id: string;
  title: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** X windows of one display, through xdotool and xwininfo. */
export class XDisplay {
  readonly #env: NodeJS.ProcessEnv;

  constructor(display: string) {
    this.#env = { ...process.env, DISPLAY: display };
  }

  async xdotool(...args: string[]): Promise<string> {
    return (await run("xdotool", args, { env: this.#env, timeout: 10_000 })).stdout;
  }

  /** The visible windows of process `pid` (with their geometry), largest first. */
  async windowsOf(pid: number): Promise<XWindow[]> {
    const ids = await this.xdotool("search", "--onlyvisible", "--pid", String(pid)).catch(() => "");
    const out: XWindow[] = [];
    for (const id of ids.split(/\s+/).filter(Boolean)) {
      const w = await this.geometry(id);
      if (w) out.push(w);
    }
    return out.sort((a, b) => b.w * b.h - a.w * a.h);
  }

  /** Window `id`'s place, size and title; null once it has closed. */
  async geometry(id: string): Promise<XWindow | null> {
    let text: string;
    try {
      text = (await run("xwininfo", ["-id", id], { env: this.#env, timeout: 10_000 })).stdout;
    } catch {
      return null;
    }
    const num = (label: string) => Number(new RegExp(`${label}:\\s+(-?\\d+)`).exec(text)?.[1] ?? NaN);
    return { id, title: /"(.*)"\s*$/m.exec(text.split("\n").find((l) => l.includes("Window id:")) ?? "")?.[1] ?? "", x: num("Absolute upper-left X"), y: num("Absolute upper-left Y"), w: num("Width"), h: num("Height") };
  }

  async activate(id: string): Promise<void> {
    await this.xdotool("windowactivate", "--sync", id);
  }

  /** The first synthetic key of a session makes openbox grab its bindings again; spending it
   *  before any app window exists keeps a scenario's first key from landing in between. */
  async prime(): Promise<void> {
    await this.xdotool("key", "shift");
  }
}

/** The xdotool input backend for an application on an `XDisplay`. */
export class XdotoolInput implements Input {
  readonly #x: XDisplay;
  readonly #main: () => Promise<XWindow>;
  readonly #report: () => Promise<UiReport>;
  readonly #wait: <T>(what: string, probe: () => Promise<T | null | undefined | false>, timeoutMs: number) => Promise<T>;
  readonly #pid: number;

  constructor(
    x: XDisplay,
    pid: number,
    main: () => Promise<XWindow>,
    report: () => Promise<UiReport>,
    wait: <T>(what: string, probe: () => Promise<T | null | undefined | false>, timeoutMs: number) => Promise<T>,
  ) {
    this.#x = x;
    this.#pid = pid;
    this.#main = main;
    this.#report = report;
    this.#wait = wait;
  }

  async #target(key: string): Promise<Target> {
    return this.#wait(`control ${key} shown`, async () => (await this.#report()).targets.find((t) => t.key === key), 10_000);
  }

  async clickAt(point: Point): Promise<void> {
    const main = await this.#main();
    await this.#x.xdotool("mousemove", String(Math.round(main.x + point.x)), String(Math.round(main.y + point.y)), "click", "1");
    await sleep(LAND_MS);
  }

  async click(key: string): Promise<void> {
    await this.clickAt(await this.#target(key));
  }

  async wheel(point: Point, direction: "up" | "down", steps: number): Promise<void> {
    const main = await this.#main();
    await this.#x.xdotool("mousemove", String(Math.round(main.x + point.x)), String(Math.round(main.y + point.y)),
      "click", "--repeat", String(steps), direction === "down" ? "5" : "4");
    await sleep(LAND_MS);
  }

  async key(spec: string): Promise<void> {
    await this.#x.xdotool("key", "--clearmodifiers", spec);
    await sleep(LAND_MS);
  }

  async openSelect(key: string): Promise<XWindow> {
    // The list is an X window of its own. A key pressed before it shows would go to the page:
    // Escape would close the dialog the box is in.
    const before = new Set((await this.#x.windowsOf(this.#pid)).map((w) => w.id));
    await this.click(key);
    return this.#wait(`the list of ${key} opened`, async () => (await this.#x.windowsOf(this.#pid)).find((w) => !before.has(w.id)), 10_000);
  }

  async focusSelect(key: string): Promise<void> {
    const list = await this.openSelect(key);
    await this.key("Escape");
    await this.#wait(`the list of ${key} closed`, async () => !(await this.#x.windowsOf(this.#pid)).some((w) => w.id === list.id), 10_000);
  }

  async type(key: string, text: string): Promise<void> {
    await this.click(key);
    await this.key("ctrl+a");
    await this.#x.xdotool("type", "--delay", "12", "--", text);
    await sleep(LAND_MS);
  }

  async clickInWindow(window: WindowInfo, point: Point): Promise<void> {
    const [x, y] = window.position ?? [NaN, NaN];
    const [w, h] = window.size ?? [NaN, NaN];
    const shown = await this.#wait(
      `window ${window.label} on the screen`,
      async () => (await this.#x.windowsOf(this.#pid)).find((c) => Math.abs(c.x - x) <= 1 && Math.abs(c.y - y) <= 1 && c.w === w && c.h === h),
      10_000,
    );
    await this.#x.xdotool("mousemove", String(Math.round(shown.x + point.x)), String(Math.round(shown.y + point.y)), "click", "1");
    await sleep(LAND_MS);
  }

  async text(text: string): Promise<void> {
    await this.#x.xdotool("type", "--delay", "12", "--", text);
    await sleep(LAND_MS);
  }

  async drag(from: Point, to: Point): Promise<void> {
    const main = await this.#main();
    const at = (p: Point) => [String(Math.round(main.x + p.x)), String(Math.round(main.y + p.y))];
    await this.#x.xdotool("mousemove", ...at(from), "mousedown", "1");
    await sleep(LAND_MS);
    for (let step = 1; step <= DRAG_STEPS; step++) {
      const k = step / DRAG_STEPS;
      await this.#x.xdotool("mousemove", ...at({ x: from.x + (to.x - from.x) * k, y: from.y + (to.y - from.y) * k }));
      await sleep(DRAG_STEP_MS);
    }
    await sleep(LAND_MS);
    await this.#x.xdotool("mouseup", "1");
    await sleep(LAND_MS);
  }

  async chooseFile(path: string): Promise<void> {
    const main = await this.#main();
    const chooser = await this.#wait(
      "the file chooser opened",
      async () => (await this.#x.windowsOf(this.#pid)).find((w) => w.id !== main.id && w.w >= 300),
      10_000,
    );
    await this.#x.activate(chooser.id);
    // Ctrl+L opens the chooser's location field; the typed path replaces whatever it holds.
    await this.key("ctrl+l");
    await this.#x.xdotool("type", "--delay", "12", "--", path);
    await sleep(LAND_MS);
    // The field completes the path from the folder listing, which loads in the background: a
    // completion that shows up just before Return takes that key. So Return is pressed again,
    // in the chooser, for as long as the chooser is observed still open.
    const gone = async () => !(await this.#x.windowsOf(this.#pid)).some((w) => w.id === chooser.id);
    for (let press = 1; press <= CHOOSER_RETURNS; press++) {
      if (press > 1) {
        try {
          await this.#x.activate(chooser.id);
        } catch (e) {
          if (await gone()) return;
          throw e;
        }
      }
      await this.key("Return");
      const until = Date.now() + CHOOSER_CLOSE_MS;
      while (Date.now() < until) {
        if (await gone()) return;
        await sleep(LAND_MS);
      }
    }
    await this.#wait("the file chooser closed", gone, 10_000);
  }
}
