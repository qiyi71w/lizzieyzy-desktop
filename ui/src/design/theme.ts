// The document state the design tokens select on: operating system, colour mode, skin, the
// theme's 界面颜色 and type sizes. Importing this module sets data-os, data-theme, data-skin, the
// interface colours and the default type sizes; /theme-boot.js already set data-theme and
// data-skin from the same storage before the first paint. The workbench window sets the mode, the
// skins and the colours from the appearance setting; the program's other windows follow them
// through the storage they share, at once and when they open later.
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { paletteTokens, rgbaOf, SKIN_COLORS, skinColorsOf, type InterfaceColors, type SkinColors } from "./palette";

/** 外观模式: follow the system, or always light or dark; light by default. */
export type ThemeMode = "System" | "Light" | "Dark";
export type ResolvedTheme = "light" | "dark";
export type Os = "windows" | "mac" | "linux";

/** The token values the interface draws with, one per 界面主题: in light, the program's own
 *  (现代), Java's (银灰) or Java's Morandi palette (莫兰迪); in dark, the program's own (暖木夜, the
 *  modern skin's dark set), Java's Apple style (石墨) or the cool dark set (墨蓝). The same
 *  components either way; only colours and the workbench wallpaper differ. */
export type Skin = "modern" | "java" | "soft" | "graphite" | "ink";
const LIGHT_SKINS: readonly Skin[] = ["modern", "java", "soft"];
const DARK_SKINS: readonly Skin[] = ["modern", "graphite", "ink"];

/** The skins of the chosen light and dark 界面主题. */
export interface Skins {
  light: Skin;
  dark: Skin;
}

/** Where the workbench window leaves the mode, the skins and the interface colours for the other
 *  windows and for the next start (/theme-boot.js reads the first two). */
const STORE = "lizzieyzy.themeMode";
const SKINS_STORE = "lizzieyzy.skins";
const COLORS_STORE = "lizzieyzy.interfaceColors";

const systemDark = window.matchMedia("(prefers-color-scheme: dark)");
const listeners: (() => void)[] = [];
let mode = storedMode();
let skins = storedSkins();
let colors = storedColors();
/** The root style properties the interface colours set last. */
let colored: string[] = [];
/** The mode and skin the root took last, and the window ground and theme last sent to the
 *  program (the workbench window only). */
let applied = "";
let reported = "";

function storedMode(): ThemeMode {
  const stored = localStorage.getItem(STORE);
  return stored === "System" || stored === "Dark" ? stored : "Light";
}

function storedSkins(): Skins {
  let parsed: unknown;
  try {
    parsed = JSON.parse(localStorage.getItem(SKINS_STORE) ?? "null");
  } catch {
    parsed = null;
  }
  const pick = (key: string, allowed: readonly Skin[]): Skin => {
    const value: unknown = typeof parsed === "object" && parsed !== null ? Reflect.get(parsed, key) : undefined;
    return allowed.find((s) => s === value) ?? "modern";
  };
  return { light: pick("light", LIGHT_SKINS), dark: pick("dark", DARK_SKINS) };
}

function storedColors(): InterfaceColors {
  let parsed: unknown;
  try {
    parsed = JSON.parse(localStorage.getItem(COLORS_STORE) ?? "null");
  } catch {
    return SKIN_COLORS;
  }
  if (typeof parsed !== "object" || parsed === null) return SKIN_COLORS;
  const stored: object = parsed;
  const color = (key: string): number[] => {
    const value: unknown = Reflect.get(stored, key);
    return Array.isArray(value) && value.length === 3 && value.every((v) => Number.isInteger(v) && v >= 0 && v <= 255) ? value : [];
  };
  return { chrome: color("chrome"), control: color("control"), accent: color("accent"), text: color("text") };
}

export const os: Os = navigator.userAgent.includes("Windows") ? "windows" : navigator.userAgent.includes("Mac OS") ? "mac" : "linux";

/** Whether a dialog's cancel button comes before its affirmative one (DESIGN.md Buttons): after it
 *  on Windows, before it on macOS, and on Linux as the desktop's GTK dialogs order them (GNOME's
 *  cancel-first unless the desktop turns on GTK's alternative order). */
export let cancelFirst = os !== "windows";
if (os === "linux") void invoke<boolean>("gtk_cancel_first").then((first) => (cancelFirst = first));

/** The theme the tokens resolve to now, or would under `of`. */
export function resolvedTheme(of: ThemeMode = mode): ResolvedTheme {
  return of === "Dark" || (of === "System" && systemDark.matches) ? "dark" : "light";
}

/** The interface's type steps in px (DESIGN.md Typography): caption, body, title, headline. */
export interface TypeSizes {
  s: number;
  size: number;
  l: number;
  xl: number;
}

/** The type steps at 界面字体大小 `frame`: captions at that size under the platform's own body
 *  text, which at the default 12 is 13 px on macOS and 14 px on Windows and Linux (Fluent's body). */
export function typeSizes(frame: number): TypeSizes {
  const size = frame + (os === "mac" ? 1 : 2);
  return { s: frame, size, l: size + 1, xl: size + 3 };
}

