// AI 陪练 setup (NewHumanSlGameDialog.java, with CoachSetupForm's opponents and AI 思考时间) as
// grouped rows: the subtitle, then 训练方式 / 对手棋力 / 执棋 / AI 思考时间 / 从当前局面开始, the 让子 /
// 贴目 group behind 更多设置, the status row and the download and preparation panel; the footer
// holds 更多设置, 开始对局 and 取消. The dialog holds the draft only: the core owns the opponents,
// the session and saves the settings once a game started; the model download is a resource job.
import { registerViewHandler, run, shownRecord, state } from "../app";
import { OTHER_RECORD } from "../contract/client";
import type { HumanSlNotice, HumanSlStartupStage, HumanSlTrainingSettings, Pace, ResourceOutcome, TrainingMode } from "../contract/generated";
import { icon } from "../design/icons";
import { footer, groupTitle, row, segmented, switchRow } from "../engine/controls";
import { diagnosisText } from "../engine/diagnosis";
import { ask, closeBox, openModalLayer } from "../dialogs";
import { format, product, registerProduct, t } from "../i18n";
import { messageText } from "../errorText";
import { openEngineSettings, resourceCommand, resourceView, type EngineSettingsPage } from "../setup/dialog";
import { javaFormat, resourceText } from "../setup/setupText";
import { openRankTable } from "./rankTable";
import { humanSlSession, humanSlUi, humanSlUiChanged, levelDetail, levelFox, levelKataGo } from "./state";
import { locateControl } from "../search/highlight";
import "./humansl.css";

