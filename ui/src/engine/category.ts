// 引擎类别 in the interface (GLOSSARY.md 引擎类别, 默认引擎): the category names the engine list groups
// its entries under and its 棋类 choice offers, where an entry's category came from, 棋类不符 (the
// record and the foreground engine are of different categories: the analysis is paused) and the
// notice an empty record gives when it follows a newly chosen engine into its category.
import { registerViewHandler, state } from "../app";
import type { AnalysisUnfit, CategoryChoice, CategoryStopView, EngineCategory, RecordFollowedView } from "../contract/generated";
import { product, registerProduct, t } from "../i18n";
import { barNotice } from "../chrome/barNotice";
import { canPlay, firstPlayable, recordCategory } from "./gameCategory";

registerProduct({
  ZhCn: {
    categoryBasicrule: "引擎启动时报告 basicrule",
    categorySixwinrule: "引擎启动时报告 sixwinrule",
    categoryRules: "引擎启动时报告的规则里没有五子棋字段",
    categoryUser: "手动选择，引擎报告的结果不会覆盖它",
    categoryUnknown: "尚未识别：引擎下次启动时按它报告的规则识别",
    engineDefaultSub: "{0}的默认引擎，每个棋类一个",
    startupDefault: "启动默认引擎",
    startupDefaultHint: "启动方式为“默认引擎”时优先加载这一项。未指定时使用围棋默认引擎。",
    categoryMismatchTitle: "棋类不符，已暂停分析",
    categoryMismatchLine: "当前棋谱是{0}；「{1}」是{2}引擎。",
    categoryMismatchNone: "引擎列表里还没有{0}引擎。",
    categoryMismatchSwitch: "换用「{0}」",
    categoryMismatchPaused: "运行中的引擎与当前棋谱的棋类不符，换用相符的引擎后才能继续分析。",
    categoryMismatchShort: "棋类不符，已暂停",
    zhiziWeightMismatchShort: "智子模型不适用，已暂停",
    zhiziWeightMismatchTitle: "智子模型不适用，已暂停分析",
    zhiziWeightMismatchLine: "「{0}」只适用于{1}，当前棋谱是{2}。",
    zhiziWeightMismatchPaused: "所选的智子模型不适用于当前棋谱，换用适用的模型后才能继续分析。",
    categoryWeight: "按远程算力里所选的智子模型",
    recordFollowedGomoku: "空棋盘已改为五子棋 · {0} · {1} 路，跟随引擎「{2}」。",
    recordFollowedGo: "空棋盘已改为围棋 · {0} 路，跟随引擎「{1}」。",
    playEngineOther: "{0}（{1}引擎）",
    playEngineNote: "当前棋谱是{0}，只能用{0}引擎对局；其他引擎已置灰。",
    playCategoryMismatch: "这个引擎与当前棋谱的棋类不符，不能用它对局。换用相符的引擎后再开始。",
    playCategoryStopped: "「{0}」启动后识别为{1}引擎，当前棋谱是{2}，不能用它对局。对局已停止，没有记录胜负。请换用{2}引擎后重新开始。",
    chosenEngineGone: "所选的引擎已不在引擎列表中。请重新选择引擎。",
    analysisRulesRefused: "分析引擎不接受本棋谱的规则，可能与棋类不符。请在「{0}」里换用相符的分析引擎。",
  },
  ZhTw: {
    categoryBasicrule: "引擎啟動時回報 basicrule",
    categorySixwinrule: "引擎啟動時回報 sixwinrule",
    categoryRules: "引擎啟動時回報的規則裡沒有五子棋欄位",
    categoryUser: "手動選擇，引擎回報的結果不會覆蓋它",
    categoryUnknown: "尚未識別：引擎下次啟動時依它回報的規則識別",
    engineDefaultSub: "{0}的預設引擎，每個棋類一個",
    startupDefault: "啟動預設引擎",
    startupDefaultHint: "啟動方式為「預設引擎」時優先載入這一項。未指定時使用圍棋預設引擎。",
    categoryMismatchTitle: "棋類不符，已暫停分析",
    categoryMismatchLine: "目前的棋譜是{0}；「{1}」是{2}引擎。",
    categoryMismatchNone: "引擎列表裡還沒有{0}引擎。",
    categoryMismatchSwitch: "改用「{0}」",
    categoryMismatchPaused: "執行中的引擎與目前棋譜的棋類不符，改用相符的引擎後才能繼續分析。",
    categoryMismatchShort: "棋類不符，已暫停",
    zhiziWeightMismatchShort: "智子模型不適用，已暫停",
    zhiziWeightMismatchTitle: "智子模型不適用，已暫停分析",
    zhiziWeightMismatchLine: "「{0}」只適用於{1}，目前的棋譜是{2}。",
    zhiziWeightMismatchPaused: "所選的智子模型不適用於目前的棋譜，改用適用的模型後才能繼續分析。",
    categoryWeight: "依遠端計算裡所選的智子模型",
    recordFollowedGomoku: "空棋盤已改為五子棋 · {0} · {1} 路，跟隨引擎「{2}」。",
    recordFollowedGo: "空棋盤已改為圍棋 · {0} 路，跟隨引擎「{1}」。",
    playEngineOther: "{0}（{1}引擎）",
    playEngineNote: "目前的棋譜是{0}，只能用{0}引擎對局；其他引擎已設為灰色。",
    playCategoryMismatch: "這個引擎與目前棋譜的棋類不符，不能用它對局。改用相符的引擎後再開始。",
    playCategoryStopped: "「{0}」啟動後識別為{1}引擎，目前的棋譜是{2}，不能用它對局。對局已停止，沒有記錄勝負。請改用{2}引擎後重新開始。",
    chosenEngineGone: "所選的引擎已不在引擎清單中。請重新選擇引擎。",
    analysisRulesRefused: "分析引擎不接受本棋譜的規則，可能與棋類不符。請在「{0}」裡改用相符的分析引擎。",
  },
  EnUs: {
    categoryBasicrule: "The engine reported basicrule at startup",
    categorySixwinrule: "The engine reported sixwinrule at startup",
    categoryRules: "The rules the engine reported at startup have no Gomoku fields",
    categoryUser: "Chosen by you; what the engine reports won't replace it",
    categoryUnknown: "Not identified yet: the engine's next start identifies it from the rules it reports",
    engineDefaultSub: "The default {0} engine; each game type has one",
    startupDefault: "Startup default",
    startupDefaultHint: "Default engine mode loads this engine at startup. If none is selected, it loads the Go default.",
    categoryMismatchTitle: "Game type mismatch, analysis paused",
    categoryMismatchLine: "This record is {0}; “{1}” is a {2} engine.",
    categoryMismatchNone: "The engine list has no {0} engine yet.",
    categoryMismatchSwitch: "Switch to “{0}”",
    categoryMismatchPaused: "The running engine doesn't match this record's game type. Switch to a matching engine to continue the analysis.",
    categoryMismatchShort: "Game type mismatch, paused",
    zhiziWeightMismatchShort: "Zhizi model doesn't fit, paused",
    zhiziWeightMismatchTitle: "Zhizi model doesn't fit, analysis paused",
    zhiziWeightMismatchLine: "“{0}” is only for {1}; this record is {2}.",
    zhiziWeightMismatchPaused: "The chosen Zhizi model doesn't fit this record. Choose a model that fits to continue the analysis.",
    categoryWeight: "Set by the Zhizi model chosen in Remote Compute",
    recordFollowedGomoku: "The empty board is now Gomoku · {0} · {1} lines, following “{2}”.",
    recordFollowedGo: "The empty board is now Go · {0} lines, following “{1}”.",
    playEngineOther: "{0} ({1} engine)",
    playEngineNote: "This record is {0}, so only {0} engines can play it; the others are greyed out.",
    playCategoryMismatch: "This engine doesn't match the record's game type, so it can't play this game. Switch to a matching engine, then start again.",
    playCategoryStopped: "“{0}” turned out to be a {1} engine when it started, but this record is {2}, so it can't play this game. The game has stopped without a result. Choose a {2} engine and start again.",
    chosenEngineGone: "The engine you chose is no longer in the engine list. Choose an engine again.",
    analysisRulesRefused: "The analysis engine doesn't accept this record's rules; it may be for another game type. Choose a matching analysis engine in “{0}”.",
  },
  JaJp: {
    categoryBasicrule: "起動時にエンジンが basicrule を報告",
    categorySixwinrule: "起動時にエンジンが sixwinrule を報告",
    categoryRules: "起動時にエンジンが報告したルールに五目並べの項目がありません",
    categoryUser: "手動で選択（エンジンの報告では上書きされません）",
    categoryUnknown: "未識別：次回の起動時にエンジンが報告するルールで識別します",
    engineDefaultSub: "{0}のデフォルトエンジン（種類ごとに 1 つ）",
    startupDefault: "起動時の既定エンジン",
    startupDefaultHint: "起動時に既定のエンジンを使う場合、このエンジンを読み込みます。未指定なら囲碁の既定値を使います。",
    categoryMismatchTitle: "種類が合わないため解析を一時停止中",
    categoryMismatchLine: "この棋譜は{0}です。「{1}」は{2}のエンジンです。",
    categoryMismatchNone: "エンジン一覧に{0}のエンジンがまだありません。",
    categoryMismatchSwitch: "「{0}」に切り替え",
    categoryMismatchPaused: "実行中のエンジンはこの棋譜の種類に合いません。合うエンジンに切り替えると解析を続けられます。",
    categoryMismatchShort: "種類が合わず一時停止中",
    zhiziWeightMismatchShort: "Zhizi モデルが合わず一時停止中",
    zhiziWeightMismatchTitle: "Zhizi モデルが合わないため解析を一時停止中",
    zhiziWeightMismatchLine: "「{0}」は{1}専用です。この棋譜は{2}です。",
    zhiziWeightMismatchPaused: "選択中の Zhizi モデルはこの棋譜に合いません。合うモデルに切り替えると解析を続けられます。",
    categoryWeight: "リモートコンピューティングで選んだ Zhizi モデルによる",
    recordFollowedGomoku: "空の盤面を五目並べ・{0}・{1} 路に変更しました（エンジン「{2}」に合わせました）。",
    recordFollowedGo: "空の盤面を囲碁・{0} 路に変更しました（エンジン「{1}」に合わせました）。",
    playEngineOther: "{0}（{1}のエンジン）",
    playEngineNote: "この棋譜は{0}なので、{0}のエンジンだけが対局できます。ほかのエンジンはグレー表示です。",
    playCategoryMismatch: "このエンジンは棋譜の種類に合わないため、対局に使えません。合うエンジンに切り替えてから始めてください。",
    playCategoryStopped: "「{0}」は起動後に{1}のエンジンと判明しました。この棋譜は{2}なので対局に使えません。対局を止めました。勝敗は記録しません。{2}のエンジンを選んで始め直してください。",
    chosenEngineGone: "選んだエンジンはエンジン一覧にもうありません。エンジンを選び直してください。",
    analysisRulesRefused: "解析エンジンがこの棋譜のルールを受け付けません。棋譜の種類に合っていない可能性があります。「{0}」で合う解析エンジンに変更してください。",
  },
  KoKr: {
    categoryBasicrule: "시작할 때 엔진이 basicrule을 보고함",
    categorySixwinrule: "시작할 때 엔진이 sixwinrule을 보고함",
    categoryRules: "시작할 때 엔진이 보고한 규칙에 오목 항목이 없음",
    categoryUser: "직접 선택함(엔진이 보고해도 바뀌지 않음)",
    categoryUnknown: "아직 식별되지 않음: 다음에 엔진이 시작할 때 보고하는 규칙으로 식별합니다",
    engineDefaultSub: "{0} 기본 엔진. 게임 종류마다 하나",
    startupDefault: "시작 기본 엔진",
    startupDefaultHint: "시작 시 기본 엔진을 불러올 때 이 엔진을 사용합니다. 지정하지 않으면 바둑 기본 엔진을 사용합니다.",
    categoryMismatchTitle: "게임 종류가 맞지 않아 분석 일시 중지",
    categoryMismatchLine: "이 기보는 {0}이고 「{1}」은(는) {2} 엔진입니다.",
    categoryMismatchNone: "엔진 목록에 아직 {0} 엔진이 없습니다.",
    categoryMismatchSwitch: "「{0}」(으)로 전환",
    categoryMismatchPaused: "실행 중인 엔진이 이 기보의 게임 종류와 맞지 않습니다. 맞는 엔진으로 전환해야 분석을 계속할 수 있습니다.",
    categoryMismatchShort: "게임 종류가 맞지 않아 일시 중지",
    zhiziWeightMismatchShort: "Zhizi 모델이 맞지 않아 일시 중지",
    zhiziWeightMismatchTitle: "Zhizi 모델이 맞지 않아 분석 일시 중지",
    zhiziWeightMismatchLine: "「{0}」은(는) {1} 전용이고 이 기보는 {2}입니다.",
    zhiziWeightMismatchPaused: "선택한 Zhizi 모델이 이 기보에 맞지 않습니다. 맞는 모델로 바꿔야 분석을 계속할 수 있습니다.",
    categoryWeight: "원격 컴퓨팅에서 고른 Zhizi 모델에 따름",
    recordFollowedGomoku: "빈 판을 오목 · {0} · {1}줄로 바꿨습니다. 엔진 「{2}」에 맞췄습니다.",
    recordFollowedGo: "빈 판을 바둑 · {0}줄로 바꿨습니다. 엔진 「{1}」에 맞췄습니다.",
    playEngineOther: "{0} ({1} 엔진)",
    playEngineNote: "이 기보는 {0} 기보라서 {0} 엔진만 대국할 수 있습니다. 다른 엔진은 회색으로 표시됩니다.",
    playCategoryMismatch: "이 엔진은 기보의 게임 종류와 맞지 않아 대국에 쓸 수 없습니다. 맞는 엔진으로 전환한 뒤 다시 시작하세요.",
    playCategoryStopped: "「{0}」은(는) 시작 후 {1} 엔진으로 확인되었습니다. 이 기보는 {2} 기보라서 대국에 쓸 수 없습니다. 대국을 멈췄으며 승패는 기록하지 않습니다. {2} 엔진을 골라 다시 시작하세요.",
    chosenEngineGone: "선택한 엔진이 엔진 목록에 더 이상 없습니다. 엔진을 다시 선택하세요.",
    analysisRulesRefused: "분석 엔진이 이 기보의 룰을 받아들이지 않습니다. 게임 종류가 맞지 않을 수 있습니다. 「{0}」에서 맞는 분석 엔진으로 바꾸세요.",
  },
  ThTh: {
    categoryBasicrule: "เอนจินรายงาน basicrule ตอนเริ่มทำงาน",
    categorySixwinrule: "เอนจินรายงาน sixwinrule ตอนเริ่มทำงาน",
    categoryRules: "กฎที่เอนจินรายงานตอนเริ่มทำงานไม่มีช่องของโกะโมกุ",
    categoryUser: "เลือกเอง ผลที่เอนจินรายงานจะไม่เขียนทับ",
    categoryUnknown: "ยังไม่ได้ระบุ: เมื่อเอนจินเริ่มทำงานครั้งถัดไปจะระบุจากกฎที่รายงาน",
    engineDefaultSub: "เอนจินเริ่มต้นของ{0} มีได้ประเภทละหนึ่งตัว",
    startupDefault: "เอนจินเริ่มต้นเมื่อเปิดโปรแกรม",
    startupDefaultHint: "โหมดเอนจินเริ่มต้นจะโหลดเอนจินนี้เมื่อเปิดโปรแกรม หากไม่ได้เลือก จะใช้เอนจินเริ่มต้นของโกะ",
    categoryMismatchTitle: "ประเภทเกมไม่ตรงกัน หยุดวิเคราะห์ชั่วคราว",
    categoryMismatchLine: "บันทึกนี้เป็น{0} ส่วน “{1}” เป็นเอนจิน{2}",
    categoryMismatchNone: "รายการเอนจินยังไม่มีเอนจิน{0}",
    categoryMismatchSwitch: "เปลี่ยนไปใช้ “{0}”",
    categoryMismatchPaused: "เอนจินที่ทำงานอยู่ไม่ตรงกับประเภทเกมของบันทึกนี้ เปลี่ยนไปใช้เอนจินที่ตรงกันจึงจะวิเคราะห์ต่อได้",
    categoryMismatchShort: "ประเภทเกมไม่ตรงกัน หยุดชั่วคราว",
    zhiziWeightMismatchShort: "โมเดล Zhizi ไม่ตรงกัน หยุดชั่วคราว",
    zhiziWeightMismatchTitle: "โมเดล Zhizi ไม่ตรงกัน หยุดวิเคราะห์ชั่วคราว",
    zhiziWeightMismatchLine: "“{0}” ใช้ได้กับ {1} เท่านั้น บันทึกนี้เป็น{2}",
    zhiziWeightMismatchPaused: "โมเดล Zhizi ที่เลือกใช้กับบันทึกนี้ไม่ได้ เปลี่ยนไปใช้โมเดลที่ตรงกันจึงจะวิเคราะห์ต่อได้",
    categoryWeight: "ตั้งตามโมเดล Zhizi ที่เลือกในคอมพิวเตอร์ระยะไกล",
    recordFollowedGomoku: "เปลี่ยนกระดานว่างเป็นโกะโมกุ · {0} · {1} เส้น ตามเอนจิน “{2}” แล้ว",
    recordFollowedGo: "เปลี่ยนกระดานว่างเป็นโกะ · {0} เส้น ตามเอนจิน “{1}” แล้ว",
    playEngineOther: "{0} (เอนจิน{1})",
    playEngineNote: "บันทึกนี้เป็น{0} จึงเล่นได้เฉพาะเอนจิน{0} เอนจินอื่นเป็นสีเทา",
    playCategoryMismatch: "เอนจินนี้ไม่ตรงกับประเภทเกมของบันทึก จึงใช้เล่นเกมนี้ไม่ได้ เปลี่ยนไปใช้เอนจินที่ตรงกันแล้วเริ่มใหม่",
    playCategoryStopped: "“{0}” เริ่มทำงานแล้วพบว่าเป็นเอนจิน{1} แต่บันทึกนี้เป็น{2} จึงใช้เล่นเกมนี้ไม่ได้ เกมหยุดแล้วโดยไม่บันทึกผล โปรดเลือกเอนจิน{2}แล้วเริ่มใหม่",
    chosenEngineGone: "เอนจินที่เลือกไม่อยู่ในรายการเอนจินแล้ว โปรดเลือกเอนจินใหม่",
    analysisRulesRefused: "เอนจินวิเคราะห์ไม่รับกติกาของบันทึกนี้ ประเภทเกมอาจไม่ตรงกัน โปรดเปลี่ยนไปใช้เอนจินวิเคราะห์ที่ตรงกันใน “{0}”",
  },
});

