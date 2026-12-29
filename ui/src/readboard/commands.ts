// Board synchronization in the workbench: 同步 > 棋盘同步工具(Alt+O) on Windows or 同步 >
// 棋盘同步工具(简易版) on macOS and Linux (the core's view names the platform's tool, see tool.ts),
// its settings, the helper update confirmation and the helper's one-shot notices. The core owns
// the helper, its settings and the update; this module only asks and shows.
import { registerViewHandler, run, state } from "../app";
import { COMMANDS, type CommandEntry } from "../commands";
import type { ReadBoardNotice } from "../contract/generated";
import { chooseSave, message, options } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { toolShortcut } from "./tool";

// showReadBoardGmaUnsupportedOnce: a hard-coded Chinese literal in Java, not a resource.
registerProduct({
  ZhCn: { readBoardGmaUnsupported: "该模式仅支持 KataGo" },
  ZhTw: { readBoardGmaUnsupported: "此模式僅支援 KataGo" },
  EnUs: { readBoardGmaUnsupported: "This mode only supports KataGo" },
  JaJp: { readBoardGmaUnsupported: "このモードは KataGo のみ対応しています" },
  KoKr: { readBoardGmaUnsupported: "이 모드는 KataGo만 지원합니다" },
  ThTh: { readBoardGmaUnsupported: "โหมดนี้รองรับเฉพาะ KataGo" },
});

// 棋盘同步工具 ended unsuccessfully, or 棋盘同步工具(简易版) is missing or did not start: this
// product's messages (Java showed the exception's own text, and nothing when the native tool
// ended). {0} is the system's reason, {1} the 诊断与日志 dialog's title.
registerProduct({
  ZhCn: {
    readBoardNativeFailed: "棋盘同步工具意外退出：{0}。详细信息见“{1}”中的 app.log。",
    readBoardSimplifiedMissing: "无法打开棋盘同步工具(简易版)：本程序的安装中缺少它的文件。请重新安装 LizzieYzy Next。",
    readBoardSimplifiedLoadFailed: "棋盘同步工具(简易版)未能启动：{0}。详细信息见“{1}”中的 app.log。",
  },
  ZhTw: {
    readBoardNativeFailed: "棋盤同步工具意外結束：{0}。詳細資訊見「{1}」中的 app.log。",
    readBoardSimplifiedMissing: "無法開啟棋盤同步工具(簡易版)：本程式的安裝中缺少它的檔案。請重新安裝 LizzieYzy Next。",
    readBoardSimplifiedLoadFailed: "棋盤同步工具(簡易版)未能啟動：{0}。詳細資訊見「{1}」中的 app.log。",
  },
  EnUs: {
    readBoardNativeFailed: "Board synchronization tool closed unexpectedly: {0}. See app.log in {1} for details.",
    readBoardSimplifiedMissing: "Board synchronization tool(Simplified) can't open: its files are missing from this installation. Reinstall LizzieYzy Next.",
    readBoardSimplifiedLoadFailed: "Board synchronization tool(Simplified) didn't start: {0}. See app.log in {1} for details.",
  },
  JaJp: {
    readBoardNativeFailed: "碁盤同期ツールが予期せず終了しました：{0}。詳細は「{1}」の app.log を確認してください。",
    readBoardSimplifiedMissing: "碁盤同期ツール (簡易版) を開けません。このインストールにはツールのファイルがありません。LizzieYzy Next を再インストールしてください。",
    readBoardSimplifiedLoadFailed: "碁盤同期ツール (簡易版) を起動できませんでした：{0}。詳細は「{1}」の app.log を確認してください。",
  },
  KoKr: {
    readBoardNativeFailed: "바둑판 동기화 도구가 예기치 않게 종료되었습니다: {0}. 자세한 내용은 '{1}'의 app.log를 확인하세요.",
    readBoardSimplifiedMissing: "바둑판 동기화 도구(간단한)를 열 수 없습니다. 이 설치에 도구 파일이 없습니다. LizzieYzy Next를 다시 설치하세요.",
    readBoardSimplifiedLoadFailed: "바둑판 동기화 도구(간단한)를 시작하지 못했습니다: {0}. 자세한 내용은 '{1}'의 app.log를 확인하세요.",
  },
  ThTh: {
    readBoardNativeFailed: "เครื่องมือซิงโครไนซ์บอร์ดปิดตัวลงโดยไม่คาดคิด: {0} ดูรายละเอียดได้ใน app.log ที่ \"{1}\"",
    readBoardSimplifiedMissing: "เปิดเครื่องมือซิงโครไนซ์บอร์ด (แบบง่าย) ไม่ได้ เพราะการติดตั้งนี้ไม่มีไฟล์ของเครื่องมือ โปรดติดตั้ง LizzieYzy Next ใหม่",
    readBoardSimplifiedLoadFailed: "เครื่องมือซิงโครไนซ์บอร์ด (แบบง่าย) เริ่มทำงานไม่ได้: {0} ดูรายละเอียดได้ใน app.log ที่ \"{1}\"",
  },
});

/** LizzieFrame.openBoardSync / openReadBoardJava (f718484e LizzieFrame.java:2335-2349): the
 *  platform's tool; without it the core answers with the tool's own notice. A running helper is
 *  stopped and started again. */
function openBoardSync(): void {
  void run({ type: "ReadBoard", op: { type: "Open" } });
}

