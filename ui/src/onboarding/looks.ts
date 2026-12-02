// 界面主题 and 棋盘与棋子: the controls of 设置 > 主题, applied as they change (a SetAppearanceSettings
// each), as 显示 > 外观主题 does. 界面主题 is 外观模式 and the light and dark interface themes;
// 棋盘与棋子 the board and stone pictures, 纯色 and 其他图片… of the current theme (written into it as
// 设置 > 主题 writes it, a bundled theme included), 立体棋子 and the theme's 棋子阴影大小, over a
// preview drawn like the board, and 落子评价标记 (色点 or 符号, a display setting), its marks on
// the preview's stones.
import { run, state } from "../app";
import { appearanceCatalog, chooseAppearanceImage } from "../contract/client";
import type { AppearanceCatalog, AppearanceSettings, BestNote, MoveRank, MoveRankStyle, ThemeSettings, WorkbenchView } from "../contract/generated";
import { drawRankMark } from "../workbench/paint";
import { stepper } from "../design/stepper";
import { onThemeChange, resolvedTheme } from "../design/theme";
import { groupTitle, row, segmented, switchRow } from "../engine/controls";
import { product, t } from "../i18n";
import { cssColor, DARK_INTERFACE_SKINS, LIGHT_INTERFACE_SKINS, opaque } from "../appearance/model";
import { DARK_INTERFACES, DEFAULT_PATHS, drawPreviewStone, interfaceList, LIGHT_INTERFACES, loadPreviewImages, MODES, pathControl, pictureAddress, pictureValue, previewPicture, rankStyleChoices, themeName, tilePicture, tiles } from "../appearance/page";
import { icon } from "../design/icons";
import type { LoadedImages } from "../appearance/state";
import { softStoneShadow } from "../appearance/stones";
import { el, pageHead, type GuideContext, type Step } from "./step";
import { languageRow } from "./welcome";

/** One change of the appearance and the current theme's values, the rest as they are. */
async function applyLooks(settings: Partial<AppearanceSettings>, theme: Partial<ThemeSettings> = {}): Promise<void> {
  const v = state.view;
  if (!v) return;
  await run({ type: "SetAppearanceSettings", settings: { ...v.settings.appearance, ...settings }, theme: { ...v.settings.theme, ...theme } });
}

/** A row whose control takes the whole line under its name. */
function wideRow(host: HTMLElement, title: string, control: HTMLElement): HTMLElement {
  const line = row(host, title, "", control);
  line.classList.add("ob-wide");
  return line;
}

export function interfaceStep(ctx: GuideContext): Step {
  const element = el("section", "ob-page");
  pageHead(element, product("obInterfaceTitle"), product("obInterfaceLead"));
  if (ctx.reopen) languageRow(element, ctx);
  groupTitle(element, product("obLooks"));
  const a = state.view!.settings.appearance;
  const mode = segmented("guide-appearance-mode", MODES.map((m) => [m, t(`Menu.appearanceMode${m}`)]), a.mode);
  for (const input of mode.inputs) {
    input.dataset.key = `guide.appearance.mode.${input.value}`;
    input.addEventListener("change", () => void applyLooks({ mode: mode.value() }));
  }
  row(element, t("Menu.appearanceMode"), product("themeModeSub"), mode.el);
  const light = interfaceList(product("themeLightList"), "guide.appearance.light", LIGHT_INTERFACES, () => void applyLooks({ lightInterface: light.get() }));
  light.set(a.lightInterface);
  wideRow(element, product("themeLightList"), light.root);
  const dark = interfaceList(product("themeDarkList"), "guide.appearance.dark", DARK_INTERFACES, () => void applyLooks({ darkInterface: dark.get() }));
  dark.set(a.darkInterface);
  wideRow(element, product("themeDarkList"), dark.root);
  // 正在使用 follows what the interface shows.
  const markInUse = () => {
    const now = state.view?.settings.appearance;
    if (!now) return;
    const shown = resolvedTheme();
    light.mark(shown === "light" ? now.lightInterface : null);
    dark.mark(shown === "dark" ? now.darkInterface : null);
  };
  markInUse();
  const stop = onThemeChange(markInUse);
  return {
    element,
    update(view) {
      const now = view.settings.appearance;
      for (const input of mode.inputs) input.checked = input.value === now.mode;
      light.set(now.lightInterface);
      dark.set(now.darkInterface);
      markInUse();
    },
    primary: () => ({ label: product("obNext"), enabled: true }),
    commit: async () => true,
    dispose: stop,
  };
}

/** The preview's stones on the lower left corner of a board: column, row from the bottom, black. */
const SAMPLE: [number, number, boolean][] = [[3, 3, true], [2, 5, false], [5, 2, false], [5, 3, true], [4, 4, false], [6, 3, false], [15, 3, true], [13, 2, false], [16, 5, false], [9, 3, true], [10, 4, false], [16, 2, true], [8, 5, true], [2, 2, false], [17, 3, false]];

