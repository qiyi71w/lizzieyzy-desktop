// 编辑棋局信息 (GameInfoDialog.java) and 设置棋盘大小 (SetBoardSize.java), which also makes a new
// record of the other game type (文件 > 新建 > 其他棋盘大小…). Both send Edit commands and close; the
// record itself changes only in Rust.
import { state } from "../app";
import type { EditCommand, EditTarget, GameType } from "../contract/generated";
import { icon } from "../design/icons";
import { stepper } from "../design/stepper";
import { formPanel } from "../dialogs";
import { button, footer, groupTitle, primaryButton, row, segmented } from "../engine/controls";
import { product, t } from "../i18n";
import { javaDouble } from "../workbench/paint";
import { gomokuRecord, ruleChoices } from "./gomoku";
import { GOMOKU_SIZE, gomokuSizeOk } from "./newRecord";
import { edit } from "./state";
import "./chrome.css";

/** java.math.BigDecimal(String) syntax, used by KomiDocument to accept an insertion. */
const BIG_DECIMAL = /^[+-]?(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?$/;

/** KomiDocument(true).insertString (KomiDocument.java:16-40): the result must still be a number
 *  (a lone "-" is allowed while typing); after an existing decimal point only one digit may follow
 *  and it must be 5. Removal is never filtered. */
function komiFilter(field: HTMLInputElement): void {
  field.addEventListener("beforeinput", (e) => {
    if (!e.inputType.startsWith("insert")) return;
    const inserted = e.data ?? e.dataTransfer?.getData("text/plain") ?? "";
    const start = field.selectionStart ?? field.value.length;
    const end = field.selectionEnd ?? start;
    const old = field.value.slice(0, start) + field.value.slice(end);
    const next = old.slice(0, start) + inserted + old.slice(start);
    let accept = next.trim() === "-" || BIG_DECIMAL.test(next);
    const decimal = old.lastIndexOf(".");
    if (accept && decimal > -1 && decimal < start) {
      if (next.length - (decimal + 1) > 1) accept = false;
      else accept = /^[+-]?\d+$/.test(inserted) && Number.parseInt(inserted, 10) === 5;
    }
    if (!accept) e.preventDefault();
  });
}

/** Double.parseDouble: surrounding blanks allowed; anything else that is not a number fails. */
function parseDouble(text: string): number | null {
  const s = text.trim();
  if (!BIG_DECIMAL.test(s)) return null;
  const n = Number(s);
  return Number.isFinite(n) ? n : null;
}

/** LizzieFrame.editGameInfo (LizzieFrame.java:3866-3879) → GameInfoDialog: one group of rows,
 *  黑 / 白 beside their stones, 贴目 / 让子, each field at its row's end, and 确定. Names and komi
 *  are editable, the handicap is read-only. Apply sends names and komi (GameInfoDialog.apply
 *  259-306) for the record the dialog was opened on: with another record open by then nothing
 *  changes. A komi that does not parse leaves the dialog open, as Java's NumberFormatException
 *  does, with the field marked invalid and "无效的数字" under 贴目 until the field is edited.
 *  A Gomoku record has neither komi nor handicap: its dialog is the two names, and 确定 sends
 *  the names alone. */
export function openGameInfo(): void {
  const view = state.view;
  if (!view) return;
  const record = view.document.id;
  const info = view.document.info;
  const body = document.createElement("div");
  body.className = "modal-body game-info";
  const field = (id: string, text: string, value: string, name: Node | string = text) => {
    const control = document.createElement("input");
    control.type = "text";
    control.value = value;
    control.id = `gameInfo-${id}`;
    control.setAttribute("aria-label", text);
    row(body, name, "", control);
    return control;
  };
  // The players' names beside their stones.
  const player = (stone: "stone-black" | "stone-white", text: string) => {
    const name = document.createDocumentFragment();
    name.append(icon(stone), text);
    return name;
  };
  const black = field("black", t("GameInfoDialog.black"), info.black, player("stone-black", t("GameInfoDialog.black")));
  const white = field("white", t("GameInfoDialog.white"), info.white, player("stone-white", t("GameInfoDialog.white")));
  // 确定's komi: the field's number, undefined while it is no number (the field then says so),
  // null for a Gomoku record, which has no 贴目 / 让子 rows.
  let readKomi: () => number | null | undefined = () => null;
  if (!gomokuRecord()) {
    const komi = field("komi", t("GameInfoDialog.komi"), javaDouble(info.komi));
    komi.inputMode = "decimal";
    komiFilter(komi);
    const komiError = document.createElement("span");
    komiError.className = "ds-row-sub game-info-error";
    komiError.id = "gameInfo-komi-error";
    komiError.hidden = true;
    komi.closest(".ds-row")!.firstElementChild!.append(komiError);
    komi.addEventListener("input", () => {
      komi.classList.remove("invalid");
      komi.removeAttribute("aria-invalid");
      komi.removeAttribute("aria-describedby");
      komiError.hidden = true;
    });
    // FORMAT_HANDICAP: DecimalFormat("0") limited to one integer digit.
    const handicap = field("handicap", t("GameInfoDialog.handicap"), String(Math.trunc(info.handicap) % 10));
    handicap.inputMode = "numeric";
    handicap.readOnly = true;
    readKomi = () => {
      const value = parseDouble(komi.value);
      if (value !== null) return value;
      komi.classList.add("invalid");
      komi.setAttribute("aria-invalid", "true");
      komi.setAttribute("aria-describedby", komiError.id);
      komiError.textContent = t("LizzieChangeMove.txtMoveNumber.error");
      komiError.hidden = false;
      komi.focus();
      return undefined;
    };
  }
  const dialog = formPanel(t("GameInfoDialog.title"), body);
  const ok = primaryButton(t("GameInfoDialog.okButton"), async () => {
    const komi = readKomi();
    if (komi === undefined) return;
    await dialog.close();
    await edit({ op: "SetGameInfo", black: black.value, white: white.value, komi }, record);
  });
  const cancel = button(product("cancel"), () => void dialog.close());
  cancel.dataset.key = "gameInfo.cancel";
  footer(body, { primary: ok, cancel });
}

const STANDARD = [19, 15, 13, 9];

/** SetBoardSize.txtFieldValue: blank or too long reads as 0; otherwise Integer.parseInt. */
function sizeValue(text: string): number | null {
  const s = text.trim();
  if (s === "" || s.length >= String(2 ** 31 - 1).length) return 0;
  return /^[+-]?\d+$/.test(s) ? Number.parseInt(s, 10) : null;
}

/** 设置棋盘大小 replaces the record `record` it was opened on without asking
 *  (SetBoardSize.applyChange); a new record of a game type does too, its 确定 being the answer to
 *  the question NewRecord asks, sent for the record asked about (the one a 死活分析 session the
 *  request ended gave back). */
async function replaceRecord(op: (confirmed: EditTarget | null) => EditCommand, record: number): Promise<void> {
  const r = await edit(op(null), record);
  if (r?.type === "NeedsEditConfirmation") await edit(op(r.target), r.target.document);
}

/** 设置棋盘大小 (SetBoardSize.java), also 文件 > 新建 > 其他棋盘大小…: 棋类 first (围棋 / 五子棋,
 *  the open record's preselected), then that game type's rows.
 *  - 围棋: 19x19 / 15x15 / 13x13 / 9x9 / 其他 as one segmented control, then 其他's width x height
 *    fields on one line, shown only for 其他 (Java disables them; a preset has no use for them).
 *    The current size is preselected; a non-standard current size fills the 其他 fields, otherwise
 *    they show the saved other size. 确定 (the default button) checks 其他 (checkMove: both at
 *    least 2, else both fields turn red with "无效的数字") and sends the size (applyChange
 *    255-265); on a Gomoku record it makes a new Go record of that size instead.
 *  - 五子棋: the four 五子棋规则 with their explanations (the record's preselected) and the size,
 *    15–20 lines (the record's, else 15); another size turns the field red with the reason under
 *    it. 确定 makes a new Gomoku record of that rule and size. */
export function openBoardSize(): void {
  const view = state.view;
  if (!view) return;
  const record = view.document.id;
  const { width: w, height: h } = view.document.size;
  const gameNow = view.document.game_type;
  const current = w === h && STANDARD.includes(w) ? w : null;
  const body = document.createElement("div");
  body.className = "modal-body board-size";
  const game = segmented<GameType>("boardGame", [["Go", product("gameGo")], ["Gomoku", product("gameGomoku")]], gameNow);
  for (const radio of game.inputs) radio.closest("label")!.dataset.key = `boardSize.game.${radio.value}`;
  row(body, product("gameType"), "", game.el);
  const presets = document.createElement("div");
  presets.className = "ds-row board-size-presets";
  const seg = document.createElement("span");
  seg.className = "ds-seg";
  seg.setAttribute("role", "radiogroup");
  seg.setAttribute("aria-label", t("SetBoardSize.title"));
  presets.append(seg);
  body.append(presets);
  const radios: HTMLInputElement[] = [];
  const radio = (text: string, checked: boolean) => {
    const label = document.createElement("label");
    const control = document.createElement("input");
    control.type = "radio";
    control.name = "boardSize";
    control.checked = checked;
    control.tabIndex = -1;
    label.append(control, text);
    seg.append(label);
    radios.push(control);
    return control;
  };
  const sizes: [number, string][] = [[19, t("SetBoardSize.rdo19")], [15, t("SetBoardSize.rdo15")], [13, t("SetBoardSize.rdo13")], [9, t("SetBoardSize.rdo9")]];
  const choices = sizes.map(([n, text]) => [n, radio(text, current === n)] as const);
  const other = radio(t("SetBoardSize.rdoOther"), current === null);
  const field = (value: number, name: string) => {
    const control = document.createElement("input");
    control.type = "text";
    control.inputMode = "numeric";
    control.value = String(value);
    control.setAttribute("aria-label", name);
    return control;
  };
  // 其他's two fields share a row: each is named after its side (宽 / 高).
  const width = field(current === null ? w : view.settings.edit.otherSizeWidth, t("MoreEngines.lblWidth"));
  const height = field(current === null ? h : view.settings.edit.otherSizeHeight, t("MoreEngines.lblHeight"));
  const otherRow = row(body, t("SetBoardSize.rdoOther"), "", width, "x", height);
  otherRow.classList.add("board-size-other");
  // 五子棋's rows: the rules, then the size.
  const rulesTitle = groupTitle(body, product("gomokuRule"));
  const rules = ruleChoices(body, view.document.gomoku_rule, "boardSize.rule", product("gomokuRule"));
  const lines = field(w === h && gomokuSizeOk(w) ? w : GOMOKU_SIZE.min, product("boardLines"));
  lines.min = String(GOMOKU_SIZE.min);
  lines.max = String(GOMOKU_SIZE.max);
  lines.dataset.key = "boardSize.lines";
  const linesRow = row(body, product("boardLines"), product("boardLinesSub"), stepper(lines), product("linesUnit"));
  linesRow.classList.add("board-size-lines");
  const linesError = document.createElement("span");
  linesError.className = "ds-row-sub game-info-error";
  linesError.id = "boardSize-lines-error";
  linesError.textContent = product("gomokuSizeError");
  linesError.hidden = true;
  linesRow.querySelector(".ds-row-text")!.append(linesError);
  lines.addEventListener("input", () => {
    lines.classList.remove("invalid");
    linesError.hidden = true;
    lines.removeAttribute("aria-invalid");
  });
  const sync = () => {
    const go = game.value() === "Go";
    presets.hidden = !go;
    otherRow.hidden = !go || !other.checked;
    for (const el of [rulesTitle, rules.list, linesRow]) el.hidden = go;
  };
  radios.forEach((r) => (r.onchange = sync));
  game.inputs.forEach((r) => (r.onchange = sync));
  // Choosing 其他 puts the focus on its first field, ready for the size.
  other.addEventListener("change", () => {
    if (other.checked) width.focus();
  });
  sync();
  const dialog = formPanel(t("SetBoardSize.title"), body);
  const ok = primaryButton(t("SetBoardSize.okButton"), () => void apply());
  ok.tabIndex = -1;
  const cancel = button(product("cancel"), () => void dialog.close());
  cancel.dataset.key = "boardSize.cancel";
  footer(body, { primary: ok, cancel });
  const apply = async () => {
    if (game.value() === "Gomoku") {
      const n = sizeValue(lines.value);
      if (n === null || !gomokuSizeOk(n)) {
        lines.classList.add("invalid");
        lines.setAttribute("aria-invalid", "true");
        lines.setAttribute("aria-describedby", linesError.id);
        linesError.hidden = false;
        lines.focus();
        return;
      }
      const rule = rules.value();
      await dialog.close();
      await replaceRecord((confirmed) => ({ op: "NewRecord", game_type: "Gomoku", gomoku_rule: rule, size: { width: n, height: n }, confirmed }), record);
      return;
    }
    let size: [number, number];
    if (other.checked) {
      const x = sizeValue(width.value);
      const y = sizeValue(height.value);
      if (x === null || y === null || x < 2 || y < 2) {
        for (const f of [width, height]) {
          f.classList.add("invalid");
          f.title = t("LizzieChangeMove.txtMoveNumber.error");
        }
        return;
      }
      size = [x, y];
    } else {
      const n = choices.find(([, r]) => r.checked)![0];
      size = [n, n];
    }
    await dialog.close();
    if (gameNow === "Go") await edit({ op: "SetBoardSize", width: size[0], height: size[1] }, record);
    else await replaceRecord((confirmed) => ({ op: "NewRecord", game_type: "Go", gomoku_rule: "Freestyle", size: { width: size[0], height: size[1] }, confirmed }), record);
  };
  // getRootPane().setDefaultButton(okButton): Enter anywhere in the dialog but on 取消 applies.
  body.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && e.target !== cancel) {
      e.preventDefault();
      void apply();
    }
  });
}