/** The categories in the engine list's order (its groups). */
export const ENGINE_CATEGORIES: readonly EngineCategory[] = ["Go", "Gomoku", "Caro"];

/** An entry's category: Go while it has none (it is spoken to as Go until identified). */
export function entryCategory(choice: CategoryChoice | undefined): EngineCategory {
  return choice?.category ?? "Go";
}

/** The category's name: 围棋, 五子棋, Caro. */
export function categoryName(category: EngineCategory): string {
  return product(category === "Go" ? "gameGo" : category === "Gomoku" ? "gameGomoku" : "ruleCaro");
}

/** Where an entry's category came from, or that it has none yet. */
export function categoryNote(choice: CategoryChoice | undefined): string {
  if (!choice) return product("categoryUnknown");
  return product({ User: "categoryUser", Sixwinrule: "categorySixwinrule", Basicrule: "categoryBasicrule", Rules: "categoryRules", Weight: "categoryWeight" }[choice.source]);
}

/** Why 继续分析 is unavailable: 棋类不符 (or 智子模型不适用) holds the analysis. */
export function categoryMismatchReason(): { key: string; product: true } | null {
  const mismatch = state.view?.engine.mismatch;
  if (!mismatch) return null;
  return { key: mismatch.weight === null ? "categoryMismatchPaused" : "zhiziWeightMismatchPaused", product: true };
}

