// The follow's status texts (OnlineText): a Java resource key with its arguments, composed the way
// the Java code concatenates them, or this product's own message (`Online.*`) for what Java has no
// resource for: its hard-coded Chinese statuses, here in every interface language.
import type { LiveGameView, OnlineText } from "../contract/generated";
import { product, registerProduct, t } from "../i18n/index.ts";

// Online.uniteNeedsPage: 对局室 (#/unite/<room>) follows through the page's own requests; without
// the 弈客 page webview there is nothing to poll.
// Online.source.*: the 弈客 source a status names (`syncStatusPrefix`, OnlineDialog.java:4541-4561),
// `{0}` of the started / move texts below; `{1}` is the room in the `InRoom` ones.
// Online.proxyWarningTitle: the title of the proxy warning (OnlineDialog.java:483-492).
// Online.live.*: the live list's 状态 (YikeLiveGame), with a finished game's result shown instead.
registerProduct({
  ZhCn: {
    "Online.uniteNeedsPage": "对局室需要在弈客网页窗口中打开后才能同步。",
    "Online.source.yikeUnite": "弈客对弈",
    "Online.source.yikeNewLive": "弈客直播(新)",
    "Online.source.yikeLive": "弈客直播",
    "Online.source.yikeGame": "弈客对局",
    "Online.started": "{0} 已启动",
    "Online.startedInRoom": "{0} 房间 {1} 已启动",
    "Online.moveInRoom": "{0} 房间 {1} 第 {2} 手",
    "Online.urlUnrecognized": "URL 无法识别",
    "Online.fetchFailed": "拉取异常: {0}",
    "Online.httpStatus": "game-server 响应 HTTP {0}",
    "Online.parseFailed": "解析响应失败: {0}",
    "Online.stopped": "已停止同步",
    "Online.noSyncTask": "无同步任务",
    "Online.proxyWarningTitle": "网络代理设置",
    "Online.live.upcoming": "直播预告",
    "Online.live.live": "正在直播",
    "Online.live.finished": "已结束",
    "Online.live.unknown": "未知",
  },
  ZhTw: {
    "Online.uniteNeedsPage": "對局室需要在弈客網頁視窗中開啟後才能同步。",
    "Online.source.yikeUnite": "弈客對弈",
    "Online.source.yikeNewLive": "弈客直播(新)",
    "Online.source.yikeLive": "弈客直播",
    "Online.source.yikeGame": "弈客對局",
    "Online.started": "{0} 已啟動",
    "Online.startedInRoom": "{0} 房間 {1} 已啟動",
    "Online.moveInRoom": "{0} 房間 {1} 第 {2} 手",
    "Online.urlUnrecognized": "URL 無法識別",
    "Online.fetchFailed": "擷取異常: {0}",
    "Online.httpStatus": "game-server 回應 HTTP {0}",
    "Online.parseFailed": "解析回應失敗: {0}",
    "Online.stopped": "已停止同步",
    "Online.noSyncTask": "無同步任務",
    "Online.proxyWarningTitle": "網路代理設定",
    "Online.live.upcoming": "直播預告",
    "Online.live.live": "正在直播",
    "Online.live.finished": "已結束",
    "Online.live.unknown": "未知",
  },
  EnUs: {
    "Online.uniteNeedsPage": "Open the game room in the Yike web window to sync it.",
    "Online.source.yikeUnite": "Yike play",
    "Online.source.yikeNewLive": "Yike live (new)",
    "Online.source.yikeLive": "Yike live",
    "Online.source.yikeGame": "Yike game",
    "Online.started": "{0}: started",
    "Online.startedInRoom": "{0}, room {1}: started",
    "Online.moveInRoom": "{0}, room {1}: move {2}",
    "Online.urlUnrecognized": "URL not recognized",
    "Online.fetchFailed": "Fetch failed: {0}",
    "Online.httpStatus": "game-server responded with HTTP {0}",
    "Online.parseFailed": "Could not read the response: {0}",
    "Online.stopped": "Sync stopped",
    "Online.noSyncTask": "Nothing is being synced",
    "Online.proxyWarningTitle": "Network proxy settings",
    "Online.live.upcoming": "Upcoming",
    "Online.live.live": "Live",
    "Online.live.finished": "Finished",
    "Online.live.unknown": "Unknown",
  },
  JaJp: {
    "Online.uniteNeedsPage": "対局ルームを同期するには、Yike の Web ウィンドウで開いてください。",
    "Online.source.yikeUnite": "Yike (弈客) 対戦",
    "Online.source.yikeNewLive": "Yike (弈客) ライブ（新）",
    "Online.source.yikeLive": "Yike (弈客) ライブ",
    "Online.source.yikeGame": "Yike (弈客) 対局",
    "Online.started": "{0}：開始しました",
    "Online.startedInRoom": "{0} ルーム {1}：開始しました",
    "Online.moveInRoom": "{0} ルーム {1}：{2} 手目",
    "Online.urlUnrecognized": "URL を認識できません",
    "Online.fetchFailed": "取得エラー: {0}",
    "Online.httpStatus": "game-server の応答: HTTP {0}",
    "Online.parseFailed": "応答を解析できませんでした: {0}",
    "Online.stopped": "同期を停止しました",
    "Online.noSyncTask": "同期中の対局はありません",
    "Online.proxyWarningTitle": "ネットワークプロキシ設定",
    "Online.live.upcoming": "配信予定",
    "Online.live.live": "ライブ中",
    "Online.live.finished": "終了",
    "Online.live.unknown": "不明",
  },
  KoKr: {
    "Online.uniteNeedsPage": "대국방은 Yike 웹 창에서 연 뒤에 동기화할 수 있습니다.",
    "Online.source.yikeUnite": "Yike 대전",
    "Online.source.yikeNewLive": "Yike 생중계(새)",
    "Online.source.yikeLive": "Yike 생중계",
    "Online.source.yikeGame": "Yike 대국",
    "Online.started": "{0}: 시작됨",
    "Online.startedInRoom": "{0} 방 {1}: 시작됨",
    "Online.moveInRoom": "{0} 방 {1}: {2}수",
    "Online.urlUnrecognized": "URL을 인식할 수 없습니다",
    "Online.fetchFailed": "가져오기 오류: {0}",
    "Online.httpStatus": "game-server 응답: HTTP {0}",
    "Online.parseFailed": "응답을 해석하지 못했습니다: {0}",
    "Online.stopped": "동기화를 중지했습니다",
    "Online.noSyncTask": "동기화 중인 대국이 없습니다",
    "Online.proxyWarningTitle": "네트워크 프록시 설정",
    "Online.live.upcoming": "중계 예정",
    "Online.live.live": "생중계 중",
    "Online.live.finished": "종료",
    "Online.live.unknown": "알 수 없음",
  },
  ThTh: {
    "Online.uniteNeedsPage": "ต้องเปิดห้องเกมในหน้าต่างเว็บ Yike ก่อนจึงจะซิงค์ได้",
    "Online.source.yikeUnite": "Yike ห้องเล่น",
    "Online.source.yikeNewLive": "Yike ไลฟ์ (ใหม่)",
    "Online.source.yikeLive": "Yike ไลฟ์",
    "Online.source.yikeGame": "Yike เกม",
    "Online.started": "{0}: เริ่มแล้ว",
    "Online.startedInRoom": "{0} ห้อง {1}: เริ่มแล้ว",
    "Online.moveInRoom": "{0} ห้อง {1}: ตาที่ {2}",
    "Online.urlUnrecognized": "ไม่รู้จัก URL นี้",
    "Online.fetchFailed": "ดึงข้อมูลผิดพลาด: {0}",
    "Online.httpStatus": "game-server ตอบกลับ HTTP {0}",
    "Online.parseFailed": "อ่านการตอบกลับไม่ได้: {0}",
    "Online.stopped": "หยุดการซิงค์แล้ว",
    "Online.noSyncTask": "ไม่มีการซิงค์ที่กำลังทำงาน",
    "Online.proxyWarningTitle": "การตั้งค่าพร็อกซีเครือข่าย",
    "Online.live.upcoming": "กำหนดการไลฟ์",
    "Online.live.live": "กำลังไลฟ์",
    "Online.live.finished": "จบแล้ว",
    "Online.live.unknown": "ไม่ทราบ",
  },
});

