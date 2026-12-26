// The acceptance channel client: commands for setup, and the core view, the page report and the
// window list for observation. Every request and reply is kept for the failure evidence.

import { connect, type Socket } from "node:net";
import { setTimeout as sleep } from "node:timers/promises";
import type { Command, WorkbenchView } from "../../ui/src/contract/generated.ts";
import type { UiReport } from "./report.ts";

export interface WindowInfo {
  label: string;
  visible: boolean | null;
  focused: boolean | null;
  maximized: boolean | null;
  decorated: boolean | null;
  resizable: boolean | null;
  layout: string | null;
  frame: { product_bar: boolean; overlay: boolean; scalable: boolean } | null;
  position: [number, number] | null;
  size: [number, number] | null;
}

interface Exchange {
  atMs: number;
  direction: "sent" | "received";
  /** The line, cut to `TRANSCRIPT_LINE` characters (`length` is the whole line's). */
  line: string;
  length: number;
}

/** Views and page reports run to megabytes; the transcript keeps each line's start. */
const TRANSCRIPT_LINE = 2000;
const REQUEST_TIMEOUT_MS = 15_000;

export class Channel {
  readonly transcript: Exchange[] = [];
  #socket: Socket;
  #buffer = "";
  #waiting: ((line: string | Error) => void) | null = null;
  #queue: Promise<unknown> = Promise.resolve();
  /** Set once a sent request went unanswered: a late reply would answer the next request, so
   *  the connection is dropped and later requests fail at once. */
  #broken: Error | null = null;
  #started = Date.now();

  private constructor(socket: Socket) {
    this.#socket = socket;
    socket.setEncoding("utf8");
    socket.on("data", (chunk: string) => {
      this.#buffer += chunk;
      let end: number;
      while ((end = this.#buffer.indexOf("\n")) >= 0) {
        const line = this.#buffer.slice(0, end);
        this.#buffer = this.#buffer.slice(end + 1);
        this.#waiting?.(line);
      }
    });
    const closed = () => this.#waiting?.(new Error("the acceptance channel closed"));
    socket.on("close", closed);
    socket.on("error", closed);
  }

  /** Connects to the loopback channel on `port`, retrying until `deadline` while the app starts. */
  static async open(port: number, deadline: number): Promise<Channel> {
    for (;;) {
      const { promise, resolve } = Promise.withResolvers<Socket | Error>();
      const socket = connect({ host: "127.0.0.1", port });
      socket.once("connect", () => resolve(socket));
      socket.once("error", (e) => resolve(e));
      const got = await promise;
      if (!(got instanceof Error)) return new Channel(got);
      socket.destroy();
      if (Date.now() > deadline) throw new Error(`the acceptance channel on port ${port} did not open: ${got.message}`);
      await sleep(100);
    }
  }

  #keep(direction: Exchange["direction"], line: string): void {
    this.transcript.push({ atMs: Date.now() - this.#started, direction, line: line.slice(0, TRANSCRIPT_LINE), length: line.length });
  }

  /** One request and its reply line, parsed; requests go one at a time. `timeoutMs` counts from
   *  the call, the wait for earlier requests included. */
  request(body: object, timeoutMs = REQUEST_TIMEOUT_MS): Promise<Record<string, unknown>> {
    const line = JSON.stringify(body);
    const done = Promise.withResolvers<string | Error>();
    let sent = false;
    let timedOut = false;
    const timer = setTimeout(() => {
      timedOut = true;
      done.resolve(new Error(`no reply within ${timeoutMs} ms to ${line.slice(0, 200)}`));
    }, timeoutMs);
    const turn = this.#queue.then(async () => {
      if (timedOut) return;
      if (this.#broken) return done.resolve(this.#broken);
      this.#waiting = done.resolve;
      sent = true;
      this.#keep("sent", line);
      this.#socket.write(`${line}\n`);
      await done.promise;
    });
    this.#queue = turn.catch(() => {});
    return done.promise.then((reply) => {
      clearTimeout(timer);
      if (this.#waiting === done.resolve) this.#waiting = null;
      if (reply instanceof Error) {
        if (timedOut && sent) {
          this.#broken = reply;
          this.#socket.destroy();
        }
        throw reply;
      }
      this.#keep("received", reply);
      return JSON.parse(reply) as Record<string, unknown>;
    });
  }

  /** Setup only: runs `command` as the page would, without going through the page. */
  async command(command: Command): Promise<unknown> {
    const reply = await this.request({ command });
    if ("error" in reply) throw new Error(`setup command ${command.type} failed: ${JSON.stringify(reply.error)}`);
    return reply.result;
  }

  async view(timeoutMs?: number): Promise<WorkbenchView> {
    const reply = await this.request({ query: "view" }, timeoutMs);
    if (!reply.view) throw new Error(`no core view: ${JSON.stringify(reply).slice(0, 300)}`);
    return reply.view as WorkbenchView;
  }

  async ui(timeoutMs?: number): Promise<UiReport> {
    const reply = await this.request({ query: "ui" }, timeoutMs);
    if (!reply.ui) throw new Error(`no page report: ${JSON.stringify(reply).slice(0, 300)}`);
    return reply.ui as UiReport;
  }

  async windows(): Promise<WindowInfo[]> {
    const reply = await this.request({ query: "windows" });
    return reply.windows as WindowInfo[];
  }

  close(): void {
    this.#socket.destroy();
  }
}
