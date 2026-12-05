// 综合设置 > 对局与操作 > 开局库 (仅五子棋): the libraries (名称, 规则, 开局数, 来源), 导入… and 删除, the file
// formats, and the built-in library's copyright notice with 查看许可. Importing and deleting apply at
// once, outside the dialog's draft.
import { registerViewHandler, run, state } from "../app";
import { chooseOpeningLibrary, importOpeningLibrary, openingLibraryLicense } from "../contract/client";
import type { CommandResult, GomokuRule, OpeningLibraryView } from "../contract/generated";
import { ask, message, panel } from "../dialogs";
import { button, groupTitle, row } from "../engine/controls";
import { ruleChoices } from "../editing/gomoku";
import { errorText } from "../errorText";
import { product, registerProduct, t } from "../i18n";
import { registerSettingTargets } from "../engine/settingsTargets";
import { libraryName, problemText, ruleName } from "./library";
import "./openings.css";

registerProduct({
  ZhCn: {
    openingSettingsNote: "人机对弈和引擎对局可以从开局库取开局。导入和删除立即生效，不受「{0}」「{1}」影响。",
    openingColName: "名称",
    openingColRule: "规则",
    openingColCount: "开局数",
    openingColSource: "来源",
    openingSourceBuiltin: "内置",
    openingSourceImported: "导入 · {0}",
    openingImport: "导入…",
    openingDelete: "删除",
    openingFormats: "可导入 KataGomo 文本（每行一个开局：棋盘大小和 GTP 坐标的着法，跳过 I 列，# 后为注释）或 SGF（每局主线作一个开局）。",
    openingBuiltinRow: "内置开局库",
    openingCopyright: "取自 KataGomo 的 renju5_982.txt。Copyright 2019 David J Wu（\"lightvector\"）及其他作者，按其 MIT 式许可随附版权声明。",
    openingViewLicense: "查看许可",
    openingLicenseTitle: "KataGomo 许可",
    openingChooseTitle: "导入开局库",
    openingChooseFilter: "开局库 (*.txt, *.sgf)",
    openingRuleTitle: "开局库规则",
    openingRuleNote: "「{0}」没有写明五子棋规则。选择这个开局库的规则，导入时按它检查每个开局。",
    openingRuleImport: "导入",
    openingImported: "已导入「{0}」：{1} 个开局。",
    openingDeleted: "已删除「{0}」。",
    openingDeleteTitle: "删除开局库",
    openingDeleteAsk: "删除开局库「{0}」？原文件不受影响，需要时可以再导入。",
  },
  ZhTw: {
    openingSettingsNote: "人機對弈和引擎對局可以從開局庫取開局。匯入和刪除立即生效，不受「{0}」「{1}」影響。",
    openingColName: "名稱",
    openingColRule: "規則",
    openingColCount: "開局數",
    openingColSource: "來源",
    openingSourceBuiltin: "內建",
    openingSourceImported: "匯入 · {0}",
    openingImport: "匯入…",
    openingDelete: "刪除",
    openingFormats: "可匯入 KataGomo 文字（每行一個開局：棋盤大小和 GTP 座標的著法，跳過 I 列，# 後為註解）或 SGF（每局主線作一個開局）。",
    openingBuiltinRow: "內建開局庫",
    openingCopyright: "取自 KataGomo 的 renju5_982.txt。Copyright 2019 David J Wu（\"lightvector\"）及其他作者，依其 MIT 式授權隨附版權聲明。",
    openingViewLicense: "檢視授權",
    openingLicenseTitle: "KataGomo 授權",
    openingChooseTitle: "匯入開局庫",
    openingChooseFilter: "開局庫 (*.txt, *.sgf)",
    openingRuleTitle: "開局庫規則",
    openingRuleNote: "「{0}」沒有寫明五子棋規則。選擇這個開局庫的規則，匯入時依它檢查每個開局。",
    openingRuleImport: "匯入",
    openingImported: "已匯入「{0}」：{1} 個開局。",
    openingDeleted: "已刪除「{0}」。",
    openingDeleteTitle: "刪除開局庫",
    openingDeleteAsk: "刪除開局庫「{0}」？原檔案不受影響，需要時可以再匯入。",
  },
  EnUs: {
    openingSettingsNote: "Games against the engine and engine games can start from an opening library. Importing and deleting apply at once, whatever you do with “{0}” or “{1}”.",
    openingColName: "Name",
    openingColRule: "Rule",
    openingColCount: "Openings",
    openingColSource: "Source",
    openingSourceBuiltin: "Built-in",
    openingSourceImported: "Imported · {0}",
    openingImport: "Import…",
    openingDelete: "Delete",
    openingFormats: "Import KataGomo text (one opening per line: the board size, then the moves in GTP coordinates, column I skipped, # starting a comment) or SGF (each game's main line is an opening).",
    openingBuiltinRow: "Built-in opening library",
    openingCopyright: "From KataGomo's renju5_982.txt. Copyright 2019 David J Wu (\"lightvector\") and/or other authors; the copyright notice is included under its MIT-style license.",
    openingViewLicense: "View license",
    openingLicenseTitle: "KataGomo license",
    openingChooseTitle: "Import opening library",
    openingChooseFilter: "Opening libraries (*.txt, *.sgf)",
    openingRuleTitle: "Opening library rule",
    openingRuleNote: "“{0}” doesn't name a Gomoku rule. Choose the library's rule; every opening is checked under it as it is imported.",
    openingRuleImport: "Import",
    openingImported: "Imported “{0}”: {1} openings.",
    openingDeleted: "Deleted “{0}”.",
    openingDeleteTitle: "Delete opening library",
    openingDeleteAsk: "Delete the opening library “{0}”? The file itself stays; you can import it again later.",
  },
  JaJp: {
    openingSettingsNote: "対人対局とエンジン対局は開局ライブラリから開局できます。読み込みと削除はすぐに反映され、「{0}」「{1}」の影響を受けません。",
    openingColName: "名前",
    openingColRule: "ルール",
    openingColCount: "開局数",
    openingColSource: "出典",
    openingSourceBuiltin: "内蔵",
    openingSourceImported: "読み込み · {0}",
    openingImport: "読み込む…",
    openingDelete: "削除",
    openingFormats: "KataGomo のテキスト（1 行に 1 開局：盤のサイズと GTP 座標の着手、I 列は飛ばす、# 以降はコメント）または SGF（各対局の本譜が 1 開局）を読み込めます。",
    openingBuiltinRow: "内蔵の開局ライブラリ",
    openingCopyright: "KataGomo の renju5_982.txt より。Copyright 2019 David J Wu（\"lightvector\"）ほか。MIT 形式のライセンスに従い著作権表示を同梱しています。",
    openingViewLicense: "ライセンスを表示",
    openingLicenseTitle: "KataGomo のライセンス",
    openingChooseTitle: "開局ライブラリを読み込む",
    openingChooseFilter: "開局ライブラリ (*.txt, *.sgf)",
    openingRuleTitle: "開局ライブラリのルール",
    openingRuleNote: "「{0}」には五目並べのルールが書かれていません。このライブラリのルールを選んでください。読み込むときに各開局をこのルールで確認します。",
    openingRuleImport: "読み込む",
    openingImported: "「{0}」を読み込みました：開局 {1} 個。",
    openingDeleted: "「{0}」を削除しました。",
    openingDeleteTitle: "開局ライブラリを削除",
    openingDeleteAsk: "開局ライブラリ「{0}」を削除しますか？元のファイルは残り、あとで読み込み直せます。",
  },
  KoKr: {
    openingSettingsNote: "사람과의 대국과 엔진 대국은 오프닝 라이브러리에서 시작할 수 있습니다. 가져오기와 삭제는 바로 적용되며 “{0}”, “{1}”의 영향을 받지 않습니다.",
    openingColName: "이름",
    openingColRule: "규칙",
    openingColCount: "오프닝 수",
    openingColSource: "출처",
    openingSourceBuiltin: "내장",
    openingSourceImported: "가져옴 · {0}",
    openingImport: "가져오기…",
    openingDelete: "삭제",
    openingFormats: "KataGomo 텍스트(한 줄에 오프닝 하나: 판 크기와 GTP 좌표의 착수, I열은 건너뜀, # 뒤는 주석) 또는 SGF(대국마다 본선이 오프닝 하나)를 가져올 수 있습니다.",
    openingBuiltinRow: "내장 오프닝 라이브러리",
    openingCopyright: "KataGomo의 renju5_982.txt에서 가져왔습니다. Copyright 2019 David J Wu(\"lightvector\") 및 기타 저자. MIT 방식 라이선스에 따라 저작권 고지를 함께 제공합니다.",
    openingViewLicense: "라이선스 보기",
    openingLicenseTitle: "KataGomo 라이선스",
    openingChooseTitle: "오프닝 라이브러리 가져오기",
    openingChooseFilter: "오프닝 라이브러리 (*.txt, *.sgf)",
    openingRuleTitle: "오프닝 라이브러리 규칙",
    openingRuleNote: "“{0}”에는 오목 규칙이 적혀 있지 않습니다. 이 라이브러리의 규칙을 고르세요. 가져올 때 모든 오프닝을 이 규칙으로 검사합니다.",
    openingRuleImport: "가져오기",
    openingImported: "“{0}”을(를) 가져왔습니다: 오프닝 {1}개.",
    openingDeleted: "“{0}”을(를) 삭제했습니다.",
    openingDeleteTitle: "오프닝 라이브러리 삭제",
    openingDeleteAsk: "오프닝 라이브러리 “{0}”을(를) 삭제할까요? 원본 파일은 그대로 남으며 나중에 다시 가져올 수 있습니다.",
  },
  ThTh: {
    openingSettingsNote: "เกมกับเอนจินและเกมระหว่างเอนจินเริ่มจากคลังหมากเปิดได้ การนำเข้าและการลบมีผลทันที ไม่ขึ้นกับ “{0}” หรือ “{1}”",
    openingColName: "ชื่อ",
    openingColRule: "กติกา",
    openingColCount: "หมากเปิด",
    openingColSource: "ที่มา",
    openingSourceBuiltin: "ในตัว",
    openingSourceImported: "นำเข้า · {0}",
    openingImport: "นำเข้า…",
    openingDelete: "ลบ",
    openingFormats: "นำเข้าข้อความของ KataGomo (บรรทัดละหนึ่งหมากเปิด: ขนาดกระดานตามด้วยตาเดินในพิกัด GTP ข้ามคอลัมน์ I หลัง # เป็นหมายเหตุ) หรือ SGF (สายหลักของแต่ละเกมเป็นหนึ่งหมากเปิด) ได้",
    openingBuiltinRow: "คลังหมากเปิดในตัว",
    openingCopyright: "นำมาจาก renju5_982.txt ของ KataGomo Copyright 2019 David J Wu (\"lightvector\") และผู้เขียนอื่น แนบประกาศลิขสิทธิ์ตามสัญญาอนุญาตแบบ MIT",
    openingViewLicense: "ดูสัญญาอนุญาต",
    openingLicenseTitle: "สัญญาอนุญาตของ KataGomo",
    openingChooseTitle: "นำเข้าคลังหมากเปิด",
    openingChooseFilter: "คลังหมากเปิด (*.txt, *.sgf)",
    openingRuleTitle: "กติกาของคลังหมากเปิด",
    openingRuleNote: "“{0}” ไม่ได้ระบุกติกาโกะโมกุ เลือกกติกาของคลังนี้ ระบบจะตรวจทุกหมากเปิดตามกติกานี้ขณะนำเข้า",
    openingRuleImport: "นำเข้า",
    openingImported: "นำเข้า “{0}” แล้ว: {1} หมากเปิด",
    openingDeleted: "ลบ “{0}” แล้ว",
    openingDeleteTitle: "ลบคลังหมากเปิด",
    openingDeleteAsk: "ลบคลังหมากเปิด “{0}” หรือไม่ ไฟล์ต้นฉบับยังอยู่ นำเข้าใหม่ได้ภายหลัง",
  },
});

