// 智子模型 as a list (远程算力's 一键启用): each weight's 适用范围 from the core's table of known
// weights, the 不适用 mark for a weight that is not for the open record, and the line under the
// list when such a weight is chosen. The core pauses the analysis on the same terms (智子模型不适用);
// a weight the table does not name is not checked. The Gomoku weights the service starts without
// listing them (the core's `UNLISTED_SERVICE_WEIGHTS`, measured against the real service) are
// offered besides its list; the core keeps them in the launch the same way (`Catalog::resolve_weight`).
import type { DocumentView, GomokuRule } from "../contract/generated.ts";
import { ZHIZI_UNLISTED_WEIGHTS, ZHIZI_WEIGHT_SCOPES } from "../contract/generated.ts";
import { product, registerProduct } from "../i18n/index.ts";

registerProduct({
  ZhCn: {
    zhiziScopeLines: "{0} 路 · {1}",
    zhiziScopeAnyRule: "各规则",
    zhiziScopeUnknown: "未知权重，不检查",
    zhiziNotApplicable: "不适用",
    zhiziNotApplicableTip: "不适用于当前棋谱（{0}）",
    zhiziNotApplicableNote: "「{0}」只适用于{1}，当前棋谱是{2}。用它时分析会暂停。",
    zhiziRecordGomoku: "五子棋 · {0} · {1} 路",
    zhiziRecordGo: "围棋 · {0} 路",
    zhiziUnlisted: "服务器列表未列出",
  },
  ZhTw: {
    zhiziScopeLines: "{0} 路 · {1}",
    zhiziScopeAnyRule: "各規則",
    zhiziScopeUnknown: "未知權重，不檢查",
    zhiziNotApplicable: "不適用",
    zhiziNotApplicableTip: "不適用於目前的棋譜（{0}）",
    zhiziNotApplicableNote: "「{0}」只適用於{1}，目前的棋譜是{2}。使用它時分析會暫停。",
    zhiziRecordGomoku: "五子棋 · {0} · {1} 路",
    zhiziRecordGo: "圍棋 · {0} 路",
    zhiziUnlisted: "伺服器清單未列出",
  },
  EnUs: {
    zhiziScopeLines: "{0} lines · {1}",
    zhiziScopeAnyRule: "any rule",
    zhiziScopeUnknown: "Unknown weight, not checked",
    zhiziNotApplicable: "Not applicable",
    zhiziNotApplicableTip: "Not for the current record ({0})",
    zhiziNotApplicableNote: "“{0}” is only for {1}; the current record is {2}. The analysis pauses while it is in use.",
    zhiziRecordGomoku: "Gomoku · {0} · {1} lines",
    zhiziRecordGo: "Go · {0} lines",
    zhiziUnlisted: "Not in the server's list",
  },
  JaJp: {
    zhiziScopeLines: "{0} 路・{1}",
    zhiziScopeAnyRule: "全ルール",
    zhiziScopeUnknown: "未知の重み（確認しません）",
    zhiziNotApplicable: "対象外",
    zhiziNotApplicableTip: "現在の棋譜（{0}）には使えません",
    zhiziNotApplicableNote: "「{0}」は{1}専用です。現在の棋譜は{2}です。使用中は解析が一時停止します。",
    zhiziRecordGomoku: "五目並べ・{0}・{1} 路",
    zhiziRecordGo: "囲碁・{0} 路",
    zhiziUnlisted: "サーバーの一覧にない",
  },
  KoKr: {
    zhiziScopeLines: "{0}줄 · {1}",
    zhiziScopeAnyRule: "모든 규칙",
    zhiziScopeUnknown: "알 수 없는 가중치(확인 안 함)",
    zhiziNotApplicable: "맞지 않음",
    zhiziNotApplicableTip: "현재 기보({0})에 맞지 않음",
    zhiziNotApplicableNote: "「{0}」은(는) {1} 전용이고 현재 기보는 {2}입니다. 사용하는 동안 분석이 일시 중지됩니다.",
    zhiziRecordGomoku: "오목 · {0} · {1}줄",
    zhiziRecordGo: "바둑 · {0}줄",
    zhiziUnlisted: "서버 목록에 없음",
  },
  ThTh: {
    zhiziScopeLines: "{0} เส้น · {1}",
    zhiziScopeAnyRule: "ทุกกฎ",
    zhiziScopeUnknown: "ไม่รู้จักน้ำหนักนี้ ไม่ตรวจสอบ",
    zhiziNotApplicable: "ใช้ไม่ได้",
    zhiziNotApplicableTip: "ใช้กับบันทึกปัจจุบันไม่ได้ ({0})",
    zhiziNotApplicableNote: "“{0}” ใช้ได้กับ {1} เท่านั้น บันทึกปัจจุบันเป็น{2} ระหว่างใช้จะหยุดวิเคราะห์ชั่วคราว",
    zhiziRecordGomoku: "โกะโมกุ · {0} · {1} เส้น",
    zhiziRecordGo: "โกะ · {0} เส้น",
    zhiziUnlisted: "ไม่อยู่ในรายการของเซิร์ฟเวอร์",
  },
});

