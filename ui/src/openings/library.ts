// 开局库 (GLOSSARY.md) in the game dialogs: the 人机对弈 dialogs' 开局库 choice and the 引擎对局
// dialog's 加载开局 (不用 / 开局库：… / SGF 文件…) with 随机 | 按顺序, both on a Gomoku record. Only a
// library whose 五子棋规则 is the record's can be chosen; the core refuses any other.
import { state } from "../app";
import type { GomokuRule, OpeningLibraryView, OpeningProblem } from "../contract/generated";
import { row, segmented } from "../engine/controls";
import { product, registerProduct, t } from "../i18n";
import "../editing/gomoku";
import "../game/gomokuEnd";
import "./openings.css";

registerProduct({
  ZhCn: {
    openingLibrary: "开局库",
    openingNone: "不用开局库",
    openingOption: "{0}（{1} · {2} 个）",
    openingBuiltinName: "KataGomo 五手开局",
    openingGameSub: "每局随机取一个开局。规则与当前棋谱相同的开局库才能选；在「{0}」中导入。",
    openingContinueSub: "当前局面续弈时不用开局库。",
    matchLoadOpening: "加载开局",
    matchOpeningNone: "不用",
    matchOpeningLibrary: "开局库：{0}",
    matchOpeningSgf: "SGF 文件…",
    matchOpeningRandom: "随机",
    matchOpeningInOrder: "按顺序",
    matchOpeningRandomSub: "每盘随机取一个开局。",
    matchOpeningOrderSub: "每个开局下两盘，交换黑白。",
    matchOpeningSgfSub: "从选好的 SGF 文件开局。",
    openingLibraryRuleMismatch: "这个开局库的规则与当前棋谱不同，不能用它开局。换一个规则相同的开局库，或不用开局库。",
    openingLibraryMissing: "这个开局库已经删除。换一个开局库后再开始。",
    openingLibraryBuiltin: "内置开局库不能删除。",
    openingAtLine: "第 {0} 行",
    openingAtGame: "第 {0} 局",
    openingFaultUnreadableLine: "不是「尺寸 着法…」的格式。",
    openingFaultUnreadableFile: "无法读取这个 SGF 文件。",
    openingFaultNoOpenings: "文件里没有开局。",
    openingFaultBoardSize: "棋盘大小「{0}」不行，开局只能在 15–20 路的方形棋盘上。",
    openingFaultNoMoves: "没有着法。",
    openingFaultNotAlternating: "开局须从空棋盘由黑方先下、黑白轮流，不能有摆子。",
    openingFaultMixedRules: "与前面各局写的规则不同。",
    openingFaultPoint: "「{0}」不是棋盘上的点（坐标跳过 I 列）。",
    openingFaultOccupied: "{0} 已经有子。",
    openingFaultForbidden: "{0} 是黑方禁手（{1}），有禁手规则不允许。",
    openingFaultFive: "下到 {0} 已连成五，开局不能是已结束的对局。",
    openingRejected: "{0}：{1}",
    openingRejectedTitle: "开局库没有导入",
    openingRejectedNext: "「{0}」整个文件都没有导入。改正这一处后再导入。",
  },
  ZhTw: {
    openingLibrary: "開局庫",
    openingNone: "不用開局庫",
    openingOption: "{0}（{1} · {2} 個）",
    openingBuiltinName: "KataGomo 五手開局",
    openingGameSub: "每局隨機取一個開局。規則與目前棋譜相同的開局庫才能選；在「{0}」中匯入。",
    openingContinueSub: "目前局面續弈時不用開局庫。",
    matchLoadOpening: "載入開局",
    matchOpeningNone: "不用",
    matchOpeningLibrary: "開局庫：{0}",
    matchOpeningSgf: "SGF 檔案…",
    matchOpeningRandom: "隨機",
    matchOpeningInOrder: "按順序",
    matchOpeningRandomSub: "每盤隨機取一個開局。",
    matchOpeningOrderSub: "每個開局下兩盤，交換黑白。",
    matchOpeningSgfSub: "從選好的 SGF 檔案開局。",
    openingLibraryRuleMismatch: "這個開局庫的規則與目前棋譜不同，不能用它開局。換一個規則相同的開局庫，或不用開局庫。",
    openingLibraryMissing: "這個開局庫已經刪除。換一個開局庫後再開始。",
    openingLibraryBuiltin: "內建開局庫不能刪除。",
    openingAtLine: "第 {0} 行",
    openingAtGame: "第 {0} 局",
    openingFaultUnreadableLine: "不是「尺寸 著法…」的格式。",
    openingFaultUnreadableFile: "無法讀取這個 SGF 檔案。",
    openingFaultNoOpenings: "檔案裡沒有開局。",
    openingFaultBoardSize: "棋盤大小「{0}」不行，開局只能在 15–20 路的方形棋盤上。",
    openingFaultNoMoves: "沒有著法。",
    openingFaultNotAlternating: "開局須從空棋盤由黑方先下、黑白輪流，不能有擺子。",
    openingFaultMixedRules: "與前面各局寫的規則不同。",
    openingFaultPoint: "「{0}」不是棋盤上的點（座標跳過 I 列）。",
    openingFaultOccupied: "{0} 已經有子。",
    openingFaultForbidden: "{0} 是黑方禁手（{1}），有禁手規則不允許。",
    openingFaultFive: "下到 {0} 已連成五，開局不能是已結束的對局。",
    openingRejected: "{0}：{1}",
    openingRejectedTitle: "開局庫沒有匯入",
    openingRejectedNext: "「{0}」整個檔案都沒有匯入。改正這一處後再匯入。",
  },
  EnUs: {
    openingLibrary: "Opening library",
    openingNone: "No opening library",
    openingOption: "{0} ({1} · {2})",
    openingBuiltinName: "KataGomo five-move openings",
    openingGameSub: "Each game starts from an opening picked at random. Only libraries with the record's rule can be chosen; import them in “{0}”.",
    openingContinueSub: "Not used when continuing from the current position.",
    matchLoadOpening: "Load opening",
    matchOpeningNone: "None",
    matchOpeningLibrary: "Opening library: {0}",
    matchOpeningSgf: "SGF files…",
    matchOpeningRandom: "Random",
    matchOpeningInOrder: "In order",
    matchOpeningRandomSub: "Each game starts from an opening picked at random.",
    matchOpeningOrderSub: "Each opening is played twice, the engines swapping colors.",
    matchOpeningSgfSub: "Games start from the SGF files you chose.",
    openingLibraryRuleMismatch: "This opening library's rule differs from the record's, so it can't start this game. Choose a library with the same rule, or no opening library.",
    openingLibraryMissing: "This opening library was deleted. Choose another one, then start again.",
    openingLibraryBuiltin: "The built-in opening library can't be deleted.",
    openingAtLine: "Line {0}",
    openingAtGame: "Game {0}",
    openingFaultUnreadableLine: "it isn't in the form “size moves…”.",
    openingFaultUnreadableFile: "The SGF file can't be read.",
    openingFaultNoOpenings: "The file holds no openings.",
    openingFaultBoardSize: "board size “{0}” can't be used; openings need a square board of 15 to 20 lines.",
    openingFaultNoMoves: "it has no moves.",
    openingFaultNotAlternating: "an opening must start on an empty board with Black, the colors alternating, without setup stones.",
    openingFaultMixedRules: "it names another rule than the games before it.",
    openingFaultPoint: "“{0}” isn't a point on the board (columns skip I).",
    openingFaultOccupied: "{0} already holds a stone.",
    openingFaultForbidden: "{0} is a forbidden move for Black ({1}) under Renju.",
    openingFaultFive: "{0} makes five in a row; an opening can't be a finished game.",
    openingRejected: "{0}: {1}",
    openingRejectedTitle: "Opening library not imported",
    openingRejectedNext: "Nothing from “{0}” was imported. Correct this, then import it again.",
  },
  JaJp: {
    openingLibrary: "開局ライブラリ",
    openingNone: "開局ライブラリを使わない",
    openingOption: "{0}（{1} · {2} 個）",
    openingBuiltinName: "KataGomo 五手開局",
    openingGameSub: "対局ごとに開局をランダムに選びます。棋譜と同じルールの開局ライブラリだけを選べます。「{0}」で読み込みます。",
    openingContinueSub: "現在の局面から続けるときは使いません。",
    matchLoadOpening: "開局を読み込む",
    matchOpeningNone: "使わない",
    matchOpeningLibrary: "開局ライブラリ：{0}",
    matchOpeningSgf: "SGF ファイル…",
    matchOpeningRandom: "ランダム",
    matchOpeningInOrder: "順番に",
    matchOpeningRandomSub: "対局ごとに開局をランダムに選びます。",
    matchOpeningOrderSub: "各開局を白黒を入れ替えて 2 局ずつ打ちます。",
    matchOpeningSgfSub: "選んだ SGF ファイルから開局します。",
    openingLibraryRuleMismatch: "この開局ライブラリのルールは棋譜と異なるため、この対局には使えません。同じルールの開局ライブラリを選ぶか、使わないでください。",
    openingLibraryMissing: "この開局ライブラリは削除されています。別のものを選んでから始めてください。",
    openingLibraryBuiltin: "内蔵の開局ライブラリは削除できません。",
    openingAtLine: "{0} 行目",
    openingAtGame: "{0} 局目",
    openingFaultUnreadableLine: "「サイズ 着手…」の形式ではありません。",
    openingFaultUnreadableFile: "この SGF ファイルを読み込めません。",
    openingFaultNoOpenings: "ファイルに開局がありません。",
    openingFaultBoardSize: "盤のサイズ「{0}」は使えません。開局は 15～20 路の正方形の盤に限ります。",
    openingFaultNoMoves: "着手がありません。",
    openingFaultNotAlternating: "開局は空の盤から黒が先に打ち、白黒が交互でなければなりません。置き石は使えません。",
    openingFaultMixedRules: "それまでの対局と違うルールが書かれています。",
    openingFaultPoint: "「{0}」は盤上の点ではありません（I 列は飛ばします）。",
    openingFaultOccupied: "{0} にはすでに石があります。",
    openingFaultForbidden: "{0} は黒の禁手（{1}）で、禁手ありのルールでは打てません。",
    openingFaultFive: "{0} で五連になります。終局した対局は開局にできません。",
    openingRejected: "{0}：{1}",
    openingRejectedTitle: "開局ライブラリを読み込めませんでした",
    openingRejectedNext: "「{0}」はすべて読み込まれていません。ここを直してから読み込み直してください。",
  },
  KoKr: {
    openingLibrary: "오프닝 라이브러리",
    openingNone: "오프닝 라이브러리 사용 안 함",
    openingOption: "{0} ({1} · {2}개)",
    openingBuiltinName: "KataGomo 5수 오프닝",
    openingGameSub: "대국마다 오프닝을 무작위로 고릅니다. 기보와 규칙이 같은 오프닝 라이브러리만 고를 수 있으며, “{0}”에서 가져옵니다.",
    openingContinueSub: "현재 국면에서 이어 둘 때는 사용하지 않습니다.",
    matchLoadOpening: "오프닝 불러오기",
    matchOpeningNone: "사용 안 함",
    matchOpeningLibrary: "오프닝 라이브러리: {0}",
    matchOpeningSgf: "SGF 파일…",
    matchOpeningRandom: "무작위",
    matchOpeningInOrder: "순서대로",
    matchOpeningRandomSub: "대국마다 오프닝을 무작위로 고릅니다.",
    matchOpeningOrderSub: "오프닝마다 흑백을 바꿔 두 판씩 둡니다.",
    matchOpeningSgfSub: "고른 SGF 파일에서 시작합니다.",
    openingLibraryRuleMismatch: "이 오프닝 라이브러리는 기보와 규칙이 달라 이 대국에 쓸 수 없습니다. 규칙이 같은 라이브러리를 고르거나 사용하지 마세요.",
    openingLibraryMissing: "이 오프닝 라이브러리는 삭제되었습니다. 다른 라이브러리를 고른 뒤 다시 시작하세요.",
    openingLibraryBuiltin: "내장 오프닝 라이브러리는 삭제할 수 없습니다.",
    openingAtLine: "{0}번째 줄",
    openingAtGame: "{0}번째 대국",
    openingFaultUnreadableLine: "“크기 착수…” 형식이 아닙니다.",
    openingFaultUnreadableFile: "이 SGF 파일을 읽을 수 없습니다.",
    openingFaultNoOpenings: "파일에 오프닝이 없습니다.",
    openingFaultBoardSize: "판 크기 “{0}”은(는) 쓸 수 없습니다. 오프닝은 15~20줄 정사각형 판에서만 됩니다.",
    openingFaultNoMoves: "착수가 없습니다.",
    openingFaultNotAlternating: "오프닝은 빈 판에서 흑이 먼저 두고 흑백이 번갈아 두어야 하며, 놓인 돌이 없어야 합니다.",
    openingFaultMixedRules: "앞의 대국들과 다른 규칙이 적혀 있습니다.",
    openingFaultPoint: "“{0}”은(는) 판 위의 점이 아닙니다(I열은 건너뜀).",
    openingFaultOccupied: "{0}에는 이미 돌이 있습니다.",
    openingFaultForbidden: "{0}은(는) 흑의 금수({1})라 금수 있음 규칙에서는 둘 수 없습니다.",
    openingFaultFive: "{0}에서 오목이 완성됩니다. 끝난 대국은 오프닝이 될 수 없습니다.",
    openingRejected: "{0}: {1}",
    openingRejectedTitle: "오프닝 라이브러리를 가져오지 않았습니다",
    openingRejectedNext: "“{0}”에서는 아무것도 가져오지 않았습니다. 이 부분을 고친 뒤 다시 가져오세요.",
  },
  ThTh: {
    openingLibrary: "คลังหมากเปิด",
    openingNone: "ไม่ใช้คลังหมากเปิด",
    openingOption: "{0} ({1} · {2} แบบ)",
    openingBuiltinName: "หมากเปิด 5 ตาของ KataGomo",
    openingGameSub: "แต่ละเกมเริ่มจากหมากเปิดที่สุ่มเลือก เลือกได้เฉพาะคลังที่ใช้กติกาเดียวกับบันทึกหมาก นำเข้าได้ใน “{0}”",
    openingContinueSub: "ไม่ใช้เมื่อเล่นต่อจากตำแหน่งปัจจุบัน",
    matchLoadOpening: "โหลดหมากเปิด",
    matchOpeningNone: "ไม่ใช้",
    matchOpeningLibrary: "คลังหมากเปิด: {0}",
    matchOpeningSgf: "ไฟล์ SGF…",
    matchOpeningRandom: "สุ่ม",
    matchOpeningInOrder: "ตามลำดับ",
    matchOpeningRandomSub: "แต่ละเกมเริ่มจากหมากเปิดที่สุ่มเลือก",
    matchOpeningOrderSub: "แต่ละหมากเปิดเล่นสองเกม โดยเอนจินสลับดำขาว",
    matchOpeningSgfSub: "เริ่มจากไฟล์ SGF ที่เลือกไว้",
    openingLibraryRuleMismatch: "คลังหมากเปิดนี้ใช้กติกาต่างจากบันทึกหมาก จึงใช้เริ่มเกมนี้ไม่ได้ เลือกคลังที่กติกาเดียวกัน หรือไม่ใช้คลังหมากเปิด",
    openingLibraryMissing: "คลังหมากเปิดนี้ถูกลบแล้ว เลือกคลังอื่นแล้วเริ่มใหม่",
    openingLibraryBuiltin: "ลบคลังหมากเปิดในตัวไม่ได้",
    openingAtLine: "บรรทัดที่ {0}",
    openingAtGame: "เกมที่ {0}",
    openingFaultUnreadableLine: "ไม่อยู่ในรูปแบบ “ขนาด ตาเดิน…”",
    openingFaultUnreadableFile: "อ่านไฟล์ SGF นี้ไม่ได้",
    openingFaultNoOpenings: "ไม่มีหมากเปิดในไฟล์",
    openingFaultBoardSize: "ใช้กระดานขนาด “{0}” ไม่ได้ หมากเปิดต้องอยู่บนกระดานสี่เหลี่ยมจัตุรัส 15–20 เส้น",
    openingFaultNoMoves: "ไม่มีตาเดิน",
    openingFaultNotAlternating: "หมากเปิดต้องเริ่มบนกระดานว่าง ดำเดินก่อนและสลับกันเดิน โดยไม่มีหมากที่วางไว้ก่อน",
    openingFaultMixedRules: "ระบุกติกาต่างจากเกมก่อนหน้า",
    openingFaultPoint: "“{0}” ไม่ใช่จุดบนกระดาน (พิกัดข้ามคอลัมน์ I)",
    openingFaultOccupied: "{0} มีหมากอยู่แล้ว",
    openingFaultForbidden: "{0} เป็นจุดห้ามเดินของดำ ({1}) ตามกติกามีข้อห้าม",
    openingFaultFive: "เดินถึง {0} แล้วเรียงห้า หมากเปิดต้องไม่ใช่เกมที่จบแล้ว",
    openingRejected: "{0}: {1}",
    openingRejectedTitle: "ไม่ได้นำเข้าคลังหมากเปิด",
    openingRejectedNext: "ไม่ได้นำเข้าส่วนใดจาก “{0}” เลย แก้จุดนี้แล้วนำเข้าอีกครั้ง",
  },
});