/** Sets the stylesheets' --ds-size steps for 界面字体大小 `frame`. */
export function applyTypeSizes(frame: number): void {
  const sizes = typeSizes(frame);
  const root = document.documentElement.style;
  root.setProperty("--ds-size-s", `${sizes.s}px`);
  root.setProperty("--ds-size", `${sizes.size}px`);
  root.setProperty("--ds-size-l", `${sizes.l}px`);
  root.setProperty("--ds-size-xl", `${sizes.xl}px`);
}

/** Hidden elements that take one light skin's token values, whatever is set on the root. */
const probes: Partial<Record<Skin, HTMLElement>> = {};

/** A light skin's own colours, without any interface colour a theme set: what 界面颜色 starts from. */
export function skinColors(which: Skin): SkinColors {
  let probe = probes[which];
  if (!probe?.isConnected) {
    probe = document.createElement("div");
    probe.hidden = true;
    document.documentElement.append(probe);
    probes[which] = probe;
  }
  if (which === "modern") probe.dataset.theme = "light";
  else probe.dataset.skin = which;
  return skinColorsOf(getComputedStyle(probe));
}

/** Sets on the root the tokens the theme's interface colours change; they change the light
 *  interface themes only, so a dark one shows as it is. */
function applyColors(): void {
  const root = document.documentElement.style;
  for (const name of colored) root.removeProperty(name);
  colored = [];
  if (resolvedTheme() === "dark" || ![colors.chrome, colors.control, colors.accent, colors.text].some((c) => c.length > 0)) return;
  const tokens = paletteTokens(colors, skinColors(skins.light));
  colored = Object.keys(tokens);
  for (const name of colored) root.setProperty(name, tokens[name]);
}

/** The workbench window tells the program the window ground (the bars' colour) and the colour
 *  mode, so windows it opens later start in that ground instead of white, and the native title
 *  bars (macOS) follow the mode rather than the system's. */
const reports = getCurrentWindow().label === "main";

/** Sends the window ground and the native theme (none while following the system) when either
 *  differs from what the program last got. Runs on every mode change, also one that keeps the
 *  colours (跟随系统 to the same fixed mode, or back). */
function report(): void {
  if (!reports) return;
  const [r, g, b] = rgbaOf(token("--ds-chrome"));
  const theme = mode === "System" ? null : resolvedTheme();
  const key = JSON.stringify([r, g, b, theme]);
  if (key === reported) return;
  reported = key;
  void invoke("set_window_appearance", { ground: [r, g, b], theme }).catch((e: unknown) => console.error("window appearance", e));
}

function changed(): void {
  report();
  for (const listener of listeners) listener();
}

function apply(): void {
  const next = resolvedTheme();
  const current = skin();
  if (applied === `${next} ${current}`) {
    report();
    return;
  }
  applied = `${next} ${current}`;
  const root = document.documentElement;
  root.dataset.theme = next;
  root.dataset.skin = current;
  applyColors();
  changed();
}

export function setThemeMode(next: ThemeMode): void {
  mode = next;
  if (storedMode() !== next) localStorage.setItem(STORE, next);
  apply();
}

/** The skin the interface shows now: the light or the dark 界面主题's, by the colour mode. */
export function skin(): Skin {
  return skins[resolvedTheme()];
}

/** Whether `which` draws the workbench as Java does: its grey metal wallpaper under dark glass
 *  (银灰, 莫兰迪 and 石墨). */
export function javaStage(which: Skin = skin()): boolean {
  return which === "java" || which === "soft" || which === "graphite";
}

export function setSkins(next: Skins): void {
  skins = { ...next };
  const stored = JSON.stringify(skins);
  if (localStorage.getItem(SKINS_STORE) !== stored) localStorage.setItem(SKINS_STORE, stored);
  apply();
}

/** The theme's 界面颜色 (design/palette.ts); an empty colour is the skin's own. */
export function setInterfaceColors(next: InterfaceColors): void {
  const stored = JSON.stringify(next);
  if (stored === JSON.stringify(colors)) return;
  colors = next;
  if (localStorage.getItem(COLORS_STORE) !== stored) localStorage.setItem(COLORS_STORE, stored);
  applyColors();
  changed();
}

/** Called after data-theme, data-skin or the interface colours changed; canvas painters re-read
 *  their token colours here. The returned function ends the calls. */
export function onThemeChange(listener: () => void): () => void {
  listeners.push(listener);
  return () => {
    const at = listeners.indexOf(listener);
    if (at >= 0) listeners.splice(at, 1);
  };
}

/** A token's current value, e.g. token("--ds-text"). */
export function token(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

document.documentElement.dataset.os = os;
// The default 界面字体大小 until a window learns the session's.
applyTypeSizes(12);
systemDark.addEventListener("change", apply);
// Another window of the program changed the mode, the skin or the interface colours.
window.addEventListener("storage", (e) => {
  if (e.key === STORE) mode = storedMode();
  else if (e.key === SKINS_STORE) skins = storedSkins();
  else if (e.key === COLORS_STORE) {
    colors = storedColors();
    applyColors();
    changed();
    return;
  } else return;
  apply();
});
apply();