type Scope = (typeof ZHIZI_WEIGHT_SCOPES)[number];

const RULE_KEYS: Record<GomokuRule, string> = { Freestyle: "ruleFreestyle", Standard: "ruleStandard", Renju: "ruleRenju", Caro: "ruleCaro" };

/** The scope of a weight the core knows by name. */
export function weightScope(name: string): Scope | undefined {
  const lower = name.trim().toLowerCase();
  return ZHIZI_WEIGHT_SCOPES.find((s) => s.name === lower);
}

/** The weight of the core's `UNLISTED_SERVICE_WEIGHTS` that `name` names, in its spelling there
 *  (the core's `unlisted_service_weight`). */
export function unlistedServiceWeight(name: string): string | undefined {
  const lower = name.trim().toLowerCase();
  return ZHIZI_UNLISTED_WEIGHTS.find((w) => w === lower);
}

/** The weights of `UNLISTED_SERVICE_WEIGHTS` that `listed` (the service's list) leaves out, in
 *  that order. */
export function unlistedWeights(listed: readonly { name: string }[]): string[] {
  const names = new Set(listed.map((w) => w.name.trim().toLowerCase()));
  return ZHIZI_UNLISTED_WEIGHTS.filter((w) => !names.has(w));
}

/** What a weight is for: 「15 路 · 有禁手」, 「16–20 路 · 各规则」, 「15–20 路 · Caro」, 围棋, or that it
 *  is not checked. */
export function scopeText(name: string): string {
  const s = weightScope(name);
  if (!s) return product("zhiziScopeUnknown");
  if (s.category === "Go") return product("gameGo");
  const rule = s.rule ? product(RULE_KEYS[s.rule]) : s.category === "Caro" ? product("ruleCaro") : product("zhiziScopeAnyRule");
  if (!s.lines) return rule;
  const [low, high] = s.lines;
  return product("zhiziScopeLines", low === high ? String(low) : `${low}–${high}`, rule);
}

export type RecordShape = Pick<DocumentView, "game_type" | "gomoku_rule" | "size">;

/** Whether a weight is for `record` (the core's `WeightScope::fits`); null for a weight it does
 *  not know, which is never in the way. */
export function weightFits(name: string, record: RecordShape): boolean | null {
  const s = weightScope(name);
  if (!s) return null;
  const category = record.game_type === "Go" ? "Go" : record.gomoku_rule === "Caro" ? "Caro" : "Gomoku";
  const { width, height } = record.size;
  return s.category === category
    && (s.rule === null || s.rule === record.gomoku_rule)
    && (s.lines === null || (width === height && width >= s.lines[0] && width <= s.lines[1]));
}

/** The open record as the list names it: 「五子棋 · 无禁手 · 17 路」, 「围棋 · 19 路」. */
export function recordText(record: RecordShape): string {
  const { width, height } = record.size;
  const lines = width === height ? String(width) : `${width}×${height}`;
  if (record.game_type === "Go") return product("zhiziRecordGo", lines);
  return product("zhiziRecordGomoku", product(RULE_KEYS[record.gomoku_rule]), lines);
}

/** One weight of the list: its name, the Java entry text and tooltip, and whether the service
 *  confirmed it. */
export interface WeightOption { name: string; label: string; title: string; confirmed: boolean }

/** The list in place of 智子模型's drop-down: one row per weight (its entry text, what it is for,
 *  不适用 when not for the open record) and, under it, the line saying that the chosen weight
 *  pauses the analysis. Arrow keys, Home and End move the choice as in a drop-down. */
export interface WeightList {
  /** The list and the line under it. */
  element: HTMLElement;
  /** The listbox (the label names it). */
  list: HTMLElement;
  value: string;
  disabled: boolean;
  options(): readonly WeightOption[];
  setOptions(options: WeightOption[], value: string): void;
  /** Marks and the line for `record`. */
  render(record: RecordShape): void;
  /** The rows and the line as shown, for automation. */
  report(): object;
}