/** 综合设置 > 对局与操作, where libraries are imported, as the menu and the dialog name them. */
export function librarySettingsPath(): string {
  return `${t("Menu.comprehensiveSettings").replace(/\s*[(（].*[)）]\s*$/, "")} > ${t("ConfigDialog2.modern.nav.play")}`;
}

/** The name a library is shown by. */
export function libraryName(library: OpeningLibraryView): string {
  return library.builtin ? product("openingBuiltinName") : library.name;
}

export function ruleName(rule: GomokuRule): string {
  return product(`rule${rule}`);
}

/** "Name (rule · count)". */
export function libraryOption(library: OpeningLibraryView): string {
  return product("openingOption", libraryName(library), ruleName(library.rule), library.count);
}

/** Whether a game on the open record can start from `library`: the record is a Gomoku record of
 *  the library's rule. */
export function libraryFits(library: OpeningLibraryView): boolean {
  const doc = state.view?.document;
  return doc?.game_type === "Gomoku" && doc.gomoku_rule === library.rule;
}

/** Where and why an import was rejected, as one line. */
export function problemText(problem: OpeningProblem): string {
  const f = problem.fault;
  const fault = (() => {
    switch (f.kind) {
      case "Unreadable": return product(problem.place.kind === "Line" ? "openingFaultUnreadableLine" : "openingFaultUnreadableFile");
      case "NoOpenings": return product("openingFaultNoOpenings");
      case "BoardSize": return product("openingFaultBoardSize", f.size);
      case "NoMoves": return product("openingFaultNoMoves");
      case "NotAlternating": return product("openingFaultNotAlternating");
      case "MixedRules": return product("openingFaultMixedRules");
      case "Point": return product("openingFaultPoint", f.text);
      case "Occupied": return product("openingFaultOccupied", f.text);
      case "Forbidden": return product("openingFaultForbidden", f.text, product(`gomokuKind${f.forbidden}`));
      case "Five": return product("openingFaultFive", f.text);
    }
  })();
  const place = problem.place;
  if (place.kind === "File") return fault;
  return product("openingRejected", place.kind === "Line" ? product("openingAtLine", place.line) : product("openingAtGame", place.game), fault);
}