/** 落子评价 marks on some of SAMPLE's stones, one of each kind. */
const SAMPLE_MARKS: [number, number, MoveRank, BestNote | null][] = [
  [3, 3, "Best", null], [5, 2, "Good", null], [4, 4, "Normal", null], [9, 3, "Best", "Brilliant"],
  [10, 4, "Inaccuracy", null], [15, 3, "Best", "OnlyMove"], [13, 2, "Mistake", null], [16, 5, "Blunder", null],
];

/** The preview: the board picture over the whole canvas (or its pure colour), the lines of a 19×19
 *  board's lower left corner every 30 px, its star points and SAMPLE's stones as the board draws
 *  them (立体棋子's shadows first, under every stone), and SAMPLE_MARKS in `style`. */
function paintSample(canvas: HTMLCanvasElement, v: ThemeSettings, images: LoadedImages, enhanced: boolean, style: MoveRankStyle): void {
  const w = canvas.clientWidth || 580, h = 200;
  const dpr = window.devicePixelRatio || 1;
  canvas.width = Math.round(w * dpr);
  canvas.height = Math.round(h * dpr);
  const g = canvas.getContext("2d")!;
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  if (images.board && !v.usePureBoard) {
    const b = images.board, scale = Math.max(w / b.naturalWidth, h / b.naturalHeight);
    g.drawImage(b, (w - b.naturalWidth * scale) / 2, (h - b.naturalHeight * scale) / 2, b.naturalWidth * scale, b.naturalHeight * scale);
  } else {
    g.fillStyle = cssColor(opaque(v.pureBoardColor));
    g.fillRect(0, 0, w, h);
  }
  const square = 30, x0 = 25, edge = h - 22;
  const at = (i: number, j: number) => [x0 + i * square, edge - j * square];
  g.strokeStyle = "rgba(0,0,0,.72)";
  g.lineWidth = 1;
  g.beginPath();
  for (let i = 0; i < 19; i++) { g.moveTo(x0 + i * square + 0.5, 0); g.lineTo(x0 + i * square + 0.5, edge + 0.5); }
  for (let j = 0; j < 7; j++) { g.moveTo(x0, edge - j * square + 0.5); g.lineTo(w, edge - j * square + 0.5); }
  g.stroke();
  g.fillStyle = "rgba(0,0,0,.8)";
  for (const i of [3, 9, 15]) { const [x, y] = at(i, 3); g.beginPath(); g.arc(x + 0.5, y + 0.5, 3, 0, Math.PI * 2); g.fill(); }
  const radius = square / 2 - 1;
  if (enhanced && v.showStoneShadow) for (const [i, j] of SAMPLE) { const [x, y] = at(i, j); softStoneShadow(g, x + 0.5, y + 0.5, radius, v.shadowSize); }
  for (const [i, j, black] of SAMPLE) {
    const [x, y] = at(i, j);
    const img = black ? previewPicture(images.black, images.blackVariants, i, j, enhanced) : previewPicture(images.white, images.whiteVariants, i, j, enhanced);
    drawPreviewStone(g, x, y, radius, black, img, v, enhanced);
  }
  for (const [i, j, rank, note] of SAMPLE_MARKS) {
    const [x, y] = at(i, j);
    drawRankMark(g, { rank, note }, x, y, square, style);
  }
}

/** The tile the current theme's board or stones are: 纯色, a shipped picture's theme, or 其他图片…. */
function choices(catalog: AppearanceCatalog | null, theme: string, v: ThemeSettings): { board: string; stones: string } {
  if (!catalog) return { board: "", stones: "" };
  const replaced = catalog.themes.find((e) => e.name === theme)?.replaced_images ?? [];
  const address = (value: string, fallback: string) => pictureAddress(theme, replaced, value, fallback);
  const board = address(v.boardImage, DEFAULT_PATHS.board);
  const black = address(v.blackStoneImage, DEFAULT_PATHS.black), white = address(v.whiteStoneImage, DEFAULT_PATHS.white);
  return {
    board: v.usePureBoard ? "pure" : catalog.boards.find((b) => b.addresses.includes(board))?.theme ?? "other",
    stones: v.usePureStone ? "pure" : catalog.stones.find((s) => s.pairs.some(([b, w]) => b === black && w === white))?.theme ?? "other",
  };
}

/** The board and stones as 完成 names them. */
export async function boardSummary(view: WorkbenchView): Promise<{ board: string; stones: string }> {
  const catalog = await appearanceCatalog().catch(() => null);
  const chosen = choices(catalog, view.settings.appearance.theme, view.settings.theme);
  const name = (id: string) => id === "pure" ? product("themePickPure") : id === "other" || id === "" ? product("obOwnPicture") : themeName(id);
  return { board: name(chosen.board), stones: name(chosen.stones) };
}

