// The Gomoku parts of the record controls: the 五子棋规则 panel (规则, Shift+D and 引擎规则 on a
// Gomoku record), the rule choice it shares with the board size dialog, and the 和棋归属 marker the
// panel, the toolbar and the game dialogs show beside their steppers (GLOSSARY.md 五子棋规则, 和棋归属).
import { run, state } from "../app";
import type { GomokuRule } from "../contract/generated";
import { icon } from "../design/icons";
import { stepper } from "../design/stepper";
import { formPanel } from "../dialogs";
import { button, footer, groupNote, input, primaryButton, row } from "../engine/controls";
import { product, registerProduct } from "../i18n";
import { DRAW_BIAS, drawLean, GOMOKU_RULES } from "./newRecord";
import { edit } from "./state";
import "./chrome.css";

registerProduct({
  ZhCn: {
    gameType: "棋类",
    gameGo: "围棋",
    gameGomoku: "五子棋",
    gomokuRule: "五子棋规则",
    ruleFreestyle: "无禁手",
    ruleFreestyleNote: "长连也算胜",
    ruleStandard: "无禁手六不胜",
    ruleStandardNote: "只有恰好五连算胜",
    ruleRenju: "有禁手",
    ruleRenjuNote: "黑方不能下三三、四四、长连",
    ruleCaro: "Caro",
    ruleCaroNote: "两端都被对方堵住的五连不算胜",
    boardLines: "棋盘大小",
    boardLinesSub: "15–20 路",
    linesUnit: "路",
    gomokuSizeError: "五子棋棋盘只能是 15–20 路。",
    newGoRecord: "围棋棋谱（19 路）",
    newGomokuRenju: "五子棋 · 有禁手（15 路）",
    newGomokuFreestyle: "五子棋 · 无禁手（15 路）",
    newGomokuStandard: "五子棋 · 无禁手六不胜（15 路）",
    newGomokuCaro: "五子棋 · Caro（15 路）",
    newOtherSize: "其他棋盘大小…",
    newRecordKinds: "新建其他棋类或规则的棋谱",
    drawBias: "和棋归属",
    drawBiasSub: "引擎搜索时把和棋算作哪一方胜，0 为各算一半。不写入棋谱，重启后回到 0。",
    drawBiasTip: "和棋归属：引擎搜索时把和棋算作哪一方胜。0 为各算一半；正数多算给白方（黑方更积极求胜），负数多算给黑方（白方更积极求胜）。只影响引擎的着法选择，显示的胜率不变；不写入棋谱，重启后回到 0。",
    drawEven: "各半",
    drawLeanWhite: "和棋时白方计 {0}%",
    drawLeanBlack: "和棋时黑方计 {0}%",
    gomokuRulesNote: "棋类和棋盘大小在新建时选定；改规则后按新规则重新判定胜负和禁手点。",
  },
  ZhTw: {
    gameType: "棋類",
    gameGo: "圍棋",
    gameGomoku: "五子棋",
    gomokuRule: "五子棋規則",
    ruleFreestyle: "無禁手",
    ruleFreestyleNote: "長連也算勝",
    ruleStandard: "無禁手六不勝",
    ruleStandardNote: "只有恰好五連算勝",
    ruleRenju: "有禁手",
    ruleRenjuNote: "黑方不能下三三、四四、長連",
    ruleCaro: "Caro",
    ruleCaroNote: "兩端都被對方堵住的五連不算勝",
    boardLines: "棋盤大小",
    boardLinesSub: "15–20 路",
    linesUnit: "路",
    gomokuSizeError: "五子棋棋盤只能是 15–20 路。",
    newGoRecord: "圍棋棋譜（19 路）",
    newGomokuRenju: "五子棋 · 有禁手（15 路）",
    newGomokuFreestyle: "五子棋 · 無禁手（15 路）",
    newGomokuStandard: "五子棋 · 無禁手六不勝（15 路）",
    newGomokuCaro: "五子棋 · Caro（15 路）",
    newOtherSize: "其他棋盤大小…",
    newRecordKinds: "新建其他棋類或規則的棋譜",
    drawBias: "和棋歸屬",
    drawBiasSub: "引擎搜尋時把和棋算作哪一方勝，0 為各算一半。不寫入棋譜，重新啟動後回到 0。",
    drawBiasTip: "和棋歸屬：引擎搜尋時把和棋算作哪一方勝。0 為各算一半；正數多算給白方（黑方更積極求勝），負數多算給黑方（白方更積極求勝）。只影響引擎的著法選擇，顯示的勝率不變；不寫入棋譜，重新啟動後回到 0。",
    drawEven: "各半",
    drawLeanWhite: "和棋時白方計 {0}%",
    drawLeanBlack: "和棋時黑方計 {0}%",
    gomokuRulesNote: "棋類和棋盤大小在新建時選定；改規則後按新規則重新判定勝負和禁手點。",
  },
  EnUs: {
    gameType: "Game type",
    gameGo: "Go",
    gameGomoku: "Gomoku",
    gomokuRule: "Gomoku rule",
    ruleFreestyle: "Freestyle",
    ruleFreestyleNote: "Six or more in a row also wins",
    ruleStandard: "Standard",
    ruleStandardNote: "Only exactly five in a row wins",
    ruleRenju: "Renju",
    ruleRenjuNote: "Black may not make a double three, double four or overline",
    ruleCaro: "Caro",
    ruleCaroNote: "A five blocked at both ends by the opponent does not win",
    boardLines: "Board size",
    boardLinesSub: "15 to 20 lines",
    linesUnit: "lines",
    gomokuSizeError: "A Gomoku board has 15 to 20 lines.",
    newGoRecord: "Go game record (19×19)",
    newGomokuRenju: "Gomoku · Renju (15×15)",
    newGomokuFreestyle: "Gomoku · Freestyle (15×15)",
    newGomokuStandard: "Gomoku · Standard (15×15)",
    newGomokuCaro: "Gomoku · Caro (15×15)",
    newOtherSize: "Other board size…",
    newRecordKinds: "New game record of another game type or rule",
    drawBias: "Draw bias",
    drawBiasSub: "Which side the engine counts a draw for while it searches; 0 counts it half for each. Not saved in the game record; back to 0 after a restart.",
    drawBiasTip: "Draw bias: which side the engine counts a draw for while it searches. 0 counts it half for each side; positive values count it more for White (Black plays harder to win), negative values more for Black (White plays harder to win). It only changes the engine's move choice, not the win rates shown. It is not saved in the game record and goes back to 0 after a restart.",
    drawEven: "Even",
    drawLeanWhite: "A draw counts {0}% for White",
    drawLeanBlack: "A draw counts {0}% for Black",
    gomokuRulesNote: "The game type and board size are chosen when the game record is created. After a rule change, wins and forbidden points are judged by the new rule.",
  },
  JaJp: {
    gameType: "ゲームの種類",
    gameGo: "囲碁",
    gameGomoku: "五目並べ",
    gomokuRule: "五目並べのルール",
    ruleFreestyle: "禁手なし",
    ruleFreestyleNote: "長連も勝ち",
    ruleStandard: "禁手なし・長連不可",
    ruleStandardNote: "ちょうど五連だけが勝ち",
    ruleRenju: "禁手あり",
    ruleRenjuNote: "黒は三三・四四・長連を打てない",
    ruleCaro: "Caro",
    ruleCaroNote: "両端を相手に止められた五連は勝ちにならない",
    boardLines: "盤のサイズ",
    boardLinesSub: "15〜20 路",
    linesUnit: "路",
    gomokuSizeError: "五目並べの盤は 15〜20 路です。",
    newGoRecord: "囲碁の棋譜（19 路）",
    newGomokuRenju: "五目並べ・禁手あり（15 路）",
    newGomokuFreestyle: "五目並べ・禁手なし（15 路）",
    newGomokuStandard: "五目並べ・禁手なし・長連不可（15 路）",
    newGomokuCaro: "五目並べ・Caro（15 路）",
    newOtherSize: "その他の盤サイズ…",
    newRecordKinds: "ほかの種類やルールの棋譜を新規作成",
    drawBias: "引き分けの扱い",
    drawBiasSub: "探索中にエンジンが引き分けをどちらの勝ちとして数えるか。0 は半分ずつです。棋譜には保存されず、再起動すると 0 に戻ります。",
    drawBiasTip: "引き分けの扱い：探索中にエンジンが引き分けをどちらの勝ちとして数えるか。0 は半分ずつ。正の値は白の勝ちに多く数え（黒がより積極的に勝ちを狙う）、負の値は黒の勝ちに多く数えます（白がより積極的に勝ちを狙う）。エンジンの着手選択だけに影響し、表示される勝率は変わりません。棋譜には保存されず、再起動すると 0 に戻ります。",
    drawEven: "半々",
    drawLeanWhite: "引き分けは白の勝ちとして {0}%",
    drawLeanBlack: "引き分けは黒の勝ちとして {0}%",
    gomokuRulesNote: "ゲームの種類と盤のサイズは新規作成時に決まります。ルールを変えると、勝敗と禁手点を新しいルールで判定し直します。",
  },
  KoKr: {
    gameType: "게임 종류",
    gameGo: "바둑",
    gameGomoku: "오목",
    gomokuRule: "오목 규칙",
    ruleFreestyle: "금수 없음",
    ruleFreestyleNote: "장목도 승리",
    ruleStandard: "금수 없음·장목 불인정",
    ruleStandardNote: "정확히 다섯 개만 승리",
    ruleRenju: "금수 있음",
    ruleRenjuNote: "흑은 삼삼·사사·장목을 둘 수 없음",
    ruleCaro: "Caro",
    ruleCaroNote: "양 끝이 모두 상대에게 막힌 오목은 승리가 아님",
    boardLines: "판 크기",
    boardLinesSub: "15–20줄",
    linesUnit: "줄",
    gomokuSizeError: "오목 판은 15–20줄입니다.",
    newGoRecord: "바둑 기보 (19줄)",
    newGomokuRenju: "오목 · 금수 있음 (15줄)",
    newGomokuFreestyle: "오목 · 금수 없음 (15줄)",
    newGomokuStandard: "오목 · 금수 없음·장목 불인정 (15줄)",
    newGomokuCaro: "오목 · Caro (15줄)",
    newOtherSize: "다른 판 크기…",
    newRecordKinds: "다른 게임 종류나 규칙의 새 기보",
    drawBias: "무승부 귀속",
    drawBiasSub: "엔진이 탐색할 때 무승부를 어느 쪽 승리로 셀지 정합니다. 0은 절반씩입니다. 기보에 저장되지 않으며 다시 시작하면 0으로 돌아갑니다.",
    drawBiasTip: "무승부 귀속: 엔진이 탐색할 때 무승부를 어느 쪽 승리로 셀지 정합니다. 0은 절반씩, 양수는 백 쪽으로 더 많이(흑이 더 적극적으로 이기려 함), 음수는 흑 쪽으로 더 많이 셉니다(백이 더 적극적으로 이기려 함). 엔진의 착수 선택에만 영향을 주며 표시되는 승률은 바뀌지 않습니다. 기보에 저장되지 않으며 다시 시작하면 0으로 돌아갑니다.",
    drawEven: "반반",
    drawLeanWhite: "무승부를 백 승리로 {0}% 계산",
    drawLeanBlack: "무승부를 흑 승리로 {0}% 계산",
    gomokuRulesNote: "게임 종류와 판 크기는 새로 만들 때 정합니다. 규칙을 바꾸면 새 규칙으로 승패와 금수점을 다시 판정합니다.",
  },
  ThTh: {
    gameType: "ประเภทเกม",
    gameGo: "โกะ",
    gameGomoku: "โกะโมกุ",
    gomokuRule: "กติกาโกะโมกุ",
    ruleFreestyle: "ไม่มีข้อห้าม",
    ruleFreestyleNote: "เรียงเกินห้าก็ชนะ",
    ruleStandard: "ไม่มีข้อห้าม ห้าพอดี",
    ruleStandardNote: "ชนะเฉพาะเมื่อเรียงได้ห้าพอดี",
    ruleRenju: "มีข้อห้าม",
    ruleRenjuNote: "ฝ่ายดำห้ามเดินสามสาม สี่สี่ หรือเรียงเกินห้า",
    ruleCaro: "Caro",
    ruleCaroNote: "แถวห้าที่ถูกฝ่ายตรงข้ามปิดทั้งสองปลายไม่นับว่าชนะ",
    boardLines: "ขนาดกระดาน",
    boardLinesSub: "15–20 เส้น",
    linesUnit: "เส้น",
    gomokuSizeError: "กระดานโกะโมกุมีขนาด 15–20 เส้น",
    newGoRecord: "บันทึกหมากโกะ (19 เส้น)",
    newGomokuRenju: "โกะโมกุ · มีข้อห้าม (15 เส้น)",
    newGomokuFreestyle: "โกะโมกุ · ไม่มีข้อห้าม (15 เส้น)",
    newGomokuStandard: "โกะโมกุ · ไม่มีข้อห้าม ห้าพอดี (15 เส้น)",
    newGomokuCaro: "โกะโมกุ · Caro (15 เส้น)",
    newOtherSize: "ขนาดกระดานอื่น…",
    newRecordKinds: "สร้างบันทึกหมากใหม่ของเกมหรือกติกาอื่น",
    drawBias: "การนับผลเสมอ",
    drawBiasSub: "เอนจินนับผลเสมอเป็นชัยชนะของฝ่ายใดขณะค้นหา 0 คือนับให้ฝ่ายละครึ่ง ไม่บันทึกลงบันทึกหมาก และกลับเป็น 0 เมื่อเปิดโปรแกรมใหม่",
    drawBiasTip: "การนับผลเสมอ: เอนจินนับผลเสมอเป็นชัยชนะของฝ่ายใดขณะค้นหา 0 คือนับให้ฝ่ายละครึ่ง ค่าบวกนับให้ขาวมากขึ้น (ดำเล่นเพื่อชนะอย่างจริงจังขึ้น) ค่าลบนับให้ดำมากขึ้น (ขาวเล่นเพื่อชนะอย่างจริงจังขึ้น) มีผลเฉพาะการเลือกตาเดินของเอนจิน อัตราชนะที่แสดงไม่เปลี่ยน ไม่บันทึกลงบันทึกหมาก และกลับเป็น 0 เมื่อเปิดโปรแกรมใหม่",
    drawEven: "ครึ่งต่อครึ่ง",
    drawLeanWhite: "ผลเสมอนับให้ขาว {0}%",
    drawLeanBlack: "ผลเสมอนับให้ดำ {0}%",
    gomokuRulesNote: "ประเภทเกมและขนาดกระดานเลือกตอนสร้างบันทึกหมาก เมื่อเปลี่ยนกติกา จะตัดสินแพ้ชนะและจุดห้ามเดินใหม่ตามกติกาใหม่",
  },
});