registerProduct({
  ZhCn: {
    humanSlStartFailedEngine: "{0}请检查 HumanSL 模型文件和引擎设置，然后重试。",
    humanSlEngineFollow: "跟随运行中的引擎",
    humanSlEngineCurrent: "现在是 {0}",
    humanSlEngineRemoteOption: "{0}（远程，不可用）",
    humanSlEngineWeight: "权重：{0}",
    humanSlEngineFollowRemote: "运行中的引擎是远程引擎，AI 陪练不能使用。请选择本机的引擎。",
    humanSlHandicapNone: "不让子",
    humanSlHandicapFirst: "让先",
    humanSlHandicapStones: "{0} 子",
    humanSlHandicapLimit: "{0}；这个棋盘最多让 {1} 子",
    humanSlHandicapFirstOnly: "{0}；这个棋盘只能让先",
    humanSlHandicapFirstNote: "让先时你执黑先下，不摆让子",
    humanSlHandicapFromCurrent: "从当前局面开始时不让子",
    humanSlKomiFromCurrent: "沿用当前棋谱的贴目",
    humanSlKomiFromCurrentBonus: "沿用当前棋谱的贴目；{0}",
    humanSlBonusPoints: "白棋另得 {0} 目让子补偿",
    humanSlBonusOne: "白棋另得 1 目让子补偿",
    humanSlBonusNone: "白棋没有让子补偿",
    humanSlRules: "规则",
    humanSlRulesEngine: "运行中的引擎使用的规则，可在「KataGo规则设置」中修改",
    humanSlRulesStartup: "引擎还没有报告规则，按启动时自动应用的规则",
    humanSlRulesDefault: "引擎没有报告规则，也没有启动时自动应用的规则，按 2027 中国规则",
    humanSlRulesUnconfirmed: "AI 陪练没有开始：引擎还没有确认当前的规则。没有加载引擎时请先加载；引擎正在确认时，稍后再点开始。",
    humanSlRulesDeclined: "AI 陪练没有开始：没有选择按引擎规则继续。要按引擎现在的规则下，请再点开始，并在询问中选「按引擎规则继续」。",
    humanSlStartChanged: "AI 陪练没有开始：等待回答时棋谱、局面、规则或引擎变了。请重新点开始。",
    humanSlRemoteEngine: "AI 陪练不能使用远程引擎：人类棋风模型在本机上。请在「更多设置」的「引擎」中选择本机的引擎。",
    humanSlEngineUnsupported: "所选引擎不是 KataGo，不能用于 AI 陪练。请在「更多设置」的「引擎」中选择 KataGo 引擎。",
    humanSlChosenEngineFailed: "所选引擎没能启动 AI 陪练。AI 陪练需要 KataGo 1.15 或更新版本；请查看详情中的引擎输出，或换一个引擎。",
  },
  ZhTw: {
    humanSlStartFailedEngine: "{0}請檢查 HumanSL 模型檔案和引擎設定，然後重試。",
    humanSlEngineFollow: "跟隨執行中的引擎",
    humanSlEngineCurrent: "目前是 {0}",
    humanSlEngineRemoteOption: "{0}（遠端，不可用）",
    humanSlEngineWeight: "權重：{0}",
    humanSlEngineFollowRemote: "執行中的引擎是遠端引擎，AI 陪練不能使用。請選擇本機的引擎。",
    humanSlHandicapNone: "不讓子",
    humanSlHandicapFirst: "讓先",
    humanSlHandicapStones: "{0} 子",
    humanSlHandicapLimit: "{0}；這個棋盤最多讓 {1} 子",
    humanSlHandicapFirstOnly: "{0}；這個棋盤只能讓先",
    humanSlHandicapFirstNote: "讓先時你執黑先下，不擺讓子",
    humanSlHandicapFromCurrent: "從目前局面開始時不讓子",
    humanSlKomiFromCurrent: "沿用目前棋譜的貼目",
    humanSlKomiFromCurrentBonus: "沿用目前棋譜的貼目；{0}",
    humanSlBonusPoints: "白棋另得 {0} 目讓子補償",
    humanSlBonusOne: "白棋另得 1 目讓子補償",
    humanSlBonusNone: "白棋沒有讓子補償",
    humanSlRules: "規則",
    humanSlRulesEngine: "執行中的引擎使用的規則，可在「KataGo規則設定」中修改",
    humanSlRulesStartup: "引擎還沒有回報規則，按啟動時自動套用的規則",
    humanSlRulesDefault: "引擎沒有回報規則，也沒有啟動時自動套用的規則，按 2027 中國規則",
    humanSlRulesUnconfirmed: "AI 陪練沒有開始：引擎還沒有確認目前的規則。沒有載入引擎時請先載入；引擎正在確認時，稍後再按開始。",
    humanSlRulesDeclined: "AI 陪練沒有開始：沒有選擇按引擎規則繼續。要按引擎目前的規則下，請再按開始，並在詢問中選「按引擎規則繼續」。",
    humanSlStartChanged: "AI 陪練沒有開始：等待回答時棋譜、局面、規則或引擎變了。請重新按開始。",
    humanSlRemoteEngine: "AI 陪練不能使用遠端引擎：人類棋風模型在本機上。請在「更多設定」的「引擎」中選擇本機的引擎。",
    humanSlEngineUnsupported: "所選引擎不是 KataGo，不能用於 AI 陪練。請在「更多設定」的「引擎」中選擇 KataGo 引擎。",
    humanSlChosenEngineFailed: "所選引擎沒能啟動 AI 陪練。AI 陪練需要 KataGo 1.15 或更新版本；請查看詳情中的引擎輸出，或換一個引擎。",
  },
  EnUs: {
    humanSlStartFailedEngine: "{0} Check the HumanSL model file and the engine settings, then try again.",
    humanSlEngineFollow: "Follow the running engine",
    humanSlEngineCurrent: "Now {0}",
    humanSlEngineRemoteOption: "{0} (remote, unavailable)",
    humanSlEngineWeight: "Weights: {0}",
    humanSlEngineFollowRemote: "The running engine is remote, and AI Coach cannot use it. Choose an engine on this computer.",
    humanSlHandicapNone: "No handicap",
    humanSlHandicapFirst: "Black first",
    humanSlHandicapStones: "{0} stones",
    humanSlHandicapLimit: "{0}; this board takes at most {1} stones",
    humanSlHandicapFirstOnly: "{0}; this board takes Black first only",
    humanSlHandicapFirstNote: "With Black first you take Black and move first; no stones are placed",
    humanSlHandicapFromCurrent: "No handicap when starting from the current position",
    humanSlKomiFromCurrent: "The komi of the current record",
    humanSlKomiFromCurrentBonus: "The komi of the current record; {0}",
    humanSlBonusPoints: "White also gets {0} points for the handicap stones",
    humanSlBonusOne: "White also gets 1 point for the handicap stones",
    humanSlBonusNone: "White gets no points for the handicap stones",
    humanSlRules: "Rules",
    humanSlRulesEngine: "The running engine's rules; change them in KataGo rule settings",
    humanSlRulesStartup: "The engine has not reported its rules yet: the rules applied at KataGo startup",
    humanSlRulesDefault: "No rules reported by the engine or applied at KataGo startup: the 2027 Chinese rules",
    humanSlRulesUnconfirmed: "AI Coach did not start: the engine has not confirmed the current rules yet. Load an engine if none is running; if it is still confirming them, start again shortly.",
    humanSlRulesDeclined: "AI Coach did not start: you did not go on with the engine's rules. To play under them, start again and choose Use engine's rules in the question.",
    humanSlStartChanged: "AI Coach did not start: the record, position, rules or engine changed while waiting for your answer. Start again.",
    humanSlRemoteEngine: "AI Coach cannot use a remote engine: the human-style model is on this computer. Choose an engine on this computer under More settings > Engine.",
    humanSlEngineUnsupported: "The chosen engine is not KataGo and cannot run AI Coach. Choose a KataGo engine under More settings > Engine.",
    humanSlChosenEngineFailed: "The chosen engine could not start AI Coach. AI Coach needs KataGo 1.15 or later; check the engine output in the details, or choose another engine.",
  },
  JaJp: {
    humanSlStartFailedEngine: "{0}HumanSL モデル ファイルとエンジンの設定を確認してから、もう一度お試しください。",
    humanSlEngineFollow: "実行中のエンジンに合わせる",
    humanSlEngineCurrent: "現在: {0}",
    humanSlEngineRemoteOption: "{0}（リモート、使用不可）",
    humanSlEngineWeight: "重み: {0}",
    humanSlEngineFollowRemote: "実行中のエンジンはリモートエンジンのため、AI コーチでは使えません。このコンピューターのエンジンを選んでください。",
    humanSlHandicapNone: "置き石なし",
    humanSlHandicapFirst: "定先",
    humanSlHandicapStones: "{0} 子",
    humanSlHandicapLimit: "{0}。この碁盤では最大 {1} 子です",
    humanSlHandicapFirstOnly: "{0}。この碁盤では定先のみです",
    humanSlHandicapFirstNote: "定先ではあなたが黒で先に打ち、置き石は置きません",
    humanSlHandicapFromCurrent: "現在の局面から始めるときは置き石なし",
    humanSlKomiFromCurrent: "現在の棋譜のコミをそのまま使います",
    humanSlKomiFromCurrentBonus: "現在の棋譜のコミをそのまま使います。{0}",
    humanSlBonusPoints: "置き石の補償として白に {0} 目が加わります",
    humanSlBonusOne: "置き石の補償として白に 1 目が加わります",
    humanSlBonusNone: "置き石の補償は白に加わりません",
    humanSlRules: "ルール",
    humanSlRulesEngine: "実行中のエンジンのルールです。「KataGoのルール設定」で変更できます",
    humanSlRulesStartup: "エンジンがまだルールを報告していないため、起動時に自動適用するルールを使います",
    humanSlRulesDefault: "エンジンが報告したルールも起動時に自動適用するルールもないため、2027 年中国ルールを使います",
    humanSlRulesUnconfirmed: "AI コーチを開始しませんでした。エンジンが現在のルールをまだ確認していません。エンジンを読み込んでいない場合は先に読み込み、確認中の場合は少し待ってから開始してください。",
    humanSlRulesDeclined: "AI コーチを開始しませんでした。エンジンのルールで続けるを選びませんでした。エンジンの現在のルールで打つには、もう一度開始して確認で「エンジンのルールで続ける」を選んでください。",
    humanSlStartChanged: "AI コーチを開始しませんでした。回答を待つ間に棋譜、局面、ルール、またはエンジンが変わりました。もう一度開始してください。",
    humanSlRemoteEngine: "AI コーチではリモートエンジンを使えません。人間らしさモデルはこのコンピューターにあります。「詳細設定」の「エンジン」でこのコンピューターのエンジンを選んでください。",
    humanSlEngineUnsupported: "選んだエンジンは KataGo ではないため、AI コーチに使えません。「詳細設定」の「エンジン」で KataGo を選んでください。",
    humanSlChosenEngineFailed: "選んだエンジンで AI コーチを開始できませんでした。AI コーチには KataGo 1.15 以降が必要です。詳細でエンジンの出力を確認するか、別のエンジンを選んでください。",
  },
  KoKr: {
    humanSlStartFailedEngine: "{0} HumanSL 모델 파일과 엔진 설정을 확인한 뒤 다시 시도하세요.",
    humanSlEngineFollow: "실행 중인 엔진 따르기",
    humanSlEngineCurrent: "현재 {0}",
    humanSlEngineRemoteOption: "{0} (원격, 사용 불가)",
    humanSlEngineWeight: "가중치: {0}",
    humanSlEngineFollowRemote: "실행 중인 엔진이 원격 엔진이라 AI 코치에서 쓸 수 없습니다. 이 컴퓨터의 엔진을 선택하세요.",
    humanSlHandicapNone: "접바둑 없음",
    humanSlHandicapFirst: "정선",
    humanSlHandicapStones: "{0}점",
    humanSlHandicapLimit: "{0}. 이 바둑판은 최대 {1}점입니다",
    humanSlHandicapFirstOnly: "{0}. 이 바둑판은 정선만 됩니다",
    humanSlHandicapFirstNote: "정선은 흑으로 먼저 두며 치석은 놓지 않습니다",
    humanSlHandicapFromCurrent: "현재 장면에서 시작할 때는 접바둑 없음",
    humanSlKomiFromCurrent: "현재 기보의 덤을 그대로 씁니다",
    humanSlKomiFromCurrentBonus: "현재 기보의 덤을 그대로 씁니다. {0}",
    humanSlBonusPoints: "치석 보상으로 백이 {0}집을 더 받습니다",
    humanSlBonusOne: "치석 보상으로 백이 1집을 더 받습니다",
    humanSlBonusNone: "치석 보상이 백에게 없습니다",
    humanSlRules: "룰",
    humanSlRulesEngine: "실행 중인 엔진의 룰입니다. '카타고 규칙 설정'에서 바꿀 수 있습니다",
    humanSlRulesStartup: "엔진이 아직 룰을 알리지 않아, 시작 시 자동 적용하는 룰을 씁니다",
    humanSlRulesDefault: "엔진이 알린 룰도, 시작 시 자동 적용하는 룰도 없어 2027 중국룰을 씁니다",
    humanSlRulesUnconfirmed: "AI 코치를 시작하지 않았습니다. 엔진이 아직 현재 룰을 확인하지 않았습니다. 엔진을 불러오지 않았다면 먼저 불러오고, 확인 중이라면 잠시 후 다시 시작하세요.",
    humanSlRulesDeclined: "AI 코치를 시작하지 않았습니다. 엔진 룰로 계속하기를 고르지 않았습니다. 엔진의 현재 룰로 두려면 다시 시작하고 확인 창에서 '엔진 룰로 계속'을 고르세요.",
    humanSlStartChanged: "AI 코치를 시작하지 않았습니다. 답을 기다리는 동안 기보, 국면, 룰 또는 엔진이 바뀌었습니다. 다시 시작하세요.",
    humanSlRemoteEngine: "AI 코치는 원격 엔진을 쓸 수 없습니다. 사람 기풍 모델이 이 컴퓨터에 있습니다. '추가 설정'의 '엔진'에서 이 컴퓨터의 엔진을 선택하세요.",
    humanSlEngineUnsupported: "선택한 엔진은 KataGo가 아니어서 AI 코치에 쓸 수 없습니다. '추가 설정'의 '엔진'에서 KataGo 엔진을 선택하세요.",
    humanSlChosenEngineFailed: "선택한 엔진으로 AI 코치를 시작하지 못했습니다. AI 코치에는 KataGo 1.15 이상이 필요합니다. 자세히에서 엔진 출력을 확인하거나 다른 엔진을 선택하세요.",
  },
  ThTh: {
    humanSlStartFailedEngine: "{0} โปรดตรวจสอบไฟล์โมเดล HumanSL และการตั้งค่าเอนจิน แล้วลองอีกครั้ง",
    humanSlEngineFollow: "ตามเอนจินที่กำลังทำงาน",
    humanSlEngineCurrent: "ตอนนี้คือ {0}",
    humanSlEngineRemoteOption: "{0} (ระยะไกล ใช้ไม่ได้)",
    humanSlEngineWeight: "น้ำหนัก: {0}",
    humanSlEngineFollowRemote: "เอนจินที่กำลังทำงานเป็นเอนจินระยะไกล โค้ช AI จึงใช้ไม่ได้ โปรดเลือกเอนจินบนคอมพิวเตอร์เครื่องนี้",
    humanSlHandicapNone: "ไม่มีแต้มต่อ",
    humanSlHandicapFirst: "ดำเดินก่อน",
    humanSlHandicapStones: "{0} เม็ด",
    humanSlHandicapLimit: "{0} กระดานนี้ต่อได้สูงสุด {1} เม็ด",
    humanSlHandicapFirstOnly: "{0} กระดานนี้ได้แค่ดำเดินก่อน",
    humanSlHandicapFirstNote: "ดำเดินก่อน: คุณถือดำและเดินก่อน ไม่มีการวางหมากต่อ",
    humanSlHandicapFromCurrent: "เมื่อเริ่มจากกระดานปัจจุบันจะไม่มีแต้มต่อ",
    humanSlKomiFromCurrent: "ใช้โคมิของบันทึกปัจจุบัน",
    humanSlKomiFromCurrentBonus: "ใช้โคมิของบันทึกปัจจุบัน {0}",
    humanSlBonusPoints: "ขาวได้แต้มชดเชยหมากต่ออีก {0} แต้ม",
    humanSlBonusOne: "ขาวได้แต้มชดเชยหมากต่ออีก 1 แต้ม",
    humanSlBonusNone: "ขาวไม่ได้แต้มชดเชยหมากต่อ",
    humanSlRules: "กติกา",
    humanSlRulesEngine: "กติกาของเอนจินที่กำลังทำงาน เปลี่ยนได้ที่ \"KataGo การตั้งค่ากฎ\"",
    humanSlRulesStartup: "เอนจินยังไม่ได้แจ้งกติกา จึงใช้กติกาที่ใช้อัตโนมัติตอนเริ่ม KataGo",
    humanSlRulesDefault: "ไม่มีกติกาที่เอนจินแจ้งหรือที่ใช้อัตโนมัติตอนเริ่ม จึงใช้กติกาจีน 2027",
    humanSlRulesUnconfirmed: "โค้ช AI ยังไม่เริ่ม: เอนจินยังไม่ยืนยันกติกาปัจจุบัน หากยังไม่ได้โหลดเอนจิน โปรดโหลดก่อน หากเอนจินกำลังยืนยัน โปรดรอสักครู่แล้วเริ่มใหม่",
    humanSlRulesDeclined: "โค้ช AI ยังไม่เริ่ม: ไม่ได้เลือกใช้กติกาของเอนจิน หากต้องการเล่นตามกติกาปัจจุบันของเอนจิน โปรดเริ่มใหม่แล้วเลือก \"ใช้กติกาของเอนจิน\" ในคำถาม",
    humanSlStartChanged: "โค้ช AI ยังไม่เริ่ม: บันทึก ตำแหน่ง กติกา หรือเอนจินเปลี่ยนไประหว่างรอคำตอบ โปรดเริ่มใหม่",
    humanSlRemoteEngine: "โค้ช AI ใช้เอนจินระยะไกลไม่ได้ เพราะโมเดลสไตล์มนุษย์อยู่บนคอมพิวเตอร์เครื่องนี้ โปรดเลือกเอนจินบนเครื่องนี้ที่ \"ตั้งค่าเพิ่มเติม\" > \"เอนจิน\"",
    humanSlEngineUnsupported: "เอนจินที่เลือกไม่ใช่ KataGo จึงใช้กับโค้ช AI ไม่ได้ โปรดเลือกเอนจิน KataGo ที่ \"ตั้งค่าเพิ่มเติม\" > \"เอนจิน\"",
    humanSlChosenEngineFailed: "เอนจินที่เลือกเริ่มโค้ช AI ไม่ได้ โค้ช AI ต้องใช้ KataGo 1.15 ขึ้นไป โปรดดูเอาต์พุตของเอนจินในรายละเอียด หรือเลือกเอนจินอื่น",
  },
});

