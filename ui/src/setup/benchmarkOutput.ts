// 性能优化's benchmark output, as the published views carry it: each view only the lines the UI has
// not received (a full view all kept lines), numbered from the run's first line.
import type { BenchmarkOutput } from "../contract/generated";

export class OutputLog {
  /** The run the lines belong to; null before any output arrived. */
  taskId: number | null = null;
  /** The kept lines, oldest first; `lines[0]` is line number `omitted`. */
  readonly lines: string[] = [];
  /** The oldest lines not kept. */
  omitted = 0;

  /** Adds a published part. A new run, or a part that does not follow the kept lines (views
   *  published before a reloaded window's full one), starts over from that part. */
  apply(part: BenchmarkOutput): void {
    const end = this.omitted + this.lines.length;
    if (part.taskId !== this.taskId || part.start > end) {
      this.taskId = part.taskId;
      this.lines.splice(0, this.lines.length, ...part.lines);
      this.omitted = part.start;
    } else {
      this.lines.push(...part.lines.slice(end - part.start));
    }
    const dropped = Math.min(Math.max(part.omitted - this.omitted, 0), this.lines.length);
    if (dropped) { this.lines.splice(0, dropped); this.omitted += dropped; }
  }

  /** Every line ever added: the number after the last kept line. */
  get end(): number { return this.omitted + this.lines.length; }
}
