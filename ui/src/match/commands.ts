// 引擎对战 entries of the command catalog (Menu.java 对局 menu 2979-2990 and 3097-3159, the double
// menu's 新对局 popup 9109-9135 and Input.java Alt+E), and the match's one-shot messages and 胜率图
// request.
// Rust owns the match; this module sends Match commands and shows its view.
import { registerViewHandler, run, state } from "../app";
import { COMMANDS, type CommandEntry } from "../commands";
import { writeMatchWinrate } from "../contract/client";
import type { MatchCommand, MatchNotice, MatchOutcomeView, MatchSaveFailures, MatchScoreView, MatchView, MatchWinrateImageRequest } from "../contract/generated";
import { ask, message } from "../dialogs";
import { format, product, registerProduct, t } from "../i18n";
import { messageNoModal, openEngineGameDialog, openManual, reviseBatchLimit } from "./dialogs";
import { parameterFailures, parametersPanelOpen } from "./parameters";
import { openingLocateReason } from "../search/locateRules";
import { matchActive, matchUi, sideName } from "./state";
import { forbiddenStopText, gomokuDrawShortText } from "../game/gomokuEnd";
import { categoryStopText } from "../engine/category";

function match(op: MatchCommand) {
  return run({ type: "Match", op });
}

/** EngineGameDesktop.stop / togglePause: nothing without a match. */
function stopMatch(): void {
  if (matchActive()) void match({ type: "Stop" });
}

function toggleMatchPause(): void {
  if (matchActive()) void match({ type: "Pause" });
}

registerProduct({
  ZhCn: {
    matchOpeningDuringGame: "人机对局正在进行，打开“引擎对局”会结束这盘棋。请先结束对局，再查看开局参数。",
    matchOpeningDuringCoach: "AI 陪练正在进行，打开“引擎对局”会结束陪练。请先结束陪练，再查看开局参数。",
    matchOpeningNeedsAnalysis: "开局广度和开局激进度只用于分析模式的引擎对局。在“引擎对局”的“更多设置”中选择“分析模式”后，这两项才会出现。",
  },
  ZhTw: {
    matchOpeningDuringGame: "人機對局正在進行，開啟「引擎對局」會結束這盤棋。請先結束對局，再查看開局參數。",
    matchOpeningDuringCoach: "AI 陪練正在進行，開啟「引擎對局」會結束陪練。請先結束陪練，再查看開局參數。",
    matchOpeningNeedsAnalysis: "開局廣度和開局激進度只用於分析模式的引擎對局。在「引擎對局」的「更多設定」中選擇「分析模式」後，這兩項才會出現。",
  },
  EnUs: {
    matchOpeningDuringGame: "A game against the engine is in progress, and opening the Engine game dialog would end it. End the game first, then look at the opening parameters.",
    matchOpeningDuringCoach: "AI Coach is in progress, and opening the Engine game dialog would end it. End AI Coach first, then look at the opening parameters.",
    matchOpeningNeedsAnalysis: "Opening breadth and opening aggressiveness apply only to analysis-mode engine games. Choose “Analyze mode” under “More settings” in the Engine game dialog to show them.",
  },
  JaJp: {
    matchOpeningDuringGame: "エンジンとの対局中です。「エンジン同士の対局設定」を開くとこの対局は終了します。対局を終えてから開始時のパラメータを確認してください。",
    matchOpeningDuringCoach: "AI コーチの最中です。「エンジン同士の対局設定」を開くと AI コーチは終了します。AI コーチを終えてから開始時のパラメータを確認してください。",
    matchOpeningNeedsAnalysis: "開始時の幅と開始時の積極性は、分析モードのエンジン対局でのみ使われます。「エンジン同士の対局設定」の「詳細設定」で「分析モード」を選ぶと表示されます。",
  },
  KoKr: {
    matchOpeningDuringGame: "엔진과의 대국이 진행 중이며, [신규대국(AI끼리)]를 열면 이 대국이 끝납니다. 대국을 먼저 끝낸 뒤 시작 매개변수를 확인하세요.",
    matchOpeningDuringCoach: "AI 코치가 진행 중이며, [신규대국(AI끼리)]를 열면 AI 코치가 끝납니다. AI 코치를 먼저 끝낸 뒤 시작 매개변수를 확인하세요.",
    matchOpeningNeedsAnalysis: "시작 폭과 시작 공격성은 분석 모드 엔진 대국에서만 쓰입니다. [신규대국(AI끼리)]의 [추가설정]에서 [분석 모드]를 고르면 나타납니다.",
  },
  ThTh: {
    matchOpeningDuringGame: "กำลังเล่นเกมกับเอนจินอยู่ การเปิดหน้าต่าง “เกมเอนจิน” จะจบเกมนี้ โปรดจบเกมก่อน แล้วจึงดูพารามิเตอร์เริ่มต้น",
    matchOpeningDuringCoach: "กำลังใช้โค้ช AI อยู่ การเปิดหน้าต่าง “เกมเอนจิน” จะจบการฝึกกับโค้ช AI โปรดจบการฝึกก่อน แล้วจึงดูพารามิเตอร์เริ่มต้น",
    matchOpeningNeedsAnalysis: "ความกว้างเริ่มต้นและความก้าวร้าวเริ่มต้นใช้กับเกมเอนจินในโหมดวิเคราะห์เท่านั้น เลือก “โหมดวิเคราะห์” ใน “การตั้งค่าเพิ่มเติม” ของหน้าต่าง “เกมเอนจิน” แล้วจึงจะแสดง",
  },
});

