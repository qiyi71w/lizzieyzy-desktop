// The entries' way into the 在线棋谱 window: it opens at the asked tab, or comes forward and
// switches there. Like Java's kifu frames it follows the main window's 总在最前.
import { invoke } from "@tauri-apps/api/core";
import { state } from "../app";
import { language, t } from "../i18n";
import type { OnlineRequest, OnlineTab } from "./model";

export async function openOnlineWindow(tab: OnlineTab): Promise<void> {
  const request: OnlineRequest = { tab, language: language(), title: t("OnlineKifu.title") };
  await invoke("open_online_kifu", { request, onTop: state.view?.settings.panels.alwaysOnTop ?? false });
}