/** An <option> per library; one that cannot start a game on the open record is greyed. */
function libraryOptions(select: HTMLSelectElement, text: (library: OpeningLibraryView) => string): void {
  for (const library of state.view?.settings.opening_libraries ?? []) {
    const option = document.createElement("option");
    option.value = library.id;
    option.textContent = text(library);
    option.disabled = !libraryFits(library);
    select.append(option);
  }
}

/** The library `id` when it can start a game on the open record, else none. */
function fitting(id: string | null): string | null {
  return state.view?.settings.opening_libraries.some((l) => l.id === id && libraryFits(l)) ? id : null;
}

/** 人机对弈 开局库 (a Gomoku record): 不用开局库 or a library, the saved one when it fits the
 *  record. It is not used, and greyed, while 当前局面续弈 is on. `value()` is the chosen id. */
export function gameLibraryRow(host: HTMLElement, saved: string | null, continuePlay: HTMLInputElement): { value: () => string | null } {
  const select = document.createElement("select");
  select.dataset.key = "game.openingLibrary";
  const none = document.createElement("option");
  none.value = "";
  none.textContent = product("openingNone");
  select.append(none);
  libraryOptions(select, libraryOption);
  select.value = fitting(saved) ?? "";
  const r = row(host, product("openingLibrary"), "", select);
  r.classList.add("opening-game-row");
  const sub = document.createElement("span");
  sub.className = "ds-row-sub";
  r.querySelector(".ds-row-text")!.append(sub);
  const update = () => {
    select.disabled = continuePlay.checked;
    sub.textContent = continuePlay.checked ? product("openingContinueSub") : product("openingGameSub", librarySettingsPath());
  };
  continuePlay.addEventListener("change", update);
  update();
  return { value: () => select.value || null };
}