/** 训练方式 by its index: TrainingMode.CHOICES. */
const MODES: readonly TrainingMode[] = ["LiveFeedback", "PostGameReview", "LiveAnalysis"];
/** AI 思考时间 by its index: 自然, 快, 慢. */
const PACES: readonly Pace[] = ["Natural", "Fast", "Slow"];
const COLORS = ["Random", "Black", "White"] as const;

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls = "", text = ""): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text) e.textContent = text;
  return e;
}

function keyed<T extends HTMLElement>(e: T, name: string): T {
  e.dataset.key = `humansl.dialog.${name}`;
  return e;
}

function button(name: string, text: string, onClick: () => void): HTMLButtonElement {
  const b = keyed(el("button", "", text), name);
  b.type = "button";
  b.onclick = onClick;
  return b;
}

function select(name: string, options: string[]): HTMLSelectElement {
  const s = keyed(el("select"), name);
  for (const text of options) s.append(el("option", "", text));
  return s;
}

/** Two to four exclusive choices as a segmented control, valued by their index. */
function choice(name: string, texts: string[], index: number) {
  const s = segmented(`humansl-${name}`, texts.map((text, k): [string, string] => [String(k), text]), String(index));
  keyed(s.el, name);
  return s;
}

/** updateEngineStartupStage's texts. */
function stageText(stage: HumanSlStartupStage | null): string {
  switch (stage) {
    case "LoadingModels": return t("HumanSlTraining.preparing.loading");
    case "OptimizingGpu": return t("HumanSlTraining.preparing.optimizing");
    case "CacheReady": return t("HumanSlTraining.preparing.cacheReady");
    case "Ready": return t("HumanSlTraining.preparing.ready");
    default: return t("HumanSlTraining.preparing");
  }
}

