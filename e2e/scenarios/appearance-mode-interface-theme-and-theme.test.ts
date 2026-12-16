// 外观: 显示 > 外观主题 > 外观模式 switches the page from 浅色 to 深色 and back to 浅色; 设置 > 主题
// (综合设置 at 主题外观) then picks another light 界面主题 (银灰) and another theme (Java 柔和), each
// saved with 保存设置. After each change the core holds the setting, the settings file has it, and
// the page is styled by it: its colour mode, its interface skin, the theme's mark palette and the
// bars' colour they resolve to.

import { chooseOption } from "../harness/controls.ts";
import { scenario } from "../harness/scenario.ts";
import type { Observation, Session } from "../harness/session.ts";

/** The page's skin of each 界面主题 used here (ui/src/appearance/model.ts). */
const SKIN = { Modern: "modern", Wood: "modern", Silver: "java" } as const;
/** The bundled theme with Java's Morandi palette, and its name in the theme list. */
const SOFT_THEME = "java-soft";
const SOFT_THEME_NAME = "Java 柔和";

function savedAppearance(s: Session): Record<string, unknown> | undefined {
  return s.savedSettings()?.appearance as Record<string, unknown> | undefined;
}

function page(o: Observation) {
  const a = o.ui.appearance;
  if (!a) throw new Error("the page report has no appearance: not an acceptance build that reports it");
  return a;
}

async function chooseMode(s: Session, mode: "Light" | "Dark"): Promise<void> {
  await s.input.click("Menu.viewMenu");
  await s.input.click("Menu.appearanceTheme");
  await s.input.click("Menu.appearanceMode");
  await s.input.click(`Menu.appearanceMode${mode}`);
}

async function openThemePage(s: Session): Promise<void> {
  await s.input.click("Menu.settings");
  await s.input.click("Menu.theme");
  await s.waitFor("综合设置 open at 主题外观", (o) => o.ui.dialogs.length === 1 && o.ui.targets.some((t) => t.key === "settings.theme.current"));
}

scenario("appearance mode, interface theme and theme restyle the page and are saved", {}, async (s) => {
  const light = await s.waitFor("the page in the light mode", (o) =>
    o.view.settings.appearance.mode === "Light" && o.view.settings.appearance.lightInterface === "Modern" &&
    page(o).theme === "light" && page(o).skin === SKIN.Modern && o);
  const lightChrome = page(light).chrome;

  await chooseMode(s, "Dark");
  await s.waitFor("深色: the core, the settings file and the page in the dark mode (木纹)", (o) =>
    o.view.settings.appearance.mode === "Dark" && savedAppearance(s)?.mode === "Dark" && o.view.settings.appearance.darkInterface === "Wood" &&
    page(o).theme === "dark" && page(o).skin === SKIN.Wood && page(o).chrome !== lightChrome);
  await chooseMode(s, "Light");
  await s.waitFor("浅色: the core, the settings file and the page back in the light mode", (o) =>
    o.view.settings.appearance.mode === "Light" && savedAppearance(s)?.mode === "Light" && page(o).theme === "light" && page(o).chrome === lightChrome);

  await openThemePage(s);
  await s.input.click("settings.appearance.lightInterface.Silver");
  await s.waitFor("银灰 chosen in the draft, the page not yet restyled", (o) =>
    o.ui.targets.find((t) => t.key === "settings.appearance.lightInterface.Silver")?.checked === true && page(o).skin === SKIN.Modern);
  await s.input.click("settings.apply");
  await s.waitFor("银灰 saved: the core, the settings file and the page's skin", (o) =>
    o.ui.dialogs.length === 0 && o.view.settings.appearance.lightInterface === "Silver" && savedAppearance(s)?.lightInterface === "Silver" &&
    page(o).theme === "light" && page(o).skin === SKIN.Silver && page(o).chrome !== lightChrome);

  await openThemePage(s);
  await chooseOption(s, "settings.theme.current", SOFT_THEME_NAME, (text) => text === SOFT_THEME_NAME || text === SOFT_THEME);
  await s.input.click("settings.apply");
  await s.waitFor("Java 柔和 saved: the core, the settings file and the page's mark palette", (o) =>
    o.ui.dialogs.length === 0 && o.view.settings.appearance.theme === SOFT_THEME && savedAppearance(s)?.theme === SOFT_THEME &&
    page(o).marks === "morandi" && page(o).skin === SKIN.Silver);
});