/** Whether the open record is a Gomoku record. */
export function gomokuRecord(): boolean {
  return state.view?.document.game_type === "Gomoku";
}

/** The four 五子棋规则 as a radio list, one row each: the radio, the rule's name and its
 *  explanation under it; the chosen row in the selected style. `value()` is the chosen rule. */
export function ruleChoices(host: HTMLElement, current: GomokuRule, key: string, label: string): { list: HTMLElement; value: () => GomokuRule } {
  const list = document.createElement("div");
  list.className = "rules-sets gomoku-rule-list";
  list.setAttribute("role", "radiogroup");
  list.setAttribute("aria-label", label);
  const radios = GOMOKU_RULES.map((rule) => {
    const radio = input(rule, "radio");
    radio.name = key;
    radio.checked = rule === current;
    radio.dataset.key = `${key}.${rule}`;
    const choice = document.createElement("label");
    choice.className = "ds-row rules-set";
    const text = document.createElement("span");
    text.className = "ds-row-text";
    const title = document.createElement("span");
    title.className = "ds-row-title";
    title.textContent = product(`rule${rule}`);
    const sub = document.createElement("span");
    sub.className = "ds-row-sub";
    sub.textContent = product(`rule${rule}Note`);
    text.append(title, sub);
    choice.append(radio, text);
    list.append(choice);
    return radio;
  });
  host.append(list);
  return { list, value: () => (radios.find((r) => r.checked)?.value as GomokuRule | undefined) ?? current };
}