/** formatMegabytes. */
function megabytes(bytes: number): string {
  return `${(Math.max(0, bytes) / 1024 / 1024).toFixed(1)} MB`;
}

/** Every view update renders the dialog, several times a second while the engine analyses; a
 *  text node is replaced only when its text changes. */
function setText(e: HTMLElement, text: string): void {
  if (e.textContent !== text) e.textContent = text;
}

/** StartFailed reasons; literal t() calls keep the keys in the Java string extraction. */
function failureReason(key: string): string {
  const texts: Record<string, string> = {
    "HumanSlGame.error.noEngine": t("HumanSlGame.error.noEngine"),
    "HumanSlGame.error.tensorRtCompanionMissing": t("HumanSlGame.error.tensorRtCompanionMissing"),
    "HumanSlGame.error.liveUrlSgfActive": t("HumanSlGame.error.liveUrlSgfActive"),
    "HumanSlTraining.preparing.failedDetail": t("HumanSlTraining.preparing.failedDetail"),
    "AnalysisEngineCommandHelper.noEngineSelected": t("AnalysisEngineCommandHelper.noEngineSelected"),
    "AnalysisEngineCommandHelper.noAnalysisConfig": t("AnalysisEngineCommandHelper.noAnalysisConfig"),
    "AnalysisEngineCommandHelper.noWeight": t("AnalysisEngineCommandHelper.noWeight"),
    "product.humanSlRemoteEngine": product("humanSlRemoteEngine"),
    "product.humanSlEngineUnsupported": product("humanSlEngineUnsupported"),
    "product.humanSlChosenEngineFailed": product("humanSlChosenEngineFailed"),
    "product.humanSlRulesUnconfirmed": product("humanSlRulesUnconfirmed"),
    "product.humanSlRulesDeclined": product("humanSlRulesDeclined"),
    "product.humanSlStartChanged": product("humanSlStartChanged"),
  };
  return texts[key] ?? t(key);
}

/** Start failures said in their own sentence, with the engine's output, if any, behind 查看详情:
 *  about the engine chosen (or followed), or the record's rules not yet accepted. */
const OWN_SENTENCE_FAILURES: Record<string, true> = {
  "product.humanSlRemoteEngine": true,
  "product.humanSlEngineUnsupported": true,
  "product.humanSlChosenEngineFailed": true,
  "product.humanSlRulesUnconfirmed": true,
  "product.humanSlRulesDeclined": true,
  "product.humanSlStartChanged": true,
};

/** The parts AI 陪练 cannot start without (AnalysisEngineCommandHelper.missingPart), by their
 *  message key, and the page of 引擎设置 that provides each: the weight is downloaded on its own
 *  page, the engine and its analysis config are set up from the overview. */
const MISSING_PARTS = new Map<string, EngineSettingsPage>([
  ["AnalysisEngineCommandHelper.noEngineSelected", "overview"],
  ["AnalysisEngineCommandHelper.noAnalysisConfig", "overview"],
  ["AnalysisEngineCommandHelper.noWeight", "weights"],
]);

/** A start failure as the dialog shows it: one sentence in the interface language (Java's
 *  HumanSlGame.error.startFailed) and the core's detail, folded behind 查看详情. The detail is the
 *  engine's last output lines and the failure; a failure that is a core message (a settings write
 *  that failed: its key, then the system's cause) is the cause instead, shown with the system's
 *  cause as its text says ("the problem below"), and the engine's lines stay behind 查看详情. A
 *  start refused with an explanation (a packaged engine too new for this macOS) is that cause. */
interface StartFailure {
  text: string;
  detail: string;
}

function startFailure(n: Extract<HumanSlNotice, { type: "StartFailed" }>): StartFailure {
  if (n.diagnosis) return { text: javaFormat(t("HumanSlGame.error.startFailed"), diagnosisText(n.diagnosis)), detail: "" };
  // A missing part is said as Java says it (showInlineError(detail)): its sentence alone.
  if (MISSING_PARTS.has(n.reason)) return { text: failureReason(n.reason), detail: "" };
  if (OWN_SENTENCE_FAILURES[n.reason]) return { text: failureReason(n.reason), detail: n.detail ?? "" };
  const reason = javaFormat(t("HumanSlGame.error.startFailed"), failureReason(n.reason));
  if (!n.detail) return { text: reason, detail: "" };
  const lines = n.detail.split("\n");
  const core = lines.findIndex((line) => messageText(line, () => "") !== "");
  if (core < 0) return { text: product("humanSlStartFailedEngine", reason), detail: n.detail };
  return {
    text: javaFormat(t("HumanSlGame.error.startFailed"), messageText(lines.slice(core).join("\n"))),
    detail: lines.slice(0, core).join("\n"),
  };
}

/** The start failure as a message's body (a notice outside the dialog): the sentence, then the
 *  detail folded behind 查看详情 as in the dialog. */
export function startFailedBody(n: Extract<HumanSlNotice, { type: "StartFailed" }>): HTMLElement {
  const f = startFailure(n);
  const body = el("div", "", f.text);
  if (f.detail) {
    const detail = keyed(el("details", "hs-failure-detail"), "noticeDetail");
    detail.append(el("summary", "", t("EngineFailedMessage.details")), el("pre", "", f.detail));
    body.append(detail);
  }
  return body;
}

/** failing: a start failed and the companion is still being stopped; cleanup: that stop could not
 *  restore the foreground engine and waits for 重试清理 (postCleanupRecoveryPending). */
type Phase = "idle" | "downloading" | "starting" | "preparing" | "failing" | "cleanup";

interface Dialog {
  update(): void;
  notice(n: HumanSlNotice): boolean;
  outcome(o: ResourceOutcome): void;
  focus(): void;
}

let current: Dialog | null = null;

export function humanSlDialogOpen(): boolean {
  return current !== null;
}

/** startHumanSlGameDialogReserved's dialog; an open one comes to the front instead. Function
 *  search's 训练方式 opens it with the focus and the gold line on that choice. */
