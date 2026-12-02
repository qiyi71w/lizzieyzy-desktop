// The workbench stage: the wallpaper under the board and the palette the canvas panels draw with.
// Without a theme wallpaper, a custom background image or a pure background colour the stage is
// the program's own: a linen cloth in the interface theme's ground colour under translucent panels
// of that theme. A wallpaper or colour the user chose stays as it is, under Java's translucent black
// panels drawn with the dark theme's colours. The Java skins (银灰, 莫兰迪 and 石墨) are Java's own
// stage: its grey metal wallpaper (the theme's background, Java's default image) under dark glass, in
// Java's colours.
import type { BestNote, MoveRank } from "../contract/generated";
import { appearance, onAppearanceChange } from "../appearance/state";
import { javaStage, onThemeChange, resolvedTheme, skin, type ResolvedTheme, type Skin } from "./theme";
import "./stage.css";

/** What a 落子评价标记 符号 badge shows: the rank, or the note of a best move. */
export type GlyphKind = MoveRank | BestNote;

/** The bundled wallpaper the core resolves to without a theme or custom background image. */
const DEFAULT_WALLPAPER = "/assets/background.jpg";

/** The program's own wallpapers, 512 px tiles made by tools/stage_wallpapers.py: the light
 *  interface's, 暖木夜's and 墨蓝's. */
const WALLPAPERS = { light: new Image(), dark: new Image(), ink: new Image() };
WALLPAPERS.light.src = "/assets/stage-light.jpg";
WALLPAPERS.dark.src = "/assets/stage-dark.jpg";
WALLPAPERS.ink.src = "/assets/stage-ink.jpg";

/** Settles once the wallpapers can be painted (or cannot be read). */
export const stageReady: Promise<unknown> = Promise.allSettled(Object.values(WALLPAPERS).map((w) => w.decode()));

/** True when a background choice leaves the stage to the program: a skin that is not Java's, no
 *  pure colour, and the bundled wallpaper the core resolves to without a theme or custom image
 *  (`src`, that background's URL). */
export function programStage(javaSkin: boolean, pureBackground: boolean, src: string | undefined): boolean {
  return !javaSkin && !pureBackground && !!src && new URL(src, location.href).pathname === DEFAULT_WALLPAPER;
}

/** True while the committed appearance leaves the stage to the program: the stage is then the
 *  program's wallpaper for the current interface theme and the panels take its tokens. */
export function builtinStage(): boolean {
  const a = appearance();
  if (!a) return !javaStage();
  return programStage(javaStage(), a.theme.usePureBackground, a.images.background?.src);
}

/** The program's wallpaper for an interface theme: `skin` in colour mode `mode`, the current one
 *  by default. */
export function stageWallpaper(mode: ResolvedTheme = resolvedTheme(), which: Skin = skin()): HTMLImageElement {
  return mode === "light" ? WALLPAPERS.light : which === "ink" ? WALLPAPERS.ink : WALLPAPERS.dark;
}

/** The colours and the interface face the canvas panels draw with. */
export interface StagePalette {
  builtin: boolean;
  /** A card's translucent ground, the hairline between its sections, the card as it reads over
   *  the wallpaper (grounds that hide what runs under them), its edge and its shadow's colour. */
  panel: string;
  line: string;
  panelSolid: string;
  cardEdge: string;
  cardShadow: string;
  lineStrong: string;
  text: string;
  text2: string;
  text3: string;
  accent: string;
  /** The design system's interface font stack (`--ds-font`). */
  font: string;
  winrateLine: string;
  winrateMiss: string;
  /** The white engine's win-rate curve in the engine-game graph while the theme's miss colour
   *  holds its default (Java draws it in the miss colour, which here is a quiet bridge grey). */
  engineWhiteLine: string;
  scoreLine: string;
  blunderBar: string;
  commentNode: string;
  /** 胜率图 (stage.css): grid, midline, guides, Label text, readout figures and chip ground,
   *  snapshot marks, the two current markers with their ring and the area fill on either side of
   *  the midline. */
  graphGrid: string;
  graphBaseline: string;
  graphGuide: string;
  graphLabel: string;
  graphText: string;
  graphScoreText: string;
  graphChip: string;
  graphSnapshot: string;
  graphMoveMarker: string;
  graphScoreMarker: string;
  graphMarkerRing: string;
  graphFillAbove: string;
  graphFillBelow: string;
  stoneBlack: string;
  stoneBlackEdge: string;
  stoneWhite: string;
  stoneWhiteEdge: string;
  onBlack: string;
  onWhite: string;
  barGrid: string;
  gain: string;
  loss: string;
  live: string;
  idle: string;
  treeNode: string;
  treeEmpty: string;
  treeLine: string;
  treeLineOff: string;
  treeDim: string;
  /** The seven 错误节点 levels, worst to best. */
  treeNodes: string[];
  scrollThumb: string;
  /** 落子评价 colours (the board's rank marks and the tracked points' quality rings, `moveUnranked`
   *  a tracked point's ring before it is ranked) and the 指定区域 squares, the skin's (stage.css). */
  moveRank: Record<MoveRank, string>;
  moveUnranked: string;
  regionAllow: string;
  regionAvoid: string;
  /** 落子评价标记 符号: each badge's fill and the colour of its symbol (stage.css --ws-glyph-*). */
  moveGlyph: Record<GlyphKind, { fill: string; ink: string }>;
}

let cached: StagePalette | null = null;
let probe: HTMLElement | null = null;
let revision = 0;
const listeners: (() => void)[] = [];