/** The opening source a 加载开局 choice stands for. */
export type MatchOpening = { kind: "none" } | { kind: "library"; id: string } | { kind: "sgf" };

/** 引擎对局 加载开局 (a Gomoku record): 不用, each library (开局库：…) and SGF 文件…, with 随机 | 按顺序;
 *  `chooseSgf` (多选SGF) follows SGF 文件…, which also opens it when picked. The row's description
 *  says how the openings are used. */
export function matchOpeningRow(
  host: HTMLElement,
  current: { sgfStart: boolean; sgfRandom: boolean; library: string | null },
  chooseSgf: HTMLButtonElement,
  changed: () => void,
): {
  row: HTMLElement;
  select: HTMLSelectElement;
  value: () => MatchOpening;
  random: () => boolean;
  set: (opening: MatchOpening) => void;
} {
  const select = document.createElement("select");
  select.dataset.key = "match.opening";
  const option = (value: string, text: string) => {
    const o = document.createElement("option");
    o.value = value;
    o.textContent = text;
    select.append(o);
  };
  option("none", product("matchOpeningNone"));
  libraryOptions(select, (library) => product("matchOpeningLibrary", libraryOption(library)));
  option("sgf", product("matchOpeningSgf"));
  const library = fitting(current.library);
  select.value = current.sgfStart ? "sgf" : library ?? "none";
  const pick = segmented("match-opening-pick", [["random", product("matchOpeningRandom")], ["order", product("matchOpeningInOrder")]], current.sgfRandom ? "random" : "order");
  pick.el.dataset.key = "match.openingPick";
  const r = row(host, product("matchLoadOpening"), "", select, pick.el, chooseSgf);
  const sub = document.createElement("span");
  sub.className = "ds-row-sub";
  r.querySelector(".ds-row-text")!.append(sub);
  const value = (): MatchOpening =>
    select.value === "none" ? { kind: "none" } : select.value === "sgf" ? { kind: "sgf" } : { kind: "library", id: select.value };
  const update = () => {
    const v = value();
    chooseSgf.hidden = v.kind !== "sgf";
    pick.inputs.forEach((input) => (input.disabled = select.disabled || v.kind === "none"));
    sub.textContent = v.kind === "none" ? "" : v.kind === "sgf" ? product("matchOpeningSgfSub") : product(pick.value() === "random" ? "matchOpeningRandomSub" : "matchOpeningOrderSub");
    sub.hidden = !sub.textContent;
  };
  select.addEventListener("change", () => {
    update();
    changed();
    if (value().kind === "sgf") chooseSgf.click();
  });
  for (const input of pick.inputs) input.addEventListener("change", () => { update(); changed(); });
  update();
  return {
    row: r,
    select,
    value,
    random: () => pick.value() === "random",
    set: (opening) => {
      select.value = opening.kind === "library" ? opening.id : opening.kind;
      update();
    },
  };
}