export function openHumanSlDialog(locateMode = false): void {
  if (current) {
    current.focus();
    return;
  }
  const view = state.view;
  if (!view) return;
  const saved = view.settings.human_sl;
  const record = shownRecord();
  const previous = document.activeElement as HTMLElement | null;

  let phase: Phase = "idle";
  let downloadTask: number | null = null;
  /** pauseDownload (true) or cancelDownload (false) requested the stop. */
  let pausing = false;
  let paused = false;
  let statusText = "";
  let statusError = false;
  let downloadSeen = false;
  let preparingBase = { secs: 0, at: performance.now() };
  let elapsedTimer: number | undefined;
  /** A TensorRT start failure offers 一键设置's repair on the start button (pendingTensorRtRepairContext). */
  let repair = false;
  /** The start failure: the inline error with its detail, shown again once a pending cleanup
   *  succeeded. */
  let failure: StartFailure | null = null;
  /** A start that lacked a part: the page of 一键设置 its link opens. */
  let missingPart: EngineSettingsPage | null = null;
  /** Closes the open rank table without a choice, else null. */
  let closeRankTable: (() => void) | null = null;

  // ---------------------------------------------------------------- controls
  const overlay = el("div", "modal");
  const box = el("div", "modal-box humansl-dialog");
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-modal", "true");
  box.setAttribute("aria-label", t("HumanSlTraining.title"));
  box.tabIndex = -1;
  const root = el("div", "hs-setup");
  // restoreLastStartedSettings: the draft starts from the last started game.
  const s = saved.training;

  let more = saved.advanced_visible;
  // 更多设置 opens and closes the group below; its arrow shows which.
  const moreIcon = el("span", "hs-more-icon");
  const moreButton = button("more", "", () => {
    more = !more;
    render();
    if (more) advanced.scrollIntoView({ block: "nearest" });
  });
  moreButton.classList.add("hs-more");
  moreButton.append(el("span", "", t("HumanSlTraining.more")), moreIcon);

  // TrainingMode.CHOICES, 边下边提醒 first; each with its description below (CoachSetupForm.description).
  const mode = choice("mode", [t("HumanSlTraining.mode.feedback"), t("HumanSlTraining.mode.review"), t("HumanSlTraining.mode.live")], Math.max(0, MODES.indexOf(s.mode)));
  // 对手棋力: the 31 opponents, weakest first, each by its Fox / Tygem rank and KataGo level, from
  // the catalogue of the last full view.
  const levels = state.humanSlLevels;
  const level = select("level", levels.map((l) => `${levelFox(l)}, KataGo ${levelKataGo(l)}`));
  level.id = "hs-level";
  level.selectedIndex = Math.max(0, levels.findIndex((l) => l.level === s.level));
  // CoachLevelText.detail beside the level, and 等级对照表 (CoachRankTable.Link) after it.
  const levelNote = keyed(el("span", "hs-level-detail"), "levelDetail");
  levelNote.id = "hs-level-detail";
  const rankTableLink = button("rankTable", t("HumanSlTraining.rankTable"), openTable);
  rankTableLink.classList.add("ds-link");
  rankTableLink.title = t("HumanSlTraining.rankTable.tip");
  rankTableLink.setAttribute("aria-description", t("HumanSlTraining.rankTable.tip"));
  rankTableLink.setAttribute("aria-haspopup", "dialog");
  const color = choice("color", [t("HumanSlTraining.color.random"), t("HumanSlTraining.color.black"), t("HumanSlTraining.color.white")], Math.max(0, COLORS.indexOf(s.playerColor)));
  const pace = choice("pace", [t("HumanSlTraining.pace.natural"), t("HumanSlTraining.pace.fast"), t("HumanSlTraining.pace.slow")], Math.max(0, PACES.indexOf(s.pace)));
  const startIcon = icon("spark");
  const startLabel = el("span");
  const startButton = button("start", "", () => void primaryAction());
  startButton.classList.add("hs-start");
  startButton.append(startIcon, startLabel);

  const modelStatus = keyed(el("span", "hs-model-status"), "modelStatus");
  const status = keyed(el("span", "hs-status"), "status");
  status.setAttribute("role", "status");
  status.setAttribute("aria-live", "polite");
  const summary = el("div", "hs-summary");
  // A missing part's sentence is followed by the way to 一键设置 (AnalysisEngineCommandHelper's
  // messages name it), which opens the page that provides that part.
  const setupLink = button("autoSetup", t("AutoSetup.title"), () => void openSetup());
  setupLink.classList.add("ds-link");
  summary.append(modelStatus, status, setupLink);
  // The failure's detail (the engine's output) below the inline error: folded, selectable.
  const failureDetail = keyed(el("details", "hs-failure-detail"), "failureDetail");
  const failureDetailText = el("pre");
  failureDetail.append(el("summary", "", t("EngineFailedMessage.details")), failureDetailText);

  // 让子: 不让子, 让先, then the stones; those the board has no fixed places for are off.
  const handicap = select("handicap", Array.from({ length: 10 }, (_, k) => k === 0 ? product("humanSlHandicapNone") : k === 1 ? product("humanSlHandicapFirst") : product("humanSlHandicapStones", k)));
  const maxHandicap = saved.max_handicap;
  /** The handicap chosen before 从当前局面开始 was switched on, which shows 不让子 meanwhile. */
  let handicapDraft: number | null = null;
  /** The colour chosen before a handicap fixed it to Black, which comes back without one. */
  let colorDraft: number | null = null;
  for (let k = maxHandicap + 1; k < handicap.options.length; k++) handicap.options[k].disabled = true;
  handicap.selectedIndex = Math.min(s.handicap, maxHandicap);
  // The komi is no choice (CoachSetupForm): the even-game komi of 陪练规则, 0.5 with a handicap,
  // the record's own from the current position. 陪练规则 are no choice either: the running
  // engine's, changed in the rules panel.
  const komi = keyed(el("span", "hs-komi"), "komi");
  const rules = keyed(el("span", "hs-komi"), "rules");
  // 引擎: following the running engine, or an engine entry; remote ones cannot be chosen.
  const entries = view.settings.engine.engines;
  const entryLabel = (e: { id: string; name: string }) => `[${entries.findIndex((p) => p.id === e.id) + 1}]${e.name}`;
  const engine = select("engine", [
    product("humanSlEngineFollow"),
    ...saved.engines.map((e) => e.remote ? product("humanSlEngineRemoteOption", entryLabel(e)) : entryLabel(e)),
  ]);
  saved.engines.forEach((e, k) => { engine.options[k + 1].disabled = e.remote; });
  engine.selectedIndex = Math.max(0, saved.engines.findIndex((e) => e.id === saved.engine) + 1);

  const progress = keyed(el("div", "hs-progress"), "progress");
  const progressFill = el("div", "hs-progress-fill");
  progress.append(progressFill);
  const progressText = el("span", "hs-progress-text");
  const pauseButton = button("pause", t("HumanSlTraining.download.pause"), () => void stopDownload(true));
  const cancelDownloadButton = button("downloadCancel", t("HumanSlTraining.download.cancel"), () => void stopDownload(false));
  const downloadPanel = el("div", "hs-download");
  downloadPanel.append(progress, progressText, pauseButton, cancelDownloadButton);

  // The training's rows; 训练方式's description is the chosen mode's, AI 思考时间's the chosen
  // pace's hint (CoachSetupForm paceHint): it sets the pace, not the strength.
  const form = el("div");
  const modeRow = row(form, t("HumanSlTraining.mode"), modeHintText(), mode.el);
  const modeHint = modeRow.querySelector<HTMLElement>(".ds-row-sub")!;
  const levelRow = row(form, t("HumanSlTraining.strength"), levelDetail(levels[level.selectedIndex]), level);
  // The link inside the row is a control of its own, and the select is described by the detail
  // alone.
  levelRow.querySelector<HTMLElement>(".ds-row-sub")!.replaceChildren(levelNote, rankTableLink);
  level.setAttribute("aria-describedby", levelNote.id);
  const colorRow = row(form, t("HumanSlTraining.color"), t("HumanSlTraining.handicap.note"), color.el);
  // With a handicap the colour is Black; while 更多设置 is closed, the colour row says why.
  const colorNote = colorRow.querySelector<HTMLElement>(".ds-row-sub")!;
  const paceRow = row(form, t("HumanSlTraining.pace"), paceHintText(), pace.el);
  const paceHint = paceRow.querySelector<HTMLElement>(".ds-row-sub")!;
  const fromCurrent = keyed(switchRow(form, t("HumanSlTraining.fromCurrent"), "", false).input, "fromCurrent");
  const advanced = el("div");
  groupTitle(advanced, t("HumanSlTraining.more"));
  const engineRow = row(advanced, t("LizzieConfig.title.engine"), engineNoteText() || "-", engine);
  const engineNote = engineRow.querySelector<HTMLElement>(".ds-row-sub")!;
  const rulesRow = row(advanced, product("humanSlRules"), "-", rules);
  const rulesNote = rulesRow.querySelector<HTMLElement>(".ds-row-sub")!;
  const handicapRow = row(advanced, t("HumanSlTraining.handicap"), handicapNoteText(), handicap);
  const handicapNote = handicapRow.querySelector<HTMLElement>(".ds-row-sub")!;
  const komiRow = row(advanced, t("HumanSlTraining.komi"), t("HumanSlTraining.komi.note"), komi);
  const komiNote = komiRow.querySelector<HTMLElement>(".ds-row-sub")!;

  root.append(el("p", "hs-subtitle", t("HumanSlTraining.subtitle")), form, advanced, summary, failureDetail, downloadPanel);
  const caption = el("span");
  caption.append(icon("spark"), t("HumanSlTraining.title"));
  const title = el("div", "modal-title hs-title");
  title.append(caption, keyed(closeBox(() => void closeDialog()), "closeBox"));
  box.append(title, root);
  footer(box, { start: [moreButton], primary: startButton, cancel: button("close", t("HumanSlTraining.close"), () => void closeDialog()) });
  overlay.append(box);

  /** CoachSetupForm.description. */
  function modeHintText(): string {
    switch (MODES[Number(mode.value())]) {
      case "LiveAnalysis": return t("HumanSlTraining.mode.live.desc");
      case "PostGameReview": return t("HumanSlTraining.mode.review.desc");
      default: return t("HumanSlTraining.mode.feedback.desc");
    }
  }

  /** CoachSetupForm.paceHint. */
  function paceHintText(): string {
    switch (PACES[Number(pace.value())]) {
      case "Fast": return t("HumanSlTraining.pace.fast.hint");
      case "Slow": return t("HumanSlTraining.pace.slow.hint");
      default: return t("HumanSlTraining.pace.natural.hint");
    }
  }

  /** Starting from the current position: no handicap, and the record's komi. */
  function fromCurrentOn(): boolean {
    return fromCurrent.checked && canStartFromCurrent();
  }

  /** The settings as the core reports them now: the running engine and its rules change while
   *  the dialog is open. */
  function humanSl() {
    return state.view?.settings.human_sl ?? saved;
  }

  /** The engine 引擎 runs: the chosen entry, else the one following the running engine runs now. */
  function engineOption() {
    return engine.selectedIndex > 0 ? saved.engines[engine.selectedIndex - 1] : humanSl().follow;
  }

  /** What the chosen engine runs (the entry followed and its weights), or why AI 陪练 cannot use
   *  it. */
  function engineNoteText(): string {
    const option = engineOption();
    if (!option) return "";
    const following = engine.selectedIndex === 0;
    const current = following ? product("humanSlEngineCurrent", entryLabel(option)) : "";
    const said = option.remote ? product(following ? "humanSlEngineFollowRemote" : "humanSlRemoteEngine")
      : option.weight ? product("humanSlEngineWeight", option.weight)
      : "";
    return [current, said].filter(Boolean).join(" · ");
  }

  /** 陪练规则 of the game the setup would start: on a new board or from the current position. */
  function coachRules() {
    const hs = humanSl();
    return fromCurrentOn() ? hs.current_rules : hs.rules;
  }

  /** Where 陪练规则 come from. */
  function rulesNoteText(): string {
    switch (coachRules().source) {
      case "Engine": return product("humanSlRulesEngine");
      case "Startup": return product("humanSlRulesStartup");
      default: return product("humanSlRulesDefault");
    }
  }

  /** The handicap's own note: 让先 (the only handicap of a board with no fixed places) places no
   *  stone; with stones the player takes Black and receives them. */
  function handicapKindNote(): string {
    return handicap.selectedIndex === 1 || maxHandicap <= 1 ? product("humanSlHandicapFirstNote") : t("HumanSlTraining.handicap.note");
  }

  /** 让子's note: what the handicap gives the player, and how many stones this board takes; from
   *  the current position there is no handicap. */
  function handicapNoteText(): string {
    if (fromCurrentOn()) return product("humanSlHandicapFromCurrent");
    const note = handicapKindNote();
    if (maxHandicap >= 9) return note;
    return maxHandicap <= 1 ? product("humanSlHandicapFirstOnly", note) : product("humanSlHandicapLimit", note, maxHandicap);
  }

  /** White's 让子补偿 as the komi row says it. */
  function bonusText(points: number): string {
    return points === 0 ? product("humanSlBonusNone")
      : points === 1 ? product("humanSlBonusOne")
      : product("humanSlBonusPoints", points);
  }

  /** 贴目 and its note: the record's own from the current position, with White's 让子补偿 for
   *  the record's handicap stones; with handicap stones (not 让先, which places none), what 陪练规则
   *  give White for them. */
  function komiState(): { value: number | undefined; note: string } {
    const hs = humanSl();
    if (fromCurrentOn()) {
      const bonus = hs.current_rules.record_bonus;
      return { value: state.view?.komi, note: bonus === null ? product("humanSlKomiFromCurrent") : product("humanSlKomiFromCurrentBonus", bonusText(bonus)) };
    }
    const stones = handicap.selectedIndex;
    if (stones < 2) return { value: stones > 0 ? hs.handicap_komi : hs.even_komi, note: t("HumanSlTraining.komi.note") };
    return { value: hs.handicap_komi, note: bonusText(hs.rules.bonus[stones] ?? 0) };
  }

  level.addEventListener("change", edited);
  engine.addEventListener("change", edited);
  fromCurrent.addEventListener("change", edited);
  for (const r of [...mode.inputs, ...pace.inputs, ...color.inputs]) r.addEventListener("change", edited);
  // updateMoreControls: with a handicap the player takes Black (render).
  handicap.addEventListener("change", edited);

  /** A form change clears an inline error (updateTrainingSummary). */
  function edited(): void {
    if (phase === "idle") {
      statusText = "";
      statusError = false;
    }
    render();
  }

  /** CoachSetupForm.config. */
  function settings(): HumanSlTrainingSettings {
    return {
      mode: MODES[Number(mode.value())] ?? "LiveFeedback",
      level: levels[level.selectedIndex]?.level ?? s.level,
      playerColor: COLORS[Number(color.value())] ?? "Random",
      pace: PACES[Number(pace.value())] ?? "Natural",
      handicap: handicap.selectedIndex,
    };
  }

  function canStartFromCurrent(): boolean {
    return (state.view?.position.move_number ?? 0) > 0;
  }

  function modelInstalled(): boolean {
    return state.view?.settings.human_sl.model.status === "Installed";
  }

  function elapsedSeconds(): number {
    return preparingBase.secs + Math.floor((performance.now() - preparingBase.at) / 1000);
  }

  function setPhase(next: Phase): void {
    phase = next;
    humanSlUi.dialogOwnsSession = next === "starting" || next === "preparing" || next === "failing" || next === "cleanup";
    const downloading = next === "downloading";
    if (humanSlUi.downloading !== downloading) {
      humanSlUi.downloading = downloading;
      humanSlUiChanged();
    }
    const preparing = next === "starting" || next === "preparing";
    if (preparing && elapsedTimer === undefined) elapsedTimer = window.setInterval(render, 1000);
    if (!preparing && elapsedTimer !== undefined) {
      window.clearInterval(elapsedTimer);
      elapsedTimer = undefined;
    }
  }

  function render(): void {
    const enabled = phase === "idle";
    const preparing = phase === "starting" || phase === "preparing";
    // setFormEnabled.
    const choices = [...mode.inputs, ...color.inputs, ...pace.inputs];
    for (const control of [...choices, level, moreButton, handicap, engine]) control.disabled = !enabled;
    // From the current position no stone is placed: 让子 is off and the colour is the player's.
    const current = fromCurrentOn();
    if (current) {
      handicap.disabled = true;
      if (handicapDraft === null) {
        handicapDraft = handicap.selectedIndex;
        handicap.selectedIndex = 0;
      }
    } else if (handicapDraft !== null) {
      handicap.selectedIndex = handicapDraft;
      handicapDraft = null;
    }
    // With a handicap the colour is fixed: Black (CoachSetupForm.updateMoreControls); the colour
    // chosen before comes back once there is none.
    const handicapped = !current && handicap.selectedIndex > 0;
    if (handicapped) {
      colorDraft ??= Array.from(color.inputs).findIndex((r) => r.checked);
      color.inputs[COLORS.indexOf("Black")].checked = true;
      for (const r of color.inputs) r.disabled = true;
    } else if (colorDraft !== null) {
      if (colorDraft >= 0) color.inputs[colorDraft].checked = true;
      colorDraft = null;
    }
    colorNote.hidden = !handicapped || more;
    if (handicapped) setText(colorNote, handicapKindNote());
    const k = komiState();
    setText(komi, k.value === undefined ? "" : String(k.value));
    setText(komiNote, k.note);
    setText(handicapNote, handicapNoteText());
    setText(rules, t(coachRules().caption_key));
    setText(rulesNote, rulesNoteText());
    const engineText = engineNoteText();
    setText(engineNote, engineText);
    engineNote.hidden = !engineText;
    fromCurrent.disabled = !enabled || !canStartFromCurrent();
    if (!canStartFromCurrent()) fromCurrent.checked = false;
    moreButton.setAttribute("aria-expanded", String(more));
    moreIcon.replaceChildren(icon(more ? "chevron-up" : "chevron-down"));
    modeHint.textContent = modeHintText();
    paceHint.textContent = paceHintText();
    // The detail follows the level; written only when it changes, like every text a view update
    // renders.
    const detail = levels[level.selectedIndex] ? levelDetail(levels[level.selectedIndex]) : "";
    if (levelNote.textContent !== detail) levelNote.textContent = detail;
    rankTableLink.disabled = !enabled;
    advanced.hidden = !more;
    const installed = modelInstalled();
    modelStatus.textContent = installed ? t("HumanSlTraining.model.ready") : t("HumanSlTraining.model.missing");
    // The start button: 重试清理 (styleDanger) while cleanup is pending, the TensorRT repair after
    // such a failure (presentPreparationFailure), else 开始训练 / 下载并开始 / 继续下载并开始.
    const cleanup = phase === "cleanup";
    startButton.disabled = cleanup ? humanSlSession()?.phase !== "CleanupPending" : !enabled;
    startButton.classList.toggle("danger", cleanup);
    startButton.classList.toggle("primary", !cleanup);
    startIcon.toggleAttribute("hidden", cleanup || repair);
    // Every view update renders the dialog, several times a second while the engine analyses.
    // Replacing the label's text node between the press and the release of 开始对局 cancels that
    // click, so the label changes only with its text.
    const startText = cleanup ? t("HumanSlTraining.retryCleanup")
      : repair ? t("EngineFailedMessage.openTensorRtRepair")
      : paused ? t("HumanSlTraining.download.resume")
      : installed ? t("HumanSlTraining.start") : t("HumanSlTraining.downloadAndStart");
    if (startLabel.textContent !== startText) startLabel.textContent = startText;
    if (repair && !cleanup) {
      startButton.setAttribute("aria-label", t("EngineFailedMessage.openTensorRtRepairAccessibleName"));
      startButton.setAttribute("aria-description", t("EngineFailedMessage.openTensorRtRepairAccessibleDescription"));
    } else {
      startButton.removeAttribute("aria-label");
      startButton.removeAttribute("aria-description");
    }
    // The download panel serves the download (with 暂停 / 取消) and the startup (bar only).
    downloadPanel.hidden = !(phase === "downloading" || preparing);
    pauseButton.hidden = cancelDownloadButton.hidden = phase !== "downloading";
    let text = statusText;
    if (preparing) {
      const session = humanSlSession();
      text = stageText(phase === "preparing" ? session?.stage ?? null : null);
      progress.classList.add("indeterminate");
      progressFill.style.width = "";
      progressText.textContent = format(t("HumanSlTraining.preparing.elapsed"), elapsedSeconds());
    } else if (phase === "downloading") {
      const task = resourceView()?.task;
      if (task && task.id === downloadTask) {
        downloadSeen = true;
        text = t("HumanSlTraining.download.running");
        // updateDownloadProgress.
        const bytes = Number(task.bytes);
        const total = task.total === null ? 0 : Number(task.total);
        progress.classList.toggle("indeterminate", total <= 0);
        progressFill.style.width = total > 0 ? `${Math.min(100, (bytes * 100) / total)}%` : "";
        progressText.textContent = total > 0 ? `${Math.floor((bytes * 100) / total)}%  ${megabytes(bytes)} / ${megabytes(total)}` : megabytes(bytes);
        pauseButton.disabled = cancelDownloadButton.disabled = !task.cancellable;
      } else if (!downloadSeen) {
        text = t("HumanSlTraining.download.starting");
        progress.classList.remove("indeterminate");
        progressFill.style.width = "0%";
        progressText.textContent = "0%";
      }
    }
    if (status.textContent !== text) status.textContent = text;
    status.classList.toggle("error", statusError && (phase === "idle" || phase === "failing" || phase === "cleanup"));
    failureDetail.hidden = !failure?.detail || text !== failure.text;
    setupLink.hidden = !(missingPart && phase === "idle" && failure && text === failure.text);
    // Java's ESC binding is on the dialog's root pane: a control disabled while it had the focus
    // (开始训练 during a start) must not leave the keyboard outside the modal dialog. The rank
    // table above it keeps the focus while it is open.
    if (box.isConnected && !closeRankTable && !box.contains(document.activeElement)) box.focus();
  }

  // ---------------------------------------------------------------- actions
  /** onPrimaryAction: a missing model is downloaded first. */
  async function primaryAction(): Promise<void> {
    // 重试清理: the session's exit runs again.
    if (phase === "cleanup") {
      if (humanSlSession()?.phase === "CleanupPending") await run({ type: "HumanSl", op: { type: "Finish" } });
      return;
    }
    if (phase !== "idle") return;
    // openPendingTensorRtRepair: 一键设置 at its TensorRT section. Its window is not modal, so this
    // dialog closes first instead of staying above it.
    if (repair) {
      repair = false;
      dispose();
      await openEngineSettings("acceleration");
      return;
    }
    // A remote engine cannot run AI 陪练: said before a model is downloaded for it.
    if (engineOption()?.remote) {
      statusText = engineNoteText();
      statusError = true;
      render();
      return;
    }
    if (!modelInstalled()) {
      await startDownload();
      return;
    }
    await startGame();
  }

  /** CoachRankTable.show: the table over this dialog; a chosen row becomes the opponent. */
  function openTable(): void {
    if (phase !== "idle" || closeRankTable) return;
    closeRankTable = openRankTable(
      levels,
      settings().level,
      (picked) => {
        level.selectedIndex = Math.max(0, levels.findIndex((l) => l.level === picked));
        edited();
      },
      () => {
        closeRankTable = null;
        rankTableLink.focus();
      },
    );
  }

  /** The link after a missing part: 一键设置 at the page that provides it. Its window is not
   *  modal, so this dialog closes first, as for the TensorRT repair. */
  async function openSetup(): Promise<void> {
    const card = missingPart;
    if (!card || phase !== "idle") return;
    dispose();
    await openEngineSettings(card);
  }

  /** startConfiguredGame: the core prepares the companion and reports the stages. A running batch
   *  analysis is stopped first once the user agrees (`stopBatch`). */
  async function startGame(stopBatch = false): Promise<void> {
    statusText = "";
    statusError = false;
    repair = false;
    failure = null;
    missingPart = null;
    preparingBase = { secs: 0, at: performance.now() };
    setPhase("starting");
    render();
    const result = await run({
      type: "HumanSl",
      op: {
        type: "Start",
        settings: settings(),
        from_current: fromCurrentOn(),
        advanced_visible: more,
        stop_batch: stopBatch,
        // 引擎: the chosen entry, or null to follow the running engine.
        engine: saved.engines[engine.selectedIndex - 1]?.id ?? null,
      },
    }, record);
    if (current !== dialog) return;
    // Another record was opened under the dialog: nothing started, and the dialog goes.
    if (result === OTHER_RECORD) {
      dispose();
      return;
    }
    if (result?.type === "NeedsBatchStop") {
      const body = document.createElement("div");
      body.textContent = product("humanSlStopBatch");
      const stop = await ask(t("Menu.aiCoach"), body, product("humanSlStopBatchOk"), product("cancel"), true);
      if (current !== dialog) return;
      if (stop) return startGame(true);
      setPhase("idle");
      render();
      return;
    }
    if (!result || result.type === "Refused") {
      setPhase("idle");
      render();
    }
  }

  /** startModelDownload. */
  async function startDownload(): Promise<void> {
    paused = false;
    pausing = false;
    downloadSeen = false;
    statusText = "";
    statusError = false;
    downloadTask = null;
    setPhase("downloading");
    render();
    const result = await resourceCommand({ type: "Download", item: { type: "HumanSlModel" } });
    if (current !== dialog) return;
    if (result?.type === "Started") {
      downloadTask = result.task;
      render();
    } else if (result?.type === "Done") {
      setPhase("idle");
      await startGame();
    } else {
      setPhase("idle");
      render();
    }
  }

  /** pauseDownload / cancelDownload: both cancel the job; a pause offers 继续下载并开始. */
  async function stopDownload(pause: boolean): Promise<void> {
    if (phase !== "downloading" || downloadTask === null) return;
    pausing = pause;
    await resourceCommand({ type: "CancelTask", task: downloadTask });
  }

  /** handleDownloadStopped. */
  function downloadStopped(o: ResourceOutcome): void {
    downloadTask = null;
    setPhase("idle");
    if (o.status === "cancelled" && pausing) {
      paused = true;
      statusText = t("HumanSlTraining.download.paused");
    } else if (o.status === "cancelled") {
      statusText = t("HumanSlTraining.download.cancelled");
    } else {
      const reason = resourceText(o.messageKey);
      statusText = format(t("HumanSlTraining.download.failed"), o.detail ? `${reason} ${o.detail}` : reason);
    }
    statusError = false;
    pausing = false;
    render();
  }

  function dispose(): void {
    closeRankTable?.();
    setPhase("idle");
    closeLayer();
    current = null;
    humanSlUi.focusDialog = null;
    previous?.focus?.();
  }

  /** closeDialog: the download is cancelled, a startup stops (the core restores the foreground).
   *  While a failed startup is being cleaned up the dialog stays; with cleanup pending, closing
   *  retries it (retryRunnerCleanup / retryPostCleanupRecovery). */
  async function closeDialog(): Promise<void> {
    if (phase === "failing") return;
    if (phase === "cleanup") {
      if (humanSlSession()?.phase === "CleanupPending") await run({ type: "HumanSl", op: { type: "Finish" } });
      return;
    }
    const task = downloadTask;
    const preparing = phase === "starting" || phase === "preparing";
    dispose();
    if (task !== null) await resourceCommand({ type: "CancelTask", task });
    if (preparing || humanSlSession()?.phase === "Preparing") await run({ type: "HumanSl", op: { type: "CancelPreparation" } });
  }

  box.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      void closeDialog();
    } else if (e.key === "Enter" && !(e.target instanceof HTMLButtonElement) && !(e.target instanceof HTMLSelectElement) && !(e.target instanceof Element && e.target.localName === "summary")) {
      // getRootPane().setDefaultButton(startButton); 查看详情's summary folds its detail instead.
      e.preventDefault();
      if (!startButton.disabled) void primaryAction();
    }
  });

  const dialog: Dialog = {
    update() {
      const session = humanSlSession();
      if (phase === "starting" || phase === "preparing") {
        if (session?.phase === "Preparing") {
          if (phase !== "preparing" || session.preparing_secs !== preparingBase.secs) preparingBase = { secs: session.preparing_secs, at: performance.now() };
          phase = "preparing";
        } else if (session?.phase === "Playing") {
          // completeRunnerPreparation: only a game that started hides the dialog.
          dispose();
          return;
        } else if (session?.phase === "CleanupPending") setPhase("cleanup");
      } else if (phase === "failing") {
        if (!session) setPhase("idle");
        else if (session.phase === "CleanupPending") setPhase("cleanup");
      } else if (phase === "cleanup" && !session) setPhase("idle");
      render();
    },
    notice(n) {
      const ours = phase === "starting" || phase === "preparing" || phase === "failing" || phase === "cleanup";
      if (!ours) return false;
      if (n.type === "StartFailed") {
        // presentPreparationFailure: the inline error; the form stays disabled until the
        // companion is stopped (Ended), then comes back with the user's draft.
        failure = startFailure(n);
        statusText = failure.text;
        failureDetailText.textContent = failure.detail;
        failureDetail.open = false;
        statusError = true;
        repair = n.reason === "HumanSlGame.error.tensorRtCompanionMissing";
        missingPart = MISSING_PARTS.get(n.reason) ?? null;
        setPhase(humanSlSession() ? "failing" : "idle");
        render();
        return true;
      }
      if (n.type === "ExitRecoveryFailed") {
        // retainPostCleanupRecovery: 重试清理 in place of the start button, inline error.
        statusText = t("AnalysisEngine.foregroundRestoreFailed");
        statusError = true;
        repair = false;
        setPhase("cleanup");
        render();
        return true;
      }
      if (n.type === "Ended") {
        // A cleanup that finished shows the start failure again (completeFailedRunnerPreparation).
        if (phase === "cleanup" && failure) statusText = failure.text;
        setPhase("idle");
        render();
        return true;
      }
      return false;
    },
    outcome(o) {
      if (phase !== "downloading" || o.task !== downloadTask) return;
      if (o.status === "done") {
        // The core remembered the model path; the game starts with the current settings.
        downloadTask = null;
        setPhase("idle");
        void startGame();
      } else downloadStopped(o);
    },
    focus() {
      box.focus();
    },
  };

  current = dialog;
  humanSlUi.focusDialog = dialog.focus;
  const closeLayer = openModalLayer(overlay);
  // A session already preparing (the dialog opened again) shows its startup.
  if (humanSlSession()?.phase === "Preparing") setPhase("preparing");
  render();
  if (locateMode) locateControl(mode.inputs.find((input) => input.checked) ?? mode.inputs[0], modeRow);
  else startButton.focus();
}

/** The notices of the current view the dialog took (its startup's outcome), so the session's
 *  messages do not show them again. */
let taken = new Set<HumanSlNotice>();

registerViewHandler((view) => {
  taken = new Set();
  const dialog = current;
  if (!dialog) return;
  const outcome = view.resources?.lastOutcome;
  if (outcome) dialog.outcome(outcome);
  // The startup's outcome first, then the session state it leaves.
  for (const n of view.human_sl_notices) if (current?.notice(n)) taken.add(n);
  current?.update();
});

/** Whether the dialog took a session notice of the current view. */
export function dialogNotice(n: HumanSlNotice): boolean {
  return taken.has(n);
}