/** Why 精析设置's analysis engine does not analyse a record: for a command made from an engine
 *  entry of another 引擎类别, 棋类不符's line with that entry's name and category; else that it
 *  refused the record's rules (the user's own command, whose 棋类 is not known), with the menu's
 *  name of 精析设置 where to change it. */
export function analysisUnfitText(unfit: AnalysisUnfit): string {
  return unfit.type === "Category"
    ? product("categoryMismatchLine", categoryName(unfit.record), unfit.name, categoryName(unfit.engine))
    : product("analysisRulesRefused", t("Menu.flashAnalyzeSettings"));
}

/** The notice an empty record gives when it followed an engine into another game. */
export function recordFollowedText(f: RecordFollowedView): string {
  const lines = f.width === f.height ? String(f.width) : `${f.width}×${f.height}`;
  if (f.game_type === "Go") return product("recordFollowedGo", lines, f.engine);
  const rule = { Freestyle: "ruleFreestyle", Standard: "ruleStandard", Renju: "ruleRenju", Caro: "ruleCaro" }[f.gomoku_rule ?? "Freestyle"];
  return product("recordFollowedGomoku", product(rule), lines, f.engine);
}

/** A game's engine box (人机对弈, 引擎对战) on the open record: every entry as "[n]name"; an entry of
 *  another 引擎类别 than the record needs stays listed, greyed, its category after its name. It
 *  starts on `preferred` when that one can play, else on the first that can (none: nothing chosen).
 *  `note` says why entries are greyed, or that the list has no engine that can play ("" when every
 *  entry can). Each option keeps its entry's id ([`chosenId`]). */