Object.assign(COMMANDS, {
  "menu.newEngineGame": { run: () => void openEngineGameDialog() },
  "match.opening-wrn": { run: () => void openEngineGameDialog("wrn"), disabledReason: () => openingLocateReason(state.view) },
  "match.opening-pda": { run: () => void openEngineGameDialog("pda"), disabledReason: () => openingLocateReason(state.view) },
  "menu.breakEngineGame": { run: stopMatch },
  "menu.pauseEngineGame": { run: toggleMatchPause },
  "menu.changeEngineGameNumbers": { run: () => void reviseBatchLimit() },
  "menu.intervention": { run: openManual },
} satisfies Record<string, CommandEntry>);

/** Input.keyPressed VK_E with Alt: LizzieFrame.startEngineGameDialog. True when handled. */
export function handleMatchKey(e: KeyboardEvent): boolean {
  if (e.code !== "KeyE" || !e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return false;
  void openEngineGameDialog();
  return true;
}

const firstWins = (s: MatchScoreView) => s.first_black_wins + s.first_white_wins;
const secondWins = (s: MatchScoreView) => s.second_black_wins + s.second_white_wins;

/** EngineManager.writeToFile's title (1962-1978): score, engines, the first engine's win rate and
 *  its two-sigma Wilson interval over the games played. */
function batchTitle(score: MatchScoreView, games: number, first: string, second: string): string {
  const a = firstWins(score), b = secondWins(score);
  const wr = a + b === 0 ? 0 : a / (a + b);
  const zxwr2 = (wr + 4 / (2 * games)) / (1 + 4 / games);
  const zxwrc2 = (2 * Math.sqrt((wr * (1 - wr)) / games + 4 / (2 * games * (2 * games)))) / (1 + 4 / games);
  return `${a}:${b} ${first} VS ${second}${t("EngineGameInfo.titleWinRate")}${(wr * 100).toFixed(1)}% 2σ ${(zxwr2 * 100).toFixed(2)}%±${(zxwrc2 * 100).toFixed(2)}%`;
}

function saveText(o: MatchOutcomeView): string {
  return o.saved_record ? `,${t("EngineGameInfo.engineGameEndHintKifuPos")}${o.games_dir}` : "";
}

function saveFailureText(s: MatchSaveFailures): string {
  const lines = [];
  if (s.unsaved_records) lines.push(`${product("matchUnsavedRecords")}: ${s.unsaved_records}`);
  if (s.unsaved_images) lines.push(`${product("matchUnsavedImages")}: ${s.unsaved_images}`);
  if (s.summary_failed) lines.push(product("matchSummaryFailed"));
  if (s.folder_unavailable) lines.push(product("folderUnavailable"));
  return lines.join("\n");
}

/** The batch end message (EngineManager.java:2196-2211, 2297-2325). */
function batchEndText(o: MatchOutcomeView, m: MatchView): string {
  const s = o.score;
  let passAndMove = "";
  if (s.double_passes > 0) passAndMove = `${t("EngineGameInfo.doublePassGame")}${s.double_passes}`;
  if (s.max_moves > 0) passAndMove += `${passAndMove ? " " : ""}${t("EngineGameInfo.outOfMoveGame")}${s.max_moves}`;
  // A Gomoku batch also counts its draws (a full board, both sides passing in a row).
  if (s.draws > 0) passAndMove += `${passAndMove ? " " : ""}${t("EngineGameInfo.gomokuDraw")}: ${s.draws}`;
  return `${t("EngineGameInfo.batchGameEndAndScore")}${m.first_name}   ${firstWins(s)}:${secondWins(s)}   ${m.second_name}${passAndMove ? " " : ""}${passAndMove}${saveText(o)}`;
}

/** The single game end message (EngineManager.java:2326-2360). */
function gameEndText(o: MatchOutcomeView, m: MatchView): string {
  let text = t("EngineGameInfo.gameFinished");
  if (o.end === "MaxMoves") text += t("EngineGameInfo.finishedByMoves");
  else if (o.end === "DoublePass") text += t("EngineGameInfo.finishedByDoublePass");
  else if (o.end === "Draw") text += gomokuDrawShortText(o.draw);
  else if (o.winner === "White") text += `${t("GameInfoDialog.white")}(${sideName(m, false)})${t("EngineGameInfo.finishedWin")}`;
  else text += `${t("GameInfoDialog.black")}(${sideName(m, true)})${t("EngineGameInfo.finishedWin")}`;
  return text + saveText(o);
}

registerProduct({
  ZhCn: {
    matchStart: "引擎对局未能开始",
    matchUnsavedRecords: "未保存的棋谱（SGF）",
    matchUnsavedImages: "未保存的胜率图",
    matchSummaryFailed: "批次结果未保存",
    matchNotLoaded: "未成功加载",
    matchClosed: "异常关闭",
    matchLimit: "未成功加载。服务拒绝连接：连接数超过上限。",
    matchRefused: "未成功加载。服务拒绝了连接。",
    matchDisconnected: "未成功加载。连接已断开。",
    matchTimeout: "准备超时。",
    matchSshDenied: "未成功加载。SSH 登录被拒绝。",
    matchSshPassword: "未成功加载。未保存 SSH 密码。",
    matchIkaPassword: "未成功加载。未保存 iKataGo 密码。",
    matchIkaUser: "未成功加载。缺少 iKataGo 用户名。",
    matchLoadTimeout: "未成功加载。等待引擎就绪超时。",
    matchTimeRejected: "引擎拒绝了用时设置。",
    matchSetupRejected: "引擎拒绝了开局设置。",
    matchUnreachable: "未成功加载。无法连接服务。",
    matchToken: "未成功加载。未能获取连接令牌。",
    matchWeight: "未成功加载。服务没有所选权重。",
    matchUnavailable: "引擎暂时无法参赛。",
    matchRestore: "未能恢复对局前的设置。请重新启动此引擎后再使用。",
    matchParamRejected: "参数未获确认",
  },
  ZhTw: {
    matchStart: "引擎對局未能開始",
    matchUnsavedRecords: "未儲存的棋譜（SGF）",
    matchUnsavedImages: "未儲存的勝率圖",
    matchSummaryFailed: "批次結果未儲存",
    matchNotLoaded: "未成功載入",
    matchClosed: "異常關閉",
    matchLimit: "未成功載入。服務拒絕連線：連線數超過上限。",
    matchRefused: "未成功載入。服務拒絕了連線。",
    matchDisconnected: "未成功載入。連線已中斷。",
    matchTimeout: "準備逾時。",
    matchSshDenied: "未成功載入。SSH 登入遭拒。",
    matchSshPassword: "未成功載入。未儲存 SSH 密碼。",
    matchIkaPassword: "未成功載入。未儲存 iKataGo 密碼。",
    matchIkaUser: "未成功載入。缺少 iKataGo 使用者名稱。",
    matchLoadTimeout: "未成功載入。等待引擎就緒逾時。",
    matchTimeRejected: "引擎拒絕了用時設定。",
    matchSetupRejected: "引擎拒絕了開局設定。",
    matchUnreachable: "未成功載入。無法連線至服務。",
    matchToken: "未成功載入。無法取得連線權杖。",
    matchWeight: "未成功載入。服務沒有所選權重。",
    matchUnavailable: "引擎暫時無法參賽。",
    matchRestore: "未能還原對局前的設定。請重新啟動此引擎後再使用。",
    matchParamRejected: "參數未獲確認",
  },
  EnUs: {
    matchStart: "The engine game did not start",
    matchUnsavedRecords: "SGF records not saved",
    matchUnsavedImages: "Winrate graphs not saved",
    matchSummaryFailed: "The batch summary was not saved.",
    matchNotLoaded: "Failed to load.",
    matchClosed: "Closed unexpectedly.",
    matchLimit: "Failed to load. The service refused the connection because the connection limit was exceeded.",
    matchRefused: "Failed to load. The service refused the connection.",
    matchDisconnected: "Failed to load. The connection closed.",
    matchTimeout: "Preparation timed out.",
    matchSshDenied: "Failed to load. SSH login was rejected.",
    matchSshPassword: "Failed to load. No SSH password is saved.",
    matchIkaPassword: "Failed to load. No iKataGo password is saved.",
    matchIkaUser: "Failed to load. The iKataGo username is missing.",
    matchLoadTimeout: "Failed to load. Timed out waiting for the engine to become ready.",
    matchTimeRejected: "The engine rejected the time settings.",
    matchSetupRejected: "The engine rejected the game setup.",
    matchUnreachable: "Failed to load. Could not reach the service.",
    matchToken: "Failed to load. Could not get a connection token.",
    matchWeight: "Failed to load. The service lacks the selected weights.",
    matchUnavailable: "The engine is unavailable.",
    matchRestore: "Could not restore the pre-game settings. Restart this engine before using it again.",
    matchParamRejected: "Parameter not confirmed",
  },
  JaJp: {
    matchStart: "エンジン対局を開始できませんでした",
    matchUnsavedRecords: "保存できなかった棋譜（SGF）",
    matchUnsavedImages: "保存できなかった勝率グラフ",
    matchSummaryFailed: "一括対局の集計結果を保存できませんでした。",
    matchNotLoaded: "読み込めませんでした。",
    matchClosed: "異常終了しました。",
    matchLimit: "読み込めませんでした。接続数の上限を超えたため、サービスが接続を拒否しました。",
    matchRefused: "読み込めませんでした。サービスが接続を拒否しました。",
    matchDisconnected: "読み込めませんでした。接続が切れました。",
    matchTimeout: "準備がタイムアウトしました。",
    matchSshDenied: "読み込めませんでした。SSH ログインが拒否されました。",
    matchSshPassword: "読み込めませんでした。SSH のパスワードが保存されていません。",
    matchIkaPassword: "読み込めませんでした。iKataGo のパスワードが保存されていません。",
    matchIkaUser: "読み込めませんでした。iKataGo のユーザー名がありません。",
    matchLoadTimeout: "読み込めませんでした。エンジンの準備がタイムアウトしました。",
    matchTimeRejected: "エンジンが持ち時間の設定を拒否しました。",
    matchSetupRejected: "エンジンが対局設定を拒否しました。",
    matchUnreachable: "読み込めませんでした。サービスに接続できません。",
    matchToken: "読み込めませんでした。接続トークンを取得できません。",
    matchWeight: "読み込めませんでした。選択した重みがサービスにありません。",
    matchUnavailable: "エンジンを使用できません。",
    matchRestore: "対局前の設定に戻せませんでした。このエンジンを再起動してから使用してください。",
    matchParamRejected: "パラメータを確認できませんでした",
  },
  KoKr: {
    matchStart: "엔진 대국을 시작하지 못했습니다",
    matchUnsavedRecords: "저장하지 못한 기보(SGF)",
    matchUnsavedImages: "저장하지 못한 승률 그래프",
    matchSummaryFailed: "일괄 대국 결과를 저장하지 못했습니다.",
    matchNotLoaded: "불러오지 못했습니다.",
    matchClosed: "비정상적으로 종료되었습니다.",
    matchLimit: "불러오지 못했습니다. 연결 수 한도를 초과해 서비스가 연결을 거부했습니다.",
    matchRefused: "불러오지 못했습니다. 서비스가 연결을 거부했습니다.",
    matchDisconnected: "불러오지 못했습니다. 연결이 끊어졌습니다.",
    matchTimeout: "준비 시간이 초과되었습니다.",
    matchSshDenied: "불러오지 못했습니다. SSH 로그인이 거부되었습니다.",
    matchSshPassword: "불러오지 못했습니다. 저장된 SSH 비밀번호가 없습니다.",
    matchIkaPassword: "불러오지 못했습니다. 저장된 iKataGo 비밀번호가 없습니다.",
    matchIkaUser: "불러오지 못했습니다. iKataGo 사용자 이름이 없습니다.",
    matchLoadTimeout: "불러오지 못했습니다. 엔진 준비 시간이 초과되었습니다.",
    matchTimeRejected: "엔진이 시간 설정을 거부했습니다.",
    matchSetupRejected: "엔진이 대국 설정을 거부했습니다.",
    matchUnreachable: "불러오지 못했습니다. 서비스에 연결할 수 없습니다.",
    matchToken: "불러오지 못했습니다. 연결 토큰을 받지 못했습니다.",
    matchWeight: "불러오지 못했습니다. 서비스에 선택한 가중치가 없습니다.",
    matchUnavailable: "엔진을 사용할 수 없습니다.",
    matchRestore: "대국 전 설정을 복원하지 못했습니다. 이 엔진을 다시 시작한 후 사용하세요.",
    matchParamRejected: "매개변수를 확인하지 못했습니다",
  },
  ThTh: {
    matchStart: "เริ่มเกมเอนจินไม่ได้",
    matchUnsavedRecords: "บันทึกเกม (SGF) ที่ไม่ได้บันทึก",
    matchUnsavedImages: "กราฟอัตราชนะที่ไม่ได้บันทึก",
    matchSummaryFailed: "ไม่ได้บันทึกสรุปผลการแข่งขันชุดนี้",
    matchNotLoaded: "โหลดไม่สำเร็จ",
    matchClosed: "ปิดโดยไม่คาดคิด",
    matchLimit: "โหลดไม่สำเร็จ บริการปฏิเสธการเชื่อมต่อเนื่องจากจำนวนการเชื่อมต่อเกินขีดจำกัด",
    matchRefused: "โหลดไม่สำเร็จ บริการปฏิเสธการเชื่อมต่อ",
    matchDisconnected: "โหลดไม่สำเร็จ การเชื่อมต่อขาดหาย",
    matchTimeout: "หมดเวลาเตรียมเกม",
    matchSshDenied: "โหลดไม่สำเร็จ การเข้าสู่ระบบ SSH ถูกปฏิเสธ",
    matchSshPassword: "โหลดไม่สำเร็จ ไม่มีรหัสผ่าน SSH ที่บันทึกไว้",
    matchIkaPassword: "โหลดไม่สำเร็จ ไม่มีรหัสผ่าน iKataGo ที่บันทึกไว้",
    matchIkaUser: "โหลดไม่สำเร็จ ไม่มีชื่อผู้ใช้ iKataGo",
    matchLoadTimeout: "โหลดไม่สำเร็จ หมดเวลารอเอนจินพร้อมทำงาน",
    matchTimeRejected: "เอนจินปฏิเสธการตั้งค่าเวลา",
    matchSetupRejected: "เอนจินปฏิเสธการตั้งค่าเริ่มเกม",
    matchUnreachable: "โหลดไม่สำเร็จ เชื่อมต่อบริการไม่ได้",
    matchToken: "โหลดไม่สำเร็จ รับโทเค็นการเชื่อมต่อไม่ได้",
    matchWeight: "โหลดไม่สำเร็จ บริการไม่มีไฟล์น้ำหนักที่เลือก",
    matchUnavailable: "เอนจินยังไม่พร้อมใช้งาน",
    matchRestore: "คืนค่าก่อนเริ่มเกมไม่ได้ โปรดเริ่มเอนจินนี้ใหม่ก่อนใช้งาน",
    matchParamRejected: "ยืนยันพารามิเตอร์ไม่ได้",
  },
});

function participant(number: number, name: string): string {
  return `${number === 1 ? t("EngineGameParameters.position1") : t("EngineGameParameters.position2")} · ${name}`;
}

/** finishClaimedEngineGameStop: the title and the message of a game that ended. */
function outcome(o: MatchOutcomeView): string | undefined {
  const m = matchUi.last;
  matchUi.pkTitle = "";
  if (o.category_stop) {
    const [number, stop] = o.category_stop;
    const reason = categoryStopText({ ...stop, engine: participant(number, stop.engine) });
    void message(t("Message.title"), `${product("matchStart")}\n${reason}`, "warning");
    return;
  }
  if (!m) return;
  if (o.end === "UserStopped") {
    // A manual stop reports only a batch that had passed its first game.
    if (o.batch && o.ordinal > 1) return batchEndText(o, m);
  } else if (o.end !== "Retired") {
    if (o.batch) matchUi.pkTitle = batchTitle(o.score, o.ordinal, m.first_name, m.second_name);
    // Black's engine chose a 禁手点: the game (and a batch) stopped without a result.
    if (o.forbidden) void message(t("Message.title"), forbiddenStopText(o.forbidden, sideName(m, true)), "warning");
    if (o.batch_finished && (o.batch || !o.forbidden)) return o.batch ? batchEndText(o, m) : gameEndText(o, m);
  }
}

/** Notice texts by key; literal t() calls keep the keys in the Java string extraction. */
function noticeText(n: MatchNotice): string {
  const texts: Record<string, string> = {
    "EngineManager.engineGameBlackSettingWrong": t("EngineManager.engineGameBlackSettingWrong"),
    "EngineManager.engineGameWhiteSettingWrong": t("EngineManager.engineGameWhiteSettingWrong"),
    "EngineManager.parseAdvcanceTimeSettingsFailed": t("EngineManager.parseAdvcanceTimeSettingsFailed"),
    "BottomToolbar.genmoveStopHint": t("BottomToolbar.genmoveStopHint"),
    "LizzieFrame.engineGameStopFirstHint": t("LizzieFrame.engineGameStopFirstHint"),
    "NewEngineGameDialog.matchRulesCorrupt": t("NewEngineGameDialog.matchRulesCorrupt"),
    "Leelaz.resign": t("Leelaz.resign"),
    // MatchRulesTexts.failureMessage.
    "MatchRules.failed": t("MatchRules.failed"),
    "MatchRules.failed.mismatch": t("MatchRules.failed.mismatch"),
    "MatchRules.failed.consentRefused": t("MatchRules.failed.consentRefused"),
    "MatchRules.failed.queryFailed": t("MatchRules.failed.queryFailed"),
    "MatchRules.failed.setFailed": t("MatchRules.failed.setFailed"),
    "MatchRules.failed.capabilityFailed": t("MatchRules.failed.capabilityFailed"),
    "MatchRules.failed.queryUnconfirmed": t("MatchRules.failed.queryUnconfirmed"),
    "MatchRules.failed.incomplete": t("MatchRules.failed.incomplete"),
    "MatchRules.failed.timeout": t("MatchRules.failed.timeout"),
    // The opening parameters were not confirmed (the game did not start), the batch's end
    // could not give an engine its values back, or a revision in 对局参数 was not confirmed (the
    // game is paused); {0} names each engine and reason.
    "product.matchOpeningFailed": product("matchOpeningFailed", "{0}"),
    "EngineGameParameters.restoreFailed": t("EngineGameParameters.restoreFailed"),
    "EngineGameParameters.failed": t("EngineGameParameters.failed"),
  };
  if (n.parameter_failures.length) {
    return format(texts[n.message_key] ?? t(n.message_key), parameterFailures(n.parameter_failures, n.arguments));
  }
  if (n.arguments.length === 2 || n.message_key === "matchTimeout") {
    const [number, name] = n.arguments;
    const who = number ? `${participant(Number(number), name)}\n` : "";
    return `${product("matchStart")}\n${who}${texts[n.message_key] ?? product(n.message_key)}`;
  }
  const args = n.arguments;
  let k = 0;
  return format(texts[n.message_key] ?? t(n.message_key), ...args).replace(/%s/g, () => args[k++] ?? "");
}

/** MatchRulesTexts.statusLabel for an engine that cannot confirm the rules. */
function consentReason(key: string): string {
  const texts: Record<string, string> = {
    "MatchRules.unconfirmed": t("MatchRules.unconfirmed"),
    "MatchRules.reason.QUERY_REJECTED": t("MatchRules.reason.QUERY_REJECTED"),
    "MatchRules.reason.QUERY_TIMEOUT": t("MatchRules.reason.QUERY_TIMEOUT"),
    "MatchRules.reason.INVALID_READBACK": t("MatchRules.reason.INVALID_READBACK"),
    "MatchRules.reason.SET_REJECTED": t("MatchRules.reason.SET_REJECTED"),
    "MatchRules.reason.SET_TIMEOUT": t("MatchRules.reason.SET_TIMEOUT"),
    "MatchRules.reason.LIST_COMMANDS_TIMEOUT": t("MatchRules.reason.LIST_COMMANDS_TIMEOUT"),
    "MatchRules.reason.LIST_COMMANDS_FAILED": t("MatchRules.reason.LIST_COMMANDS_FAILED"),
    "MatchRules.reason.OCCUPIED": t("MatchRules.reason.OCCUPIED"),
    "MatchRules.reason.SEND_FAILED": t("MatchRules.reason.SEND_FAILED"),
  };
  return texts[key] ?? t(key);
}

/** SwingMatchRulesConsent / MatchRulesTexts.consentMessage: the engines that cannot confirm the
 *  rules, each "name (command) (colour): status", and the target rules; 是 lets the batch go on. */
async function askRulesConsent(m: MatchView): Promise<void> {
  const engines = m.rules_unverified.map((e) => {
    const identity = e.name && e.commands ? `${e.name} (${e.commands})` : e.name || e.commands;
    const colour = e.side === "Black" ? t("MatchRules.black") : e.side === "White" ? t("MatchRules.white") : t("MatchRules.unconfirmed");
    return format(t("MatchRules.consentEngine"), identity, colour, consentReason(e.reason_key));
  });
  const body = document.createElement("div");
  body.className = "match-consent";
  body.textContent = format(t("MatchRules.consentMessage"), engines.join("\n"), m.rules_target_name);
  const allow = await ask(t("MatchRules.consentTitle"), body, product("yes"), product("no"));
  await match({ type: "ConfirmRules", game: m.game, allow });
}

/** LizzieFrame.saveImage(statx, staty, grw * 1.03, grh + stath): the statistics strip and the win-
 *  rate graph as shown, from the strip's top left. */
async function winrateImage(): Promise<number[]> {
  const stat = document.getElementById("stat") as HTMLCanvasElement | null;
  const graph = document.getElementById("graph") as HTMLCanvasElement | null;
  const parts = [stat, graph].filter((c): c is HTMLCanvasElement => !!c && c.getClientRects().length > 0 && c.width > 0);
  if (!graph || !parts.includes(graph)) throw new Error("the win-rate graph is not shown");
  const g = graph.getBoundingClientRect();
  const origin = stat && parts.includes(stat) ? stat.getBoundingClientRect() : g;
  const scale = graph.width / g.width;
  const out = document.createElement("canvas");
  out.width = Math.round(g.width * 1.03 * scale);
  out.height = Math.round((g.bottom - origin.top) * scale);
  const ctx = out.getContext("2d")!;
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, out.width, out.height);
  for (const c of parts) {
    const r = c.getBoundingClientRect();
    ctx.drawImage(c, (r.left - origin.left) * scale, (r.top - origin.top) * scale, r.width * scale, r.height * scale);
  }
  const png = Promise.withResolvers<Blob | null>();
  out.toBlob(png.resolve, "image/png");
  const blob = await png.promise;
  if (!blob) throw new Error("PNG");
  return [...new Uint8Array(await blob.arrayBuffer())];
}