/** The palette for the current stage and colour mode. */
export function stagePalette(): StagePalette {
  if (cached) return cached;
  const builtin = builtinStage();
  // A hidden element fixed to the theme the workbench takes (applyStage): the colour mode's on the
  // program's stage, else the dark theme's whatever the mode (a Java skin's under that skin, the
  // wallpaper cards' over a wallpaper the user chose).
  if (!probe?.isConnected) {
    probe = document.createElement("div");
    probe.id = "stage-probe";
    probe.hidden = true;
    document.documentElement.append(probe);
  }
  probe.dataset.theme = builtin ? resolvedTheme() : "dark";
  const style = getComputedStyle(probe);
  const token = (name: string) => style.getPropertyValue(name).trim();
  cached = {
    builtin,
    panel: token("--ws-panel"),
    line: token("--ws-panel-line"),
    panelSolid: token("--ws-panel-solid"),
    cardEdge: token("--ws-card-edge"),
    cardShadow: token("--ws-card-shadow"),
    lineStrong: token("--ds-line-strong"),
    text: token("--ds-text"),
    text2: token("--ds-text-2"),
    text3: token("--ds-text-3"),
    accent: token("--ds-accent"),
    font: token("--ds-font"),
    winrateLine: token("--ws-winrate-line"),
    winrateMiss: token("--ws-winrate-miss"),
    engineWhiteLine: token("--ws-engine-white-line"),
    scoreLine: token("--ws-score-line"),
    blunderBar: token("--ws-blunder-bar"),
    commentNode: token("--ws-comment-node"),
    graphGrid: token("--ws-graph-grid"),
    graphBaseline: token("--ws-graph-baseline"),
    graphGuide: token("--ws-graph-guide"),
    graphLabel: token("--ws-graph-label"),
    graphText: token("--ws-graph-text"),
    graphScoreText: token("--ws-graph-score-text"),
    graphChip: token("--ws-graph-chip"),
    graphSnapshot: token("--ws-graph-snapshot"),
    graphMoveMarker: token("--ws-graph-move-marker"),
    graphScoreMarker: token("--ws-graph-score-marker"),
    graphMarkerRing: token("--ws-graph-marker-ring"),
    graphFillAbove: token("--ws-graph-fill-above"),
    graphFillBelow: token("--ws-graph-fill-below"),
    stoneBlack: token("--ws-stone-black"),
    stoneBlackEdge: token("--ws-stone-black-edge"),
    stoneWhite: token("--ws-stone-white"),
    stoneWhiteEdge: token("--ws-stone-white-edge"),
    onBlack: token("--ws-on-black"),
    onWhite: token("--ws-on-white"),
    barGrid: token("--ws-bar-grid"),
    gain: token("--ws-gain"),
    loss: token("--ws-loss"),
    live: token("--ws-live"),
    idle: token("--ws-idle"),
    treeNode: token("--ws-tree-node"),
    treeEmpty: token("--ws-tree-empty"),
    treeLine: token("--ws-tree-line"),
    treeLineOff: token("--ws-tree-line-off"),
    treeDim: token("--ws-tree-dim"),
    treeNodes: [1, 2, 3, 4, 5, 6, 7].map((k) => token(`--ws-node-${k}`)),
    scrollThumb: token("--ws-scroll-thumb"),
    moveRank: {
      Best: token("--ws-move-best"),
      Good: token("--ws-move-good"),
      Normal: token("--ws-move-normal"),
      Inaccuracy: token("--ws-move-inaccuracy"),
      Mistake: token("--ws-move-mistake"),
      Blunder: token("--ws-move-blunder"),
    },
    moveUnranked: token("--ws-move-unranked"),
    regionAllow: token("--ws-region-allow"),
    regionAvoid: token("--ws-region-avoid"),
    moveGlyph: (() => {
      const light = token("--ws-glyph-ink-light"), dark = token("--ws-glyph-ink-dark");
      const glyph = (name: string, ink: string) => ({ fill: token(`--ws-glyph-${name}`), ink });
      return {
        Brilliant: glyph("brilliant", light),
        OnlyMove: glyph("only", light),
        Best: glyph("best", light),
        Good: glyph("good", dark),
        Normal: glyph("normal", dark),
        Inaccuracy: glyph("inaccuracy", dark),
        Mistake: glyph("mistake", light),
        Blunder: glyph("blunder", light),
      };
    })(),
  };
  return cached;
}

/** Moves on whenever the palette or the stage changes: painters include it in their repaint
 *  signatures, as they do the appearance revision. */
export function stageRevision(): number {
  return revision;
}

/** Called after the palette changed (colour mode, or the stage with the appearance). */
export function onStageChange(listener: () => void): void {
  listeners.push(listener);
}

/** The stage as the style sheets see it. The workbench is fixed to the theme its stage takes, so
 *  the interface colours a theme sets (design/palette.ts) stay off its panes: the colour mode's
 *  on the program's stage; over a wallpaper the user chose and under the Java skins the dark
 *  theme's in either colour mode, like the canvas panels beside them. */
function applyStage(): void {
  const builtin = builtinStage();
  document.documentElement.dataset.stage = builtin ? "builtin" : javaStage() ? "java" : "wallpaper";
  document.getElementById("main")?.setAttribute("data-theme", builtin ? resolvedTheme() : "dark");
}

function changed(): void {
  cached = null;
  revision++;
  applyStage();
  for (const listener of listeners) listener();
}

onAppearanceChange(changed);
onThemeChange(changed);
applyStage();