export function gameEngineSelect(key: string, preferred: number): { select: HTMLSelectElement; note: string } {
  const v = state.view!;
  const entries = v.settings.engine.engines;
  const required = recordCategory(v.document.game_type, v.document.gomoku_rule);
  const select = document.createElement("select");
  select.dataset.key = key;
  entries.forEach((entry, k) => {
    const o = document.createElement("option");
    const label = `[${k + 1}]${entry.name}`;
    o.disabled = !canPlay(entry, required);
    o.textContent = o.disabled ? product("playEngineOther", label, categoryName(entryCategory(entry.category))) : label;
    o.dataset.id = entry.id;
    select.append(o);
  });
  select.selectedIndex = firstPlayable(entries, required, preferred);
  const usable = entries.filter((e) => canPlay(e, required)).length;
  const note = usable === entries.length ? "" : usable === 0 ? product("categoryMismatchNone", categoryName(required)) : product("playEngineNote", categoryName(required));
  return { select, note };
}

/** The id of the entry chosen in a [`gameEngineSelect`] box (null: none chosen). Commands name
 *  the entry by it: the list is grouped by 引擎类别, so an entry identified while the box is open
 *  moves, and the box's position would name another entry. */
export function chosenId(select: HTMLSelectElement): string | null {
  return select.selectedOptions[0]?.dataset.id ?? null;
}

/** Where the entry chosen in a [`gameEngineSelect`] box stands in the list shown (-1: none
 *  chosen, or it is gone): for what the dialog shows of it, never for a command. */
export function chosenEntry(select: HTMLSelectElement): number {
  const id = chosenId(select);
  return id === null ? -1 : (state.view?.settings.engine.engines.findIndex((e) => e.id === id) ?? -1);
}

/** A game or engine game stopped because its engine, once started, reported another 引擎类别
 *  than the record needs. */
export function categoryStopText(stop: CategoryStopView): string {
  return product("playCategoryStopped", stop.engine, categoryName(stop.engine_category), categoryName(stop.record_category));
}

// Above the bottom bar, as the notice of a finished whole-game analysis; it goes by itself.
registerViewHandler((view) => {
  if (view.record_followed) barNotice(recordFollowedText(view.record_followed), 5000, "success");
});
