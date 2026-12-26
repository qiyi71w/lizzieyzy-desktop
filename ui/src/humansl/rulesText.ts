// Pure rules-source selection and explanation text for AI 陪练's setup dialog.
import type { HumanSlRulesSource, HumanSlRulesView, HumanSlSettingsView } from "../contract/generated";
import { product, registerProduct } from "../i18n/index.ts";

registerProduct({
  ZhCn: {
    humanSlRulesOrigin: "从当前局面开始时沿用原谱的规则",
    humanSlRulesEngine: "运行中的引擎使用的规则，可在「KataGo规则设置」中修改",
    humanSlRulesNewBoardStartup: "新棋盘开局时将应用的规则，可在「KataGo规则设置」中修改",
    humanSlRulesStartup: "引擎还没有报告规则，按启动时自动应用的规则",
    humanSlRulesDefault: "引擎没有报告规则，也没有启动时自动应用的规则，按 2027 中国规则",
  },
  ZhTw: {
    humanSlRulesOrigin: "從目前局面開始時沿用原譜的規則",
    humanSlRulesEngine: "執行中的引擎使用的規則，可在「KataGo規則設定」中修改",
    humanSlRulesNewBoardStartup: "新棋盤開局時將套用的規則，可在「KataGo規則設定」中修改",
    humanSlRulesStartup: "引擎還沒有回報規則，按啟動時自動套用的規則",
    humanSlRulesDefault: "引擎沒有回報規則，也沒有啟動時自動套用的規則，按 2027 中國規則",
  },
  EnUs: {
    humanSlRulesOrigin: "Continuing from this position uses the original record’s rules",
    humanSlRulesEngine: "The running engine's rules; change them in KataGo rule settings",
    humanSlRulesNewBoardStartup: "Rules applied when starting on a new board; change them in KataGo rule settings",
    humanSlRulesStartup: "The engine has not reported its rules yet: the rules applied at KataGo startup",
    humanSlRulesDefault: "No rules reported by the engine or applied at KataGo startup: the 2027 Chinese rules",
  },
  JaJp: {
    humanSlRulesOrigin: "現在の局面から始めるときは元の棋譜のルールを使います",
    humanSlRulesEngine: "実行中のエンジンのルールです。「KataGoのルール設定」で変更できます",
    humanSlRulesNewBoardStartup: "新しい盤面で対局を始めるときに適用されるルールです。「KataGoのルール設定」で変更できます",
    humanSlRulesStartup: "エンジンがまだルールを報告していないため、起動時に自動適用するルールを使います",
    humanSlRulesDefault: "エンジンが報告したルールも起動時に自動適用するルールもないため、2027 年中国ルールを使います",
  },
  KoKr: {
    humanSlRulesOrigin: "현재 국면에서 시작하면 원래 기보의 규칙을 사용합니다",
    humanSlRulesEngine: "실행 중인 엔진의 룰입니다. '카타고 규칙 설정'에서 바꿀 수 있습니다",
    humanSlRulesNewBoardStartup: "새 바둑판에서 시작할 때 적용되는 룰입니다. '카타고 규칙 설정'에서 바꿀 수 있습니다",
    humanSlRulesStartup: "엔진이 아직 룰을 알리지 않아, 시작 시 자동 적용하는 룰을 씁니다",
    humanSlRulesDefault: "엔진이 알린 룰도, 시작 시 자동 적용하는 룰도 없어 2027 중국룰을 씁니다",
  },
  ThTh: {
    humanSlRulesOrigin: "เมื่อเล่นต่อจากตำแหน่งปัจจุบัน จะใช้กติกาของบันทึกเกมเดิม",
    humanSlRulesEngine: "กติกาของเอนจินที่กำลังทำงาน เปลี่ยนได้ที่ \"KataGo การตั้งค่ากฎ\"",
    humanSlRulesNewBoardStartup: "กติกาที่จะใช้เมื่อเริ่มจากกระดานใหม่ เปลี่ยนได้ที่ \"KataGo การตั้งค่ากฎ\"",
    humanSlRulesStartup: "เอนจินยังไม่ได้แจ้งกติกา จึงใช้กติกาที่ใช้อัตโนมัติตอนเริ่ม KataGo",
    humanSlRulesDefault: "ไม่มีกติกาที่เอนจินแจ้งหรือที่ใช้อัตโนมัติตอนเริ่ม จึงใช้กติกาจีน 2027",
  },
});

/** 陪练规则 of the game the setup would start: on a new board or from the current position. */
export function coachRulesFor(
  hs: Pick<HumanSlSettingsView, "rules" | "current_rules">,
  fromCurrent: boolean,
): HumanSlRulesView {
  return fromCurrent ? hs.current_rules : hs.rules;
}

/** Where 陪练规则 come from. */
export function coachRulesNote(source: HumanSlRulesSource): string {
  switch (source) {
    case "Origin": return product("humanSlRulesOrigin");
    case "Engine": return product("humanSlRulesEngine");
    case "NewBoardStartup": return product("humanSlRulesNewBoardStartup");
    case "Startup": return product("humanSlRulesStartup");
    default: return product("humanSlRulesDefault");
  }
}