Object.assign(COMMANDS, {
  // Menu.readBoard (Menu.java:4246-4259), shown on Windows.
  "sync.board": { run: openBoardSync },
  // Menu.readBoardJava (f718484e Menu.java:4119-4128), shown on macOS and Linux.
  "menu.readBoardJava": { run: openBoardSync },
  // 同步 > 棋盘同步工具选项 (Menu.java:4353-4392): checks read when the menu opens.
  "menu.alwaysKeepBoardStatSync": {
    run: () => void run({ type: "ReadBoard", op: { type: "SetAlwaysSyncBoardStat", enabled: !state.view?.readboard.always_sync_board_stat } }),
    checked: () => state.view?.readboard.always_sync_board_stat ?? true,
  },
  "menu.readBoardGetFocus": {
    run: () => void run({ type: "ReadBoard", op: { type: "SetGetFocus", enabled: !state.view?.readboard.get_focus } }),
    checked: () => state.view?.readboard.get_focus ?? true,
  },
  // 设置 > 同步时不播放落子声 (Menu.java:5547-5556).
  "menu.notPlaySoundInSync": {
    run: () => void run({ type: "ReadBoard", op: { type: "SetNoSoundInSync", enabled: !state.view?.readboard.no_sound_in_sync } }),
    checked: () => state.view?.readboard.no_sound_in_sync ?? true,
  },
} satisfies Record<string, CommandEntry>);

/** Input.java VK_O (f718484e): Alt+O opens the platform's tool, in the main window and in
 *  浮动主棋盘, whose keys come here (Ctrl+O, checked first, is not this). */
export function handleReadBoardKey(e: KeyboardEvent): boolean {
  if (e.code !== "KeyO" || !e.altKey || e.ctrlKey || e.metaKey) return false;
  const entry = toolShortcut(state.view?.readboard.kind ?? null);
  if (entry) COMMANDS[entry].run();
  return true;
}

/** Java's String.format with %s, in order. */
function fill(text: string, args: string[]): string {
  let k = 0;
  return text.replace(/%s/g, () => args[k++] ?? "");
}

/** The Message dialog (Utils.showMsg / SMessage) for a notice. Literal t() calls keep the keys in
 *  the Java string extraction. */
function noticeText(n: ReadBoardNotice): string {
  if (n.type === "GmaUnsupported") return product("readBoardGmaUnsupported");
  if (n.type === "NativeFailed") return product("readBoardNativeFailed", n.detail, t("DiagnosticsDialog.title"));
  if (n.type === "SimplifiedMissing") return product("readBoardSimplifiedMissing");
  if (n.type === "SimplifiedLoadFailed") return product("readBoardSimplifiedLoadFailed", n.detail, t("DiagnosticsDialog.title"));
  const texts: Record<string, string> = {
    // restartReadBoardAfterHostedUpdate (LizzieFrame.java:2921-2940).
    "ReadBoard.updateInstallSucceeded": t("ReadBoard.updateInstallSucceeded"),
    "ReadBoard.updateInstallRestartFailed": t("ReadBoard.updateInstallRestartFailed"),
    "ReadBoard.updateInstallFailed": t("ReadBoard.updateInstallFailed"),
    // The helper failed to start, or is older than 220430 (ReadBoard.java:616-617, 866-867).
    "ReadBoard.loadFailed": t("ReadBoard.loadFailed"),
    "ReadBoard.versionCheckFaied": t("ReadBoard.versionCheckFaied"),
    // No helper next to the program (FunctionSearch's reason, shown for the menu and Alt+O).
    "FunctionSearch.unavailable.readBoard": t("FunctionSearch.unavailable.readBoard"),
    // showForegroundEngineLeaseConflict (ReadBoard.java:1242-1250).
    "AnalysisSettings.reuseStatus.existing_lease": t("AnalysisSettings.reuseStatus.existing_lease"),
  };
  return fill(texts[n.key] ?? t(n.key), n.args);
}

/** The offer the confirmation is showing or was answered for, so a republished view does not ask
 *  again; a later offer (after this one cleared) asks anew. */
let asked: string | null = null;
/** The pondering notice (by arming) on the screen or answered, likewise. */
let askedPondering: number | null = null;

/** LizzieFrame.showReadBoardWebSocketPonderingNotice (LizzieFrame.java:3576-3605): an information
 *  option dialog, 确定 the default; closing it answers neither. */
function askPondering(generation: number): void {
  const choices: [string, string][] = [
    [t("LizzieFrame.confirm"), "readboard.pondering.confirm"],
    [t("ReadBoard.websocketPonderingNotice.suppress"), "readboard.pondering.suppress"],
  ];
  void options(t("ReadBoard.websocketPonderingNotice.title"), t("ReadBoard.websocketPonderingNotice.message"), choices, 0, "info").then((chosen) => {
    const decision = chosen === 0 ? "Confirm" : chosen === 1 ? "Suppress" : "Dismiss";
    return run({ type: "ReadBoard", op: { type: "AnswerPonderingNotice", generation, decision } });
  });
}

registerViewHandler((view) => {
  for (const n of view.readboard.notices) void message(t("Message.title"), noticeText(n));
  const pondering = view.readboard.pondering_notice;
  if (pondering !== null && pondering !== askedPondering) askPondering(pondering);
  askedPondering = pondering;
  const offer = view.readboard.update_offer;
  if (offer === null) {
    asked = null;
    return;
  }
  if (offer === asked) return;
  asked = offer;
  // confirmHostedReadBoardUpdate (LizzieFrame.java:2864-2897): JOptionPane YES_NO, warning; any
  // answer but YES (closing included) declines.
  void chooseSave(t("ReadBoard.updateInstallConfirmTitle"), fill(t("ReadBoard.updateInstallConfirmMessage"), [offer]), product("yes"), product("no")).then((accept) =>
    run({ type: "ReadBoard", op: { type: "AnswerUpdate", accept } }),
  );
});
