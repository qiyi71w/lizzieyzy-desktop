// The toolbar's 在线棋谱 button: one entry for the 野狐, 腾讯 and OGS 棋谱 tabs. It opens the
// 在线棋谱 window at the platform the window last showed, through that platform's own entry (its
// core `Open` and window request), as 同步 > 野狐棋谱 / 腾讯棋谱 / OGS棋谱 do.
import { COMMANDS, type CommandEntry } from "../commands";
import { openFoxKifu } from "../foxkifu/commands";
import { t } from "../i18n";
import { openOgsKifu } from "../ogskifu/commands";
import { openTencentKifu } from "../tencentkifu/commands";
import { lastKifuTab, type KifuTab } from "./lastKifu";

const OPEN: Record<KifuTab, () => Promise<void>> = { fox: openFoxKifu, tencent: openTencentKifu, ogs: openOgsKifu };
const MENU_KEY: Record<KifuTab, string> = { fox: "Menu.foxKifu", tencent: "Menu.tencentKifu", ogs: "Menu.ogsKifu" };

/** The menu name of the platform the button opens (野狐棋谱, 腾讯棋谱, OGS棋谱), for its tip. */
export function onlineKifuTarget(): string {
  return t(MENU_KEY[lastKifuTab()]);
}

Object.assign(COMMANDS, {
  "toolbar.online-kifu": { run: () => void OPEN[lastKifuTab()]() },
} satisfies Record<string, CommandEntry>);
