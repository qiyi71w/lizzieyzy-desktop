// The 棋谱 platform the 在线棋谱 window last showed (野狐, 腾讯 or OGS), which the toolbar's single
// 在线棋谱 button opens again. The window writes it whenever one of those tabs shows; the main
// window reads it. Both windows share the origin's localStorage, so the choice outlives a restart.
import type { OnlineTab } from "./model";

export const KIFU_TABS = ["fox", "tencent", "ogs"] as const;
export type KifuTab = (typeof KIFU_TABS)[number];

const STORE = "lizzie-online-kifu-platform";

function isKifuTab(tab: string | null): tab is KifuTab {
  return (KIFU_TABS as readonly string[]).includes(tab ?? "");
}

/** The platform last shown; 野狐 (the first, as in the menu) before any was. */
export function lastKifuTab(): KifuTab {
  const stored = localStorage.getItem(STORE);
  return isKifuTab(stored) ? stored : "fox";
}

/** Remembers `tab` when it is a 棋谱 platform; 链接 and 弈客直播 leave the choice as it was. */
export function rememberKifuTab(tab: OnlineTab): void {
  if (isKifuTab(tab) && localStorage.getItem(STORE) !== tab) localStorage.setItem(STORE, tab);
}