export function boardStep(_ctx: GuideContext): Step {
  const element = el("section", "ob-page");
  pageHead(element, product("obBoardTitle"), product("obBoardLead", `${t("Menu.settings")} > ${t("Menu.theme")}`));
  const wrap = el("div", "ob-preview");
  const canvas = el("canvas");
  canvas.dataset.key = "guide.board.preview";
  canvas.setAttribute("role", "img");
  canvas.setAttribute("aria-label", product("obBoardPreview"));
  wrap.append(canvas);
  element.append(wrap);
  let catalog: AppearanceCatalog | null = null;
  const replaced = () => catalog?.themes.find((e) => e.name === state.view?.settings.appearance.theme)?.replaced_images ?? [];
  const theme = () => state.view!.settings.appearance.theme;

  groupTitle(element, product("obPictures"));
  const boardTiles = tiles(product("obBoard"), "guide.board", "guide.board.pure", (id) => void pickBoard(id));
  wideRow(element, product("obBoard"), boardTiles.root);
  const stoneTiles = tiles(product("themeStones"), "guide.stones", "guide.stones.pure", (id) => void pickStones(id));
  stoneTiles.pure.append(el("span", "appearance-flat-stone black"), el("span", "appearance-flat-stone white"));
  wideRow(element, product("themeStones"), stoneTiles.root);
  // Black's and White's own pictures, each on its own (设置 > 主题's 黑棋图片 and 白棋图片).
  const stonePath = (key: string, field: "blackStoneImage" | "whiteStoneImage") => {
    const path = pathControl(key, () => void applyLooks({}, { usePureStone: false, [field]: path.input.value }));
    return path;
  };
  const blackPath = stonePath("guide.blackStoneImage", "blackStoneImage");
  row(element, t("ConfigDialog2.modern.theme.blackStoneImage"), product("themeStonePathSub"), blackPath.root);
  const whitePath = stonePath("guide.whiteStoneImage", "whiteStoneImage");
  row(element, t("ConfigDialog2.modern.theme.whiteStoneImage"), product("themeStonePathSub"), whitePath.root);

  groupTitle(element, product("obDepthGroup"));
  const depth = switchRow(element, product("themeDepth"), product("themeDepthSub"), false);
  depth.input.dataset.key = "guide.enhancedStones";
  depth.input.addEventListener("change", () => void applyLooks({ enhancedStones: depth.input.checked }));
  const size = el("input");
  size.type = "number";
  size.min = "1";
  size.max = "150";
  size.step = "1";
  size.dataset.key = "guide.shadowSize";
  const shadow = switchRow(element, t("ConfigDialog2.modern.theme.shadow"), product("themeShadowSub"), false, stepper(size), "%");
  shadow.input.dataset.key = "guide.showStoneShadow";
  shadow.input.addEventListener("change", () => void applyLooks({}, { showStoneShadow: shadow.input.checked }));
  // JSpinner(85, 1, 150, 1): a value outside it returns to the saved one.
  size.addEventListener("change", () => {
    const n = Number(size.value);
    if (size.value === "" || !Number.isInteger(n) || n < 1 || n > 150) size.value = String(state.view?.settings.theme.shadowSize ?? 85);
    else void applyLooks({}, { shadowSize: n });
  });

  // 落子评价标记 applies to every theme, unlike the rest of the page.
  groupTitle(element, product("obMarksGroup"), product("obMarksNote"));
  const rankStyle = segmented("guide-rank-style", rankStyleChoices(), state.view!.settings.display.moveRankStyle);
  for (const input of rankStyle.inputs) {
    input.dataset.key = `guide.moveRankStyle.${input.value}`;
    input.addEventListener("change", () => {
      const display = state.view?.settings.display;
      if (display) void run({ type: "SetDisplaySettings", settings: { ...display, moveRankStyle: rankStyle.value() } });
    });
  }
  row(element, product("rankStyle"), product("rankStyleSub"), rankStyle.el);

  async function pickBoard(id: string) {
    if (id === "pure") return applyLooks({}, { usePureBoard: true });
    if (id === "other") {
      const path = await chooseAppearanceImage();
      if (path) await applyLooks({}, { usePureBoard: false, boardImage: path });
      else show(state.view!);
      return;
    }
    const board = catalog?.boards.find((b) => b.theme === id);
    if (board) await applyLooks({}, { usePureBoard: false, boardImage: pictureValue(theme(), replaced(), board.addresses, DEFAULT_PATHS.board) });
  }
  async function pickStones(id: string) {
    if (id === "pure") return applyLooks({}, { usePureStone: true });
    if (id === "other") {
      // As 设置 > 主题: 其他图片… chooses Black's picture; White's has its own row.
      if (!(await blackPath.choose())) { showing = ""; show(state.view!); }
      return;
    }
    const set = catalog?.stones.find((s) => s.theme === id);
    if (!set) return;
    const [black, white] = set.pairs.find(([b]) => b.startsWith(`/themes/${theme()}/`)) ?? set.pairs[0];
    await applyLooks({}, { usePureStone: false, blackStoneImage: pictureValue(theme(), replaced(), [black], DEFAULT_PATHS.black), whiteStoneImage: pictureValue(theme(), replaced(), [white], DEFAULT_PATHS.white) });
  }

  let painted = "";
  /** The settings the controls last showed: views that change nothing of them leave the page. */
  let showing = "";
  let images: LoadedImages = {};
  let generation = 0;
  /** 其他图片… shows the user's own picture while it is the choice (as 设置 > 主题 does). */
  const otherPictures = () => {
    const v = state.view;
    if (!v) return;
    const chosen = choices(catalog, v.settings.appearance.theme, v.settings.theme);
    boardTiles.other.replaceChildren(chosen.board === "other" && images.board ? tilePicture(images.board.src) : icon("open"));
    const stones = chosen.stones === "other" ? [images.black, images.white].filter((img) => img !== undefined) : [];
    stoneTiles.other.replaceChildren(stones.length > 0 ? tilePicture(...stones.map((img) => img.src)) : icon("open"));
  };
  const repaint = async (view: WorkbenchView) => {
    const a = view.settings.appearance, v = view.settings.theme;
    const shown = resolvedTheme();
    const which = shown === "light" ? LIGHT_INTERFACE_SKINS[a.lightInterface] : DARK_INTERFACE_SKINS[a.darkInterface];
    const key = JSON.stringify([a.theme, v.boardImage, v.blackStoneImage, v.whiteStoneImage, view.settings.theme_files_revision, a.customBoardImage]);
    if (key !== painted) {
      painted = key;
      const mine = ++generation;
      const loaded = await loadPreviewImages(a, v, shown, which);
      if (mine !== generation) return;
      images = loaded.images;
      otherPictures();
      paintSample(canvas, state.view!.settings.theme, images, state.view!.settings.appearance.enhancedStones, state.view!.settings.display.moveRankStyle);
      const more = await loaded.variants;
      if (mine !== generation) return;
      images = { ...images, ...more };
    }
    paintSample(canvas, state.view!.settings.theme, images, state.view!.settings.appearance.enhancedStones, state.view!.settings.display.moveRankStyle);
  };
  /** The controls and the preview as the settings are. */
  const show = (view: WorkbenchView) => {
    const sig = JSON.stringify([view.settings.theme, view.settings.appearance, view.settings.display.moveRankStyle, view.settings.theme_files_revision, !!catalog, resolvedTheme()]);
    if (sig === showing) return;
    showing = sig;
    const v = view.settings.theme;
    const chosen = choices(catalog, view.settings.appearance.theme, v);
    boardTiles.show(chosen.board);
    stoneTiles.show(chosen.stones);
    boardTiles.pure.style.backgroundColor = cssColor(opaque(v.pureBoardColor));
    depth.input.checked = view.settings.appearance.enhancedStones;
    shadow.input.checked = v.showStoneShadow;
    if (document.activeElement !== size) size.value = String(v.shadowSize);
    size.disabled = !v.showStoneShadow;
    for (const input of rankStyle.inputs) input.checked = input.value === view.settings.display.moveRankStyle;
    // The paths as saved (one being typed stays), off while the stones are 纯色 (as 设置 > 主题).
    for (const [path, value] of [[blackPath, v.blackStoneImage], [whitePath, v.whiteStoneImage]] as const) {
      if (document.activeElement !== path.input) path.input.value = value;
      path.input.disabled = path.browse.disabled = v.usePureStone;
    }
    otherPictures();
    void repaint(view);
  };
  void appearanceCatalog().then((c) => {
    catalog = c;
    boardTiles.setShipped(c.boards.map((b) => ({ id: b.theme, name: themeName(b.theme), picture: tilePicture(b.addresses[0]) })));
    stoneTiles.setShipped(c.stones.map((s) => ({ id: s.theme, name: themeName(s.theme), picture: tilePicture(...s.pairs[0]) })));
    if (state.view) show(state.view);
  }, () => undefined);
  if (state.view) show(state.view);
  return {
    element,
    update: show,
    // The canvas has its width once the page is in the window.
    shown: () => { if (state.view) { painted = ""; showing = ""; show(state.view); } },
    primary: () => ({ label: product("obNext"), enabled: true }),
    commit: async () => true,
  };
}
