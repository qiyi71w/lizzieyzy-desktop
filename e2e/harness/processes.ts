// Process trees under /proc: what a scenario owns, how it is stopped, and what outlives it.

import type { ChildProcess } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";

interface Proc {
  pid: number;
  ppid: number;
  pgid: number;
  name: string;
  zombie: boolean;
}

function processes(): Proc[] {
  const out: Proc[] = [];
  for (const entry of readdirSync("/proc")) {
    if (!/^\d+$/.test(entry)) continue;
    let stat: string;
    try {
      stat = readFileSync(`/proc/${entry}/stat`, "utf8");
    } catch {
      continue;
    }
    const close = stat.lastIndexOf(")");
    const [state, ppid, pgid] = stat.slice(close + 2).split(" ");
    out.push({ pid: Number(entry), ppid: Number(ppid), pgid: Number(pgid), name: stat.slice(stat.indexOf("(") + 1, close), zombie: state === "Z" });
  }
  return out;
}

/** `roots` and all their descendants now, as `pid → name`. */
export function tree(roots: number[]): Map<number, string> {
  const all = processes();
  const children = new Map<number, Proc[]>();
  for (const p of all) children.set(p.ppid, [...(children.get(p.ppid) ?? []), p]);
  const names = new Map(all.map((p) => [p.pid, p.name]));
  const out = new Map<number, string>();
  const stack = roots.filter((pid) => names.has(pid));
  while (stack.length) {
    const pid = stack.pop()!;
    if (out.has(pid)) continue;
    out.set(pid, names.get(pid)!);
    for (const c of children.get(pid) ?? []) stack.push(c.pid);
  }
  return out;
}

/** The live processes of process group `pgid` now, as `pid → name`; the group outlives its
 *  leader while any member runs. */
export function groupMembers(pgid: number): Map<number, string> {
  return new Map(processes().filter((p) => p.pgid === pgid && !p.zombie).map((p) => [p.pid, p.name]));
}

export function alive(pid: number): boolean {
  try {
    const stat = readFileSync(`/proc/${pid}/stat`, "utf8");
    return stat.slice(stat.lastIndexOf(")") + 2, stat.lastIndexOf(")") + 3) !== "Z";
  } catch {
    return false;
  }
}

function signal(pid: number, sig: NodeJS.Signals, group: boolean): void {
  try {
    process.kill(group ? -pid : pid, sig);
  } catch {
    // Already gone.
  }
}

/** Stops the given process groups (each started as its own group) and every descendant they had
 *  when called, also those that left the group, and the trees of `alsoOwned` (processes started
 *  in their place, outside the descendants): SIGTERM, then SIGKILL for what is left after
 *  `graceMs`. Returns the processes still alive afterwards (`<pid> <name>`). */
export async function stopOwned(groups: ChildProcess[], graceMs = 2000, alsoOwned: number[] = []): Promise<string[]> {
  const leaders = groups.map((p) => p.pid).filter((pid): pid is number => pid !== undefined);
  const owned = tree([...leaders, ...alsoOwned]);
  for (const pid of leaders) signal(pid, "SIGTERM", true);
  for (const pid of owned.keys()) signal(pid, "SIGTERM", false);
  const until = Date.now() + graceMs;
  while (Date.now() < until && [...owned.keys()].some(alive)) await sleep(50);
  for (const pid of leaders) signal(pid, "SIGKILL", true);
  for (const pid of owned.keys()) if (alive(pid)) signal(pid, "SIGKILL", false);
  const settle = Date.now() + 1000;
  while (Date.now() < settle && [...owned.keys()].some(alive)) await sleep(50);
  return [...owned].filter(([pid]) => alive(pid)).map(([pid, name]) => `${pid} ${name}`);
}