/** "+4" / "0" / "-4": a 和棋归属 value as the steppers show it. */
export function drawBiasText(value: number): string {
  return value > 0 ? `+${value}` : String(value);
}

/** The marker after a 和棋归属 stepper: 各半 at 0, else the side a draw counts for (its stone) and
 *  that side's share of a draw. `set` shows a value. */
export function drawLeanMark(key: string): { el: HTMLElement; set: (value: number) => void } {
  const el = document.createElement("span");
  el.className = "draw-lean";
  el.dataset.key = key;
  let shown: number | null = null;
  const set = (value: number) => {
    if (value === shown) return;
    shown = value;
    const lean = drawLean(value);
    el.classList.toggle("even", !lean);
    if (!lean) {
      el.replaceChildren(product("drawEven"));
      el.removeAttribute("aria-label");
      return;
    }
    const percent = document.createElement("span");
    percent.textContent = `${lean.percent}%`;
    el.replaceChildren(icon(lean.side === "White" ? "stone-white" : "stone-black"), percent);
    el.setAttribute("aria-label", product(lean.side === "White" ? "drawLeanWhite" : "drawLeanBlack", lean.percent));
  };
  return { el, set };
}

/** A 和棋归属 field in a stepper (−10…+10, step 1, shown signed), showing `current()`. `apply`
 *  takes a typed or stepped value held to the range; a text that is no whole number puts
 *  `current()` back. */