/** Literal t() calls keep the keys the core sends in the Java string extraction. */
function javaText(key: string): string {
  switch (key) {
    case "YikeLiveDialog.loading": return t("YikeLiveDialog.loading");
    case "YikeLiveDialog.loaded": return t("YikeLiveDialog.loaded");
    case "YikeLiveDialog.loadFailed": return t("YikeLiveDialog.loadFailed");
    case "YikeLiveDialog.noSelection": return t("YikeLiveDialog.noSelection");
    case "YikeLiveDialog.syncNoSgf": return t("YikeLiveDialog.syncNoSgf");
    case "YikeLiveDialog.syncing": return t("YikeLiveDialog.syncing");
    case "YikeLiveDialog.syncedWatching": return t("YikeLiveDialog.syncedWatching");
    case "YikeLiveDialog.syncedFinished": return t("YikeLiveDialog.syncedFinished");
    case "YikeLiveDialog.syncFailed": return t("YikeLiveDialog.syncFailed");
    case "YikeLiveDialog.curveCompleting": return t("YikeLiveDialog.curveCompleting");
    case "YikeLiveDialog.curveWaiting": return t("YikeLiveDialog.curveWaiting");
    case "YikeLiveDialog.curveUpdated": return t("YikeLiveDialog.curveUpdated");
    case "YikeLiveDialog.curveUpToDate": return t("YikeLiveDialog.curveUpToDate");
    case "YikeLiveDialog.curveFailed": return t("YikeLiveDialog.curveFailed");
    case "OnlineDialog.lblError.text": return t("OnlineDialog.lblError.text");
    default: return t(key);
  }
}