/** 自动保存胜率图: the adapter writes the PNG and reports success or its write failure to the core
 *  itself; only a picture that could not be made, or an adapter error before it reported, is
 *  reported here, so the core goes on to the next game. */
async function saveWinrate(request: MatchWinrateImageRequest): Promise<void> {
  try {
    await writeMatchWinrate(request.game, await winrateImage());
  } catch {
    void match({ type: "WinrateImageDone", game: request.game, error: "PNG" });
  }
}

let requested: number | null = null;
/** The game whose rules consent was asked (once per game; the core reuses it in the batch). */
let consentAsked: number | null = null;

registerViewHandler((view) => {
  const m = view.engine_match;
  // prepareAcceptedEngineGameStart: every game starts without the batch title.
  if (m && m.game !== matchUi.last?.game) matchUi.pkTitle = null;
  if (m) matchUi.last = m;
  if (m?.rules_consent_required && m.game !== consentAsked) {
    consentAsked = m.game;
    void askRulesConsent(m);
  }
  let result = view.match_outcome && outcome(view.match_outcome);
  // Keep the usual single result window when both arrive together. A notice
  // without its own result still gets a non-modal window below engine warnings.
  for (const { save_failures } of view.match_notices) {
    if (!save_failures) continue;
    const [game, failures] = save_failures;
    const text = saveFailureText(failures);
    if (result && game === view.match_outcome?.game) result += `\n${text}`;
    else messageNoModal(text);
  }
  if (result) messageNoModal(result);
  for (const n of view.match_notices) {
    if (n.save_failures) continue;
    // SwingEngineGameChrome.showParameterFailureOnce: the open panel shows it inline instead.
    if (n.message_key === "EngineGameParameters.failed" && parametersPanelOpen()) continue;
    void message(t("Message.title"), noticeText(n), "warning");
  }
  for (const [number, name] of view.match_outcome?.unrestored ?? []) {
    void message(t("Message.title"), `${participant(number, name)}\n${product("matchRestore")}`, "warning");
  }
  const image = view.match_winrate_image;
  if (image && image.game !== requested) {
    requested = image.game;
    void saveWinrate(image);
  } else if (!image) requested = null;
});