export function drawBiasField(key: string, current: () => number, apply: (value: number) => void): { field: HTMLInputElement; box: HTMLElement } {
  const field = input(drawBiasText(current()));
  field.inputMode = "numeric";
  field.min = String(DRAW_BIAS.min);
  field.max = String(DRAW_BIAS.max);
  field.step = "1";
  field.dataset.key = key;
  field.addEventListener("change", () => {
    const text = field.value.trim();
    const n = /^[+-]?\d+$/.test(text) ? Math.min(DRAW_BIAS.max, Math.max(DRAW_BIAS.min, Number(text))) : current();
    field.value = drawBiasText(n);
    apply(n);
  });
  return { field, box: stepper(field, { format: drawBiasText }) };
}

/** 和棋归属 in a game dialog on a Gomoku record (in place of 贴目): the session's value, which the
 *  game's engines take. `value()` reads the draft; `apply(record)` makes it the session's value
 *  (the toolbar's), when it changed, before the game starts on the record the dialog was opened
 *  on. */
export function drawBiasRow(host: HTMLElement, key: string): { value: () => number; apply: (record: number | null) => Promise<unknown> } {
  let draft = state.view?.draw_bias ?? 0;
  const lean = drawLeanMark(`${key}Lean`);
  lean.set(draft);
  const { box } = drawBiasField(key, () => draft, (n) => {
    draft = n;
    lean.set(n);
  });
  row(host, product("drawBias"), product("drawBiasSub"), box, lean.el);
  return {
    value: () => draft,
    apply: async (record) => (draft !== state.view?.draw_bias ? run({ type: "SetDrawBias", value: draft }, record) : null),
  };
}