/** String.format's %s / %d and MessageFormat's {n}, in argument order. */
function substitute(template: string, args: string[]): { text: string; used: boolean } {
  let next = 0;
  let used = false;
  const text = template
    .replace(/%[sd]/g, () => { used = true; return args[next++] ?? ""; })
    .replace(/\{(\d+)\}/g, (_, n: string) => { used = true; return args[Number(n)] ?? ""; });
  return { text, used };
}

/** The statuses that name their source first (`Online.source.<name>`). */
const NAMES_SOURCE: Record<string, true> = { "Online.started": true, "Online.startedInRoom": true, "Online.moveInRoom": true };

export function onlineText(text: OnlineText): string {
  const { key, args } = text;
  if (key.startsWith("Online.")) {
    const [source, ...rest] = args;
    return NAMES_SOURCE[key] ? product(key, product(`Online.source.${source}`), ...rest) : product(key, ...args);
  }
  switch (key) {
    // loaded + " " + N + " " + loadedSuffix (YikeLiveDialog.java:241-247).
    case "YikeLiveDialog.loaded":
      return `${javaText(key)} ${args[0] ?? ""} ${t("YikeLiveDialog.loadedSuffix")}`;
    // syncNoSgf + " " + game name (YikeLiveDialog.java:292-295); the core's own one has no name.
    case "YikeLiveDialog.syncNoSgf":
      return args.length ? `${javaText(key)} ${args[0]}` : javaText(key);
  }
  const template = javaText(key);
  const { text: filled, used } = substitute(template, args);
  // The rest append ": " + detail (loadFailed, syncing, syncFailed, curveFailed).
  return used || args.length === 0 ? filled : `${template}: ${args.join(": ")}`;
}

/** The live list's 状态 cell: `*` for a pinned game, then its status, or a finished game's result
 *  as the server gives it. */
export function liveStatusText(g: LiveGameView): string {
  const pin = g.pinned ? "*" : "";
  switch (g.status) {
    case "Upcoming": return pin + product("Online.live.upcoming");
    case "Live": return pin + product("Online.live.live");
    case "Finished": return pin + (g.result ?? product("Online.live.finished"));
    case "Unknown": return pin + product("Online.live.unknown");
  }
}
