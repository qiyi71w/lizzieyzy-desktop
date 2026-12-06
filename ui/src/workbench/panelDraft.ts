// 综合设置's panel rows (ConfigDialog2.java:6745-6767): 显示胜率曲线 / 显示分支面板 (引擎与分析),
// 显示评论面板 (对局与操作) and the 棋盘与显示 rows edit one draft that 保存设置 commits once; 取消
// discards it. One draft per opened dialog. A panel row is the current layout's (its definition),
// 总在最前 and 标题显示胜率 are window-wide.
import { state } from "../app";
import type { LayoutPanels, PanelSettings, WorkbenchView } from "../contract/generated";
import { switchRow } from "../engine/controls";
import type { PageSave } from "../engine/settingsSave";

type Flags<T> = { [K in keyof T]: T[K] extends boolean ? K : never }[keyof T];
export type PanelField = Flags<PanelSettings> | Flags<LayoutPanels>;

const LAYOUT_FLAGS: Record<Flags<LayoutPanels>, true> = {
  sub_board: true,
  winrate_graph: true,
  comment: true,
  variation_graph: true,
  list: true,
  captured: true,
  status: true,
  large_sub_board: true,
  large_winrate_graph: true,
  float_sub_board: true,
  hide_sub_board_from_large_winrate: true,
};
const layoutField = (field: PanelField): field is Flags<LayoutPanels> => field in LAYOUT_FLAGS;

function value(v: WorkbenchView, field: PanelField): boolean {
  return layoutField(field) ? v.settings.layouts.definition.panels[field] : v.settings.panels[field];
}

export class PanelDraft {
  private readonly rows = new Map<PanelField, HTMLInputElement>();

  /** A switch row tagged with its setting target; `disabled` greys it out like Java. */
  row(host: ParentNode, field: PanelField, target: string, title: string, sub: string, disabled = false): HTMLElement {
    const r = switchRow(host, title, sub, state.view ? value(state.view, field) : false);
    r.row.dataset.settingTarget = target;
    r.input.dataset.key = target;
    r.input.disabled = disabled;
    this.rows.set(field, r.input);
    return r.row;
  }

  /** Commits the edited rows over the current layout's panels and the window-wide settings; true
   *  unless a command failed. */
  async save(saving: PageSave): Promise<boolean> {
    const v = state.view;
    if (!v) return false;
    const panels: LayoutPanels = { ...v.settings.layouts.definition.panels };
    const settings: PanelSettings = { ...v.settings.panels };
    for (const [field, input] of this.rows) {
      if (layoutField(field)) panels[field] = input.checked;
      else settings[field] = input.checked;
    }
    const changed = [...this.rows.keys()].filter((field) => value(v, field) !== this.rows.get(field)!.checked);
    const inputs = (fields: PanelField[]) => fields.map((field) => this.rows.get(field)!);
    const layout = changed.filter(layoutField);
    const windowWide = changed.filter((f) => !layoutField(f));
    if (layout.length && (await saving.send({ type: "SetLayoutPanels", panels }, saving.edited(...inputs(layout)))) === "failed") return false;
    if (windowWide.length && (await saving.send({ type: "SetPanelSettings", settings }, saving.edited(...inputs(windowWide)))) === "failed") return false;
    return true;
  }
}

let current = new PanelDraft();

/** Starts the draft of a newly opened 综合设置 dialog. */
export function beginPanelDraft(): PanelDraft {
  current = new PanelDraft();
  return current;
}

/** The open dialog's draft (section pages add their rows to it while being built). */
export function panelDraft(): PanelDraft {
  return current;
}