/** The 五子棋规则 panel while it is open, for the acceptance report. */
let openPanel: HTMLElement | null = null;

/** 五子棋规则 (规则, Shift+D and 引擎规则 on a Gomoku record): the four rules, each with its
 *  explanation, then 和棋归属 (the toolbar's value) and a note. 确定 applies the rule to the record
 *  and the draw bias to the session as one command for the record the panel was opened on; the
 *  core applies neither when another record is open by then (a file dropped meanwhile), even
 *  one whose view has not arrived yet. 取消 drops both. No engine is needed: the rule is the
 *  record's. */
export async function openGomokuRules(): Promise<void> {
  const view = state.view;
  if (!view || openPanel) return;
  const doc = view.document.id;
  const rule = view.document.gomoku_rule;
  const bias = view.draw_bias;
  const body = document.createElement("div");
  body.className = "engine-rules rules-panel gomoku-rules";
  const rules = ruleChoices(body, rule, "gomokuRules.rule", product("gomokuRule"));
  let draft = bias;
  const lean = drawLeanMark("gomokuRules.drawLean");
  lean.set(bias);
  const { box } = drawBiasField("gomokuRules.drawBias", () => draft, (n) => {
    draft = n;
    lean.set(n);
  });
  row(body, product("drawBias"), product("drawBiasSub"), box, lean.el);
  groupNote(body, product("gomokuRulesNote"));
  const dialog = formPanel(product("gomokuRule"), body);
  const ok = primaryButton(product("ok"), async () => {
    const chosen = rules.value();
    await dialog.close();
    if (chosen === rule && draft === bias) return;
    await edit({ op: "ApplyGomokuRules", document: doc, rule: chosen, draw_bias: draft }, doc);
  });
  const cancel = button(product("cancel"), () => void dialog.close());
  cancel.dataset.key = "gomokuRules.cancel";
  footer(body, { primary: ok, cancel });
  openPanel = body;
  await dialog.closed;
  openPanel = null;
}

/** The open 五子棋规则 panel for the acceptance probe: the chosen rule, the draw bias field and its
 *  marker, and what runs past the panel; null while closed. */
export function gomokuRulesReport() {
  if (!openPanel) return null;
  const box = openPanel.closest(".modal-box")!.getBoundingClientRect();
  const past = [...openPanel.querySelectorAll<HTMLElement>(".ds-row > *, .ds-row-control > *, .ds-note")].filter((el) => {
    const r = el.getBoundingClientRect();
    return r.width > 0 && (r.right > box.right + 0.5 || r.left < box.left - 0.5);
  }).map((el) => el.textContent ?? el.className);
  return {
    rule: openPanel.querySelector<HTMLInputElement>("input[name='gomokuRules.rule']:checked")?.value ?? null,
    rules: [...openPanel.querySelectorAll<HTMLElement>(".rules-set")].map((r) => r.textContent ?? ""),
    drawBias: openPanel.querySelector<HTMLInputElement>("[data-key='gomokuRules.drawBias']")?.value ?? null,
    lean: openPanel.querySelector<HTMLElement>("[data-key='gomokuRules.drawLean']")?.textContent ?? null,
    note: openPanel.querySelector(".ds-note")?.textContent ?? "",
    past,
    scrolls: openPanel.scrollHeight > openPanel.clientHeight + 1,
  };
}
