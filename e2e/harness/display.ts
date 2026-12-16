// One private X display per scenario: Xvfb on a display number this process claims, and openbox
// as its window manager (no decorations, click to focus).

import { type ChildProcess, spawn, spawnSync } from "node:child_process";
import { existsSync, openSync, readFileSync, writeFileSync } from "node:fs";
import { createServer, type Server } from "node:net";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { Blocked } from "./results.ts";

const DISPLAYS = { first: 120, last: 199 };
const SCREEN = "1600x1000x24";

/** The programs a scenario needs from the system; a missing one blocks it. */
const TOOLS = ["Xvfb", "openbox", "xdotool", "xwininfo", "xprop", "import", "unzip"];

export function missingTools(): string[] {
  return TOOLS.filter((tool) => spawnSync("sh", ["-c", `command -v ${tool}`]).status !== 0);
}

function abstractXSockets(): string {
  return readFileSync("/proc/net/unix", "utf8");
}

function lockPid(n: number): number | null {
  try {
    return Number(readFileSync(`/tmp/.X${n}-lock`, "utf8").trim()) || null;
  } catch {
    return null;
  }
}

/** A server listens on display `n`, or its lock file names a live process. */
function busy(n: number): boolean {
  if (abstractXSockets().includes(`@/tmp/.X11-unix/X${n}`)) return true;
  if (!existsSync(`/tmp/.X${n}-lock`)) return false;
  const pid = lockPid(n);
  return pid === null || existsSync(`/proc/${pid}`);
}

/** The claim on display `n`: an abstract socket only one process can hold, released by the
 *  kernel when this process ends, however it ends. */
function claim(n: number): Promise<Server | null> {
  const { promise, resolve } = Promise.withResolvers<Server | null>();
  const server = createServer();
  server.once("error", () => resolve(null));
  server.listen({ path: `\0lizzieyzy-e2e-display-${n}` }, () => resolve(server));
  return promise;
}

export interface Display {
  /** `:<n>` */
  name: string;
  xvfb: ChildProcess;
  wm: ChildProcess;
  /** Releases the display number (after its processes have been stopped). */
  release(): void;
}

async function startXvfb(dir: string, n: number, deadline: number, env: NodeJS.ProcessEnv): Promise<ChildProcess | null> {
  // Only the abstract socket: WSLg mounts /tmp/.X11-unix read-only.
  const xvfb = spawn("Xvfb", [`:${n}`, "-screen", "0", SCREEN, "-nolisten", "tcp", "-nolisten", "unix", "-dpi", "96"], {
    detached: true,
    env,
    stdio: ["ignore", "ignore", openSync(join(dir, `xvfb-${n}.log`), "w")],
  });
  const until = Math.min(Date.now() + 10_000, deadline);
  while (xvfb.exitCode === null && xvfb.signalCode === null && Date.now() < until) {
    if (abstractXSockets().includes(`@/tmp/.X11-unix/X${n}`) && lockPid(n) === xvfb.pid) return xvfb;
    await sleep(50);
  }
  if (xvfb.exitCode === null) process.kill(-xvfb.pid!, "SIGKILL");
  return null;
}

/** Claims a free display, starts Xvfb and openbox on it, by `deadline` at the latest, in the
 *  scenario's environment `env` (its HOME and XDG directories, no session bus). Any failure is
 *  BLOCKED. */
export async function startDisplay(dir: string, deadline: number, env: NodeJS.ProcessEnv): Promise<Display> {
  for (let n = DISPLAYS.first; n <= DISPLAYS.last; n++) {
    if (Date.now() >= deadline) throw new Blocked("no display started within the scenario's time limit");
    if (busy(n)) continue;
    const held = await claim(n);
    if (!held) continue;
    // A server may have started between the check and the claim.
    if (busy(n)) {
      held.close();
      continue;
    }
    const xvfb = await startXvfb(dir, n, deadline, env);
    if (!xvfb) {
      // Another server took the number first (`Server is already active`): try the next one.
      held.close();
      continue;
    }
    const rc = join(dir, "openbox-rc.xml");
    writeFileSync(
      rc,
      '<?xml version="1.0"?><openbox_config xmlns="http://openbox.org/3.4/rc">' +
        "<focus><focusNew>yes</focusNew><followMouse>no</followMouse></focus>" +
        "<theme><keepBorder>no</keepBorder></theme>" +
        '<applications><application class="*"><decor>no</decor></application></applications>' +
        "</openbox_config>",
    );
    const wm = spawn("openbox", ["--sm-disable", "--config-file", rc], {
      detached: true,
      env: { ...env, DISPLAY: `:${n}` },
      stdio: ["ignore", "ignore", openSync(join(dir, "openbox.log"), "w")],
    });
    // openbox takes the root window's SubstructureRedirect once it manages the screen.
    const until = Math.min(Date.now() + 10_000, deadline);
    let managing = false;
    while (!managing && wm.exitCode === null && Date.now() < until) {
      await sleep(100);
      managing = spawnSync("xprop", ["-root", "_NET_SUPPORTING_WM_CHECK"], {
        env: { ...env, DISPLAY: `:${n}` },
        encoding: "utf8",
        timeout: Math.max(1, Math.min(1000, until - Date.now())),
      }).stdout?.includes("window id") ?? false;
    }
    if (!managing) {
      for (const p of [wm, xvfb]) if (p.exitCode === null) process.kill(-p.pid!, "SIGKILL");
      held.close();
      throw new Blocked(`openbox did not start on :${n}`);
    }
    return { name: `:${n}`, xvfb, wm, release: () => held.close() };
  }
  throw new Blocked("no free X display number");
}
