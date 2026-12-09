// 此手用时 in the comment pane while an engine game's move is decided (LizzieFrame.setComment).
// The core gives the move's time as the record will take it; the pane counts on from there each
// whole second itself. The line is not part of the comment: the comment editor, copies and saves
// never see it, and the comment's own text needs no trimming.
import type { MatchMoveClockView } from "../contract/generated";
import { t } from "../i18n";

/** The view's clock and when it arrived (`performance.now()`). */
let shown: { clock: MatchMoveClockView; at: number } | null = null;
let line: HTMLElement | null = null;
let timer: number | null = null;

function elapsedMs(): number {
  if (!shown) return 0;
  const { clock, at } = shown;
  return clock.elapsed_ms + (clock.running ? performance.now() - at : 0);
}

function paint(): void {
  if (!line) return;
  const text = `${t("SGFParse.moveTime")}${Math.floor(elapsedMs() / 1000)}${t("SGFParse.seconds")}`;
  if (line.textContent !== text) line.textContent = text;
}

/** Repaints at the next whole second while the engine is thinking. */
function schedule(): void {
  if (timer !== null) window.clearTimeout(timer);
  timer = null;
  if (!shown?.clock.running) return;
  timer = window.setTimeout(() => {
    timer = null;
    paint();
    schedule();
  }, 1000 - (elapsedMs() % 1000));
}

/** Shows `clock` in `host` (#commentText) after the rendered comment, before any AI 解说; removes
 *  the line when there is none. A clock object already shown keeps counting from its arrival, as
 *  repaints of the same view pass it again. */
export function showMoveClock(host: HTMLElement, clock: MatchMoveClockView | null): void {
  if (!clock) {
    shown = null;
    schedule();
    line?.remove();
    return;
  }
  if (shown?.clock !== clock) {
    shown = { clock, at: performance.now() };
    schedule();
  }
  if (!line) {
    line = document.createElement("div");
    line.className = "move-clock";
  }
  // Rendering the comment replaces the pane's content, which takes the line with it.
  if (!host.contains(line)) {
    const comment = host.querySelector(".sgf-comment");
    if (comment) comment.after(line);
    else host.prepend(line);
  }
  paint();
}