/** The group's function search entry (综合设置 > 对局与操作 > 开局库), named as the search names it. */
const TARGET = "config.play.opening-library";
registerSettingTargets("play", [TARGET]);

/** The file name at the end of `path` (either separator). */
function fileName(path: string): string {
  return path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1);
}

/** Adds the 开局库 group to the 对局与操作 page. `closed` stops following the views. */
export function buildOpeningLibrarySettings(host: HTMLElement): { closed: () => void } {
  const title = groupTitle(host, t("ConfigDialog2.modern.play.openingLibrary"), product("openingSettingsNote", t("SetKataRules.btnApply"), t("SetKataRules.btnCancel")));
  title.dataset.settingTarget = TARGET;
  const group = document.createElement("div");
  group.className = "opening-libraries";
  host.append(group);

  const wrap = document.createElement("div");
  wrap.className = "opening-table-wrap";
  const table = document.createElement("table");
  table.className = "opening-table";
  table.dataset.key = "settings.openingLibraries";
  table.tabIndex = 0;
  table.setAttribute("aria-label", product("openingLibrary"));
  const head = table.createTHead().insertRow();
  for (const key of ["openingColName", "openingColRule", "openingColCount", "openingColSource"]) {
    const th = document.createElement("th");
    th.textContent = product(key);
    head.append(th);
  }
  const body = table.createTBody();
  wrap.append(table);

  const importButton = button(product("openingImport"), () => void importLibrary());
  importButton.dataset.key = "settings.openingImport";
  const deleteButton = button(product("openingDelete"), () => void deleteLibrary());
  deleteButton.classList.add("danger");
  deleteButton.dataset.key = "settings.openingDelete";
  const actions = document.createElement("div");
  actions.className = "opening-actions";
  const formats = document.createElement("p");
  formats.className = "opening-formats";
  formats.textContent = product("openingFormats");
  const status = document.createElement("p");
  status.className = "opening-status";
  status.setAttribute("role", "status");
  status.dataset.key = "settings.openingStatus";
  actions.append(importButton, deleteButton, formats);
  group.append(wrap, actions, status);
  const license = button(product("openingViewLicense"), () => void showLicense());
  license.dataset.key = "settings.openingLicense";
  row(group, product("openingBuiltinRow"), product("openingCopyright"), license);

  let selected = "";
  let shown: OpeningLibraryView[] | null = null;
  /** An import went through: the library its view adds is selected and reported. */
  let imported = false;
  const current = () => state.view?.settings.opening_libraries ?? [];
  const select = (id: string) => {
    selected = id;
    for (const tr of body.rows) {
      const on = tr.dataset.id === id;
      tr.classList.toggle("selected", on);
      tr.setAttribute("aria-selected", String(on));
    }
    const library = current().find((l) => l.id === id);
    deleteButton.disabled = !library || library.builtin;
    deleteButton.title = library?.builtin ? product("openingLibraryBuiltin") : "";
  };
  const render = () => {
    const libraries = current();
    // Every view holds a new list; a library never changes once listed, so its ids tell.
    if (shown && libraries.length === shown.length && libraries.every((l, k) => l.id === shown![k].id)) return;
    const added = imported ? libraries.find((l) => !shown?.some((s) => s.id === l.id)) : undefined;
    shown = libraries;
    body.replaceChildren();
    for (const library of libraries) {
      const tr = body.insertRow();
      tr.dataset.id = library.id;
      const source = library.builtin ? product("openingSourceBuiltin") : product("openingSourceImported", library.file ?? library.name);
      for (const text of [libraryName(library), ruleName(library.rule), String(library.count), source]) {
        const td = tr.insertCell();
        td.textContent = text;
        td.title = text;
      }
      tr.onclick = () => select(library.id);
    }
    if (added) {
      imported = false;
      selected = added.id;
      status.textContent = product("openingImported", libraryName(added), added.count);
    }
    select(libraries.some((l) => l.id === selected) ? selected : libraries[0]?.id ?? "");
  };
  table.onkeydown = (e) => {
    const ids = current().map((l) => l.id);
    const at = ids.indexOf(selected);
    const next = e.key === "ArrowDown" ? at + 1 : e.key === "ArrowUp" ? at - 1 : e.key === "Home" ? 0 : e.key === "End" ? ids.length - 1 : null;
    if (next === null) return;
    e.preventDefault();
    if (ids[next] !== undefined) select(ids[next]);
  };

  /** 导入…: the chooser, then the import; a file that names no rule asks for one first. */
  async function importLibrary(): Promise<void> {
    const path = await chooseOpeningLibrary(product("openingChooseTitle"), product("openingChooseFilter"));
    if (!path) return;
    const name = fileName(path);
    try {
      let result: CommandResult = await importOpeningLibrary(path, null);
      if (result.type === "OpeningLibraryNeedsRule") {
        const rule = await askRule(name);
        if (!rule) return;
        result = await importOpeningLibrary(path, rule);
      }
      if (result.type === "OpeningLibraryRejected") {
        status.textContent = "";
        const text = `${problemText(result.problem)}\n${product("openingRejectedNext", name)}`;
        await message(product("openingRejectedTitle"), text, "warning");
        return;
      }
      if (result.type === "Done") {
        imported = true;
        render();
      }
    } catch (e) {
      await message(t("Message.title"), errorText(e), "error");
    }
  }

  /** 删除 the selected imported library, once confirmed. */
  async function deleteLibrary(): Promise<void> {
    const library = current().find((l) => l.id === selected);
    if (!library || library.builtin) return;
    const text = document.createElement("p");
    text.textContent = product("openingDeleteAsk", libraryName(library));
    if (!(await ask(product("openingDeleteTitle"), text, product("openingDelete"), product("cancel")))) return;
    const result = await run({ type: "OpeningLibrary", op: { type: "Delete", id: library.id } });
    if (result?.type === "Done") status.textContent = product("openingDeleted", libraryName(library));
  }

  render();
  const stop = registerViewHandler(() => render());
  return { closed: stop };
}