export function weightList(onChange: () => void): WeightList {
  const element = document.createElement("div");
  element.className = "rc-weight-field";
  const list = document.createElement("div");
  list.className = "rc-weight-list";
  list.id = "rc-weight";
  list.dataset.key = "remote.weight";
  list.setAttribute("role", "listbox");
  const note = document.createElement("p");
  note.className = "rc-weight-note";
  note.dataset.key = "remote.weightNote";
  note.setAttribute("role", "status");
  note.hidden = true;
  element.append(list, note);
  let options: WeightOption[] = [];
  let rows: HTMLElement[] = [];
  let value = "";
  let disabled = false;
  let shownFor: RecordShape | null = null;

  const choose = (index: number) => {
    const option = options[index];
    if (!option || disabled || option.name === value) return;
    value = option.name;
    mark();
    onChange();
  };
  const mark = () => {
    rows.forEach((row, i) => {
      const selected = options[i].name === value;
      row.classList.toggle("selected", selected);
      row.setAttribute("aria-selected", String(selected));
      if (selected) {
        list.setAttribute("aria-activedescendant", row.id);
        row.scrollIntoView?.({ block: "nearest" });
      }
    });
    if (shownFor) render(shownFor);
  };
  list.addEventListener("keydown", (e) => {
    if (disabled || !options.length || e.altKey || e.ctrlKey || e.metaKey) return;
    const at = options.findIndex((o) => o.name === value);
    const to = e.key === "ArrowDown" ? Math.min(options.length - 1, at + 1)
      : e.key === "ArrowUp" ? Math.max(0, at - 1)
      : e.key === "Home" ? 0
      : e.key === "End" ? options.length - 1
      : null;
    if (to === null) return;
    e.preventDefault();
    choose(to);
  });

  function render(record: RecordShape) {
    shownFor = record;
    const current = recordText(record);
    options.forEach((option, i) => {
      const row = rows[i];
      const scope = row.querySelector<HTMLElement>(".rc-weight-scope")!;
      const text = scopeText(option.name);
      if (scope.textContent !== text) scope.textContent = text;
      const tag = row.querySelector<HTMLElement>(".setup-tag")!;
      tag.hidden = weightFits(option.name, record) !== false;
      const tip = product("zhiziNotApplicableTip", current);
      if (tag.title !== tip) tag.title = tip;
    });
    const chosen = options.find((o) => o.name === value);
    const away = !!chosen && weightFits(chosen.name, record) === false;
    note.hidden = !away;
    if (away) {
      const text = product("zhiziNotApplicableNote", chosen.name, scopeText(chosen.name), current);
      if (note.textContent !== text) note.textContent = text;
    }
  }

  return {
    element,
    list,
    get value() { return value; },
    set value(name: string) {
      if (name === value || !options.some((o) => o.name === name)) return;
      value = name;
      mark();
    },
    get disabled() { return disabled; },
    set disabled(off: boolean) {
      if (off === disabled) return;
      disabled = off;
      list.classList.toggle("disabled", off);
      list.setAttribute("aria-disabled", String(off));
      list.tabIndex = off ? -1 : 0;
    },
    options: () => options,
    setOptions(next, chosen) {
      options = next;
      value = next.some((o) => o.name === chosen) ? chosen : next[0]?.name ?? "";
      rows = next.map((option, i) => {
        const row = document.createElement("div");
        row.className = "rc-weight-item";
        row.id = `rc-weight-${i}`;
        row.dataset.weight = option.name;
        row.setAttribute("role", "option");
        // The entry text, and under it what the weight is for with 不适用 at the line's end: the
        // entry text keeps the row's whole width.
        const name = document.createElement("span");
        name.className = "rc-weight-name";
        name.textContent = option.label;
        name.title = option.title;
        const line = document.createElement("span");
        line.className = "rc-weight-line";
        const scope = document.createElement("span");
        scope.className = "rc-weight-scope";
        const tag = document.createElement("span");
        tag.className = "setup-tag missing";
        tag.textContent = product("zhiziNotApplicable");
        tag.hidden = true;
        line.append(scope, tag);
        row.append(name, line);
        row.addEventListener("click", () => { choose(i); list.focus(); });
        return row;
      });
      list.replaceChildren(...rows);
      list.tabIndex = disabled ? -1 : 0;
      mark();
    },
    render,
    report() {
      const box = (node: Element) => {
        const r = node.getBoundingClientRect();
        return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) };
      };
      const cut = (node: HTMLElement) => node.scrollWidth > node.clientWidth + 1;
      return {
        list: box(list),
        rows: rows.map((row, i) => {
          const name = row.querySelector<HTMLElement>(".rc-weight-name")!;
          const scope = row.querySelector<HTMLElement>(".rc-weight-scope")!;
          const tag = row.querySelector<HTMLElement>(".setup-tag")!;
          return {
            weight: options[i].name, selected: options[i].name === value, rect: box(row),
            name: name.textContent, nameCut: cut(name), scope: scope.textContent, scopeCut: cut(scope),
            notApplicable: tag.hidden ? null : { text: tag.textContent, title: tag.title, rect: box(tag) },
          };
        }),
        note: note.hidden ? null : { text: note.textContent, rect: box(note) },
      };
    },
  };
}
