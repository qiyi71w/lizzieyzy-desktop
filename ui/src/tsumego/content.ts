// What the panel holds for a session: the engine's line, the page the session is at, what the last
// action said and the bottom row. The window around it (panel.ts) knows none of the pages.
import type { TsumegoSessionView } from "../contract/generated";
import { editPage } from "./edit";
import { footer } from "./footer";
import { noteOutlived } from "./model";
import { noteList, ui } from "./parts";
import { secondPage } from "./second";
import { solvePage } from "./solve";
import { statusLine } from "./status";
import { studyPage } from "./study";

export interface PanelContent {
  elements: HTMLElement[];
  show(s: TsumegoSessionView): void;
  /** The control a session that starts, or another page of it, gives the keyboard to. */
  first(s: TsumegoSessionView): string;
  /** Another session, mode or phase: from its first page. */
  reset(): void;
  /** Another problem or study: what was typed and refused, or is still being answered, was the last
   *  one's. */
  forget(): void;
}

export function panelContent(): PanelContent {
  const status = statusLine();
  const solve = solvePage();
  const second = secondPage();
  const edit = editPage();
  const study = studyPage();
  const pages = [solve, second, edit, study];
  const note = noteList("tsumego.notes");
  const bottom = footer();
  /** The note that moves were cleared, once the line it speaks of is seen empty. */
  let cleared: typeof ui.note = null;
  const pageOf = (s: TsumegoSessionView) => (s.study ? study : s.phase === "Editing" ? edit : ui.second ? second : solve);

  return {
    elements: [status.el, ...pages.map((p) => p.el), note.el, bottom.el],
    show(s: TsumegoSessionView): void {
      const page = pageOf(s);
      status.show(s);
      if (page === second) status.el.hidden = true;
      for (const p of pages) p.el.hidden = p !== page;
      page.show(s);
      if (ui.note && noteOutlived(ui.note, s, ui.note === cleared)) ui.note = null;
      cleared = s.trail?.steps.length ? null : ui.note;
      note.show(ui.note ? [ui.note] : []);
      bottom.show(s);
    },
    first: (s: TsumegoSessionView) => (s.phase === "Editing" ? (s.problem_stone_count ? "tsumego.finish" : "tsumego.capture") : ui.second && !s.study ? "tsumego.toTrail" : "tsumego.analysis"),
    reset(): void {
      ui.second = false;
      ui.menu = null;
    },
    forget(): void {
      second.clear();
      study.clear();
    },
  };
}