/** The rule for a file that names none: the four 五子棋规则, the open record's chosen at first. */
async function askRule(name: string): Promise<GomokuRule | null> {
  const doc = state.view?.document;
  const body = document.createElement("div");
  body.className = "opening-rule";
  const note = document.createElement("p");
  note.textContent = product("openingRuleNote", name);
  body.append(note);
  const rules = ruleChoices(body, doc?.game_type === "Gomoku" ? doc.gomoku_rule : "Renju", "settings.openingRule", product("openingRuleTitle"));
  return (await ask(product("openingRuleTitle"), body, product("openingRuleImport"), product("cancel"))) ? rules.value() : null;
}

/** 查看许可: KataGomo's licence text in a read-only box. Its lines are wrapped for a wide
 *  terminal, so each paragraph is joined and wrapped to the box. */
async function showLicense(): Promise<void> {
  const text = document.createElement("pre");
  text.className = "opening-license";
  text.dataset.key = "settings.openingLicenseText";
  text.tabIndex = 0;
  const license = (await openingLibraryLicense()).replace(/\r\n/g, "\n");
  text.textContent = license.split(/\n\s*\n/).map((p) => p.trim().replace(/\s*\n\s*/g, " ")).join("\n\n");
  await panel(product("openingLicenseTitle"), text);
}
