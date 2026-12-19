// 浮动主棋盘 / 浮动小棋盘 (IndependentMainBoard / IndependentSubBoard) window ↔ main window contract.
// The main window owns the projection and every interaction state (hovered candidate, the sub
// board's candidate and branch length): it sends each window the scene to paint and applies the
// pointer and key input the window reports. A window keeps only its own frame state (lock,
// always-on-top, the press it is dragging the window with).
import type { AppearanceSettings, IndependentBoard, Language, Point, SlotThumbnail, ThemeSettings } from "../contract/generated";
import type { BoardScene, NamesReport, SubBoardScene } from "./paint";

/** Window labels (src-tauri INDEPENDENT_MAIN_WINDOW / INDEPENDENT_SUB_WINDOW). */
export const INDEPENDENT_LABELS: Record<IndependentBoard, string> = { Main: "independent-main", Sub: "independent-sub" };
/** Main window → window. */
export const INDEPENDENT_DATA_EVENT = "independent-board-data";
/** Window → main window. */
export const INDEPENDENT_INPUT_EVENT = "independent-board-input";
/** Main window → window: paint a picture of the window (getIndependMainBoardToClipboard /
 *  getIndependSubBoardToClipboard); answered with the `picture` input carrying the same `id`. */
export const INDEPENDENT_PICTURE_EVENT = "independent-board-picture";

/** The view a scene was built from: the document, its revision and the shown node. */
export type ScenePosition = Omit<SlotThumbnail, "png">;

/** BoardScene over the wire: the kept-beyond-limit points as an array. */
export type WireBoardScene = Omit<BoardScene, "unlimited"> & { unlimited: string[] };
export type IndependentPayload = {
  /** The position the scene shows; a picture answer reports the one it was painted from. */
  shows: ScenePosition;
  language: Language;
  /** The committed appearance the window paints with (its board, stones and fonts). */
  appearance: AppearanceSettings;
  theme: ThemeSettings;
  /** SettingsView.theme_files_revision. */
  themeFilesRevision: number;
  /** The lock button (independent-mainboard-locked / independent-subboard-locked): no moving
   *  or resizing by dragging. */
  locked: boolean;
  /** The always-on-top button's state (independent-main-board-top / -sub-board-top). */
  onTop: boolean;
} & (
  | {
      board: "Main";
      /** The main board's margin ratio (mainMarginRatio: isBigMargin, widened for 棋盘坐标). */
      marginRatio: number;
      /** 启用拖动棋子: a press on a stone drags the stone instead of the window. */
      allowDrag: boolean;
      /** Input.selectMode: a lit region button makes a press select a region, like Alt. */
      selectMode: boolean;
      scene: WireBoardScene;
    }
  | { board: "Sub"; scene: SubBoardScene }
);

/** The key fields a forwarded KeyboardEvent is rebuilt from. */
export interface KeyInit {
  key: string;
  code: string;
  altKey: boolean;
  ctrlKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
  repeat: boolean;
}

/** `record`: the record of the scene the window showed when the input was made (null before its
 *  first scene). */
export type IndependentInput = { board: IndependentBoard; record: number | null } & (
  | { type: "ready" }
  /** The pointer over the main board, in intersection units from the top-left intersection;
   *  `pressed` while a button is held (mouseDragged). */
  | { type: "hover"; fx: number; fy: number; pressed: boolean }
  | { type: "enter" }
  | { type: "leave" }
  /** `sx`, `sy`: the pressed screen point (CSS px), where a popup opens; `onNames` when it is on
   *  the players' names as the window last drew them (BoardRenderer.isOnPlayerName). */
  | { type: "press"; point: Point | null; button: number; detail: number; alt: boolean; sx: number; sy: number; onNames: boolean; targetVersion?: string }
  | { type: "release"; point: Point | null; button: number }
  /** A region selection's press dragged (selectDragged) or released (`end`, selectReleased): the
   *  points it covers, and `point` the intersection under the pointer (局部研究's region runs to
   *  it); `click` is an Alt release where it was pressed (mouseClicked's 清除区域). */
  | { type: "select"; range: { from: Point; to: Point } | null; point: Point | null; end: boolean; click: boolean }
  | { type: "wheel"; down: boolean }
  | { type: "key"; kind: "keydown" | "keyup"; init: KeyInit }
  /** The window's close button (btnClose): the same as closing the window. */
  | { type: "close" }
  /** The lock / always-on-top buttons. */
  | { type: "lock" }
  | { type: "top" }
  /** The answer to INDEPENDENT_PICTURE_EVENT: base64 PNG of the window's client area, opaque,
   *  in CSS pixels, labelled with the position of the scene painted into it; null when the
   *  window has nothing painted yet. */
  | { type: "picture"; id: number; picture: SlotThumbnail | null }
  /** The names the window drew and where (window client coordinates), sent when they change,
   *  for the acceptance probe. */
  | { type: "names"; names: NamesReport | null }
);
