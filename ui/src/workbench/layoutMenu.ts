// 窗口 > 布局's actions after the list of layouts (GLOSSARY.md 布局, ADR 0002): 恢复<布局名>的初始设置
// for the current built-in layout once changed, 另存为新布局… and 布局设置… on the current layout. The
// edit bar's 另存为新布局… (editLayout.ts) asks for the name the same way. Each one's result is a
// timed notice of one sentence. The layouts themselves are the core's (RestoreBuiltInLayout,
// SaveLayoutAs); this module holds the name being asked for, nothing else.
import { run, state } from "../app";
import { COMMANDS, type CommandEntry, type Reason } from "../commands";
import type { Format, LayoutDefinition } from "../contract/generated";
import { formPanel, timedMessage } from "../dialogs";
import { button, footer, input, primaryButton, row } from "../engine/controls";
import { product, registerProduct, t } from "../i18n";
import { formatName, openLayoutSettings } from "./layoutSettings";

registerProduct({
  ZhCn: {
    lmRestoreNamed: "恢复{0}的初始设置",
    lmRestoreCustom: "自定义布局没有初始设置。",
    lmRestoreUnchanged: "当前布局没有改动过。",
    lmRestored: "{0}已恢复初始设置。",
    lmSaveAsTitle: "另存为新布局",
    lmSaveAsMenuNote: "新布局带有当前布局的全部设置，保存后工作台切换到新布局。",
    lmSaveAsEditNote: "新布局带有当前布局的设置和正在编辑的排列。保存后你仍在当前布局里继续编辑。",
    lmSave: "保存",
    lmSavedSwitched: "已另存为新布局「{0}」，工作台已切换过去。",
    lmSavedKept: "已另存为新布局「{0}」。你仍在编辑当前布局。",
  },
  ZhTw: {
    lmRestoreNamed: "恢復{0}的初始設定",
    lmRestoreCustom: "自訂佈局沒有初始設定。",
    lmRestoreUnchanged: "目前佈局沒有變更過。",
    lmRestored: "{0}已恢復初始設定。",
    lmSaveAsTitle: "另存為新佈局",
    lmSaveAsMenuNote: "新佈局帶有目前佈局的全部設定，儲存後工作台切換到新佈局。",
    lmSaveAsEditNote: "新佈局帶有目前佈局的設定和正在編輯的排列。儲存後你仍在目前佈局裡繼續編輯。",
    lmSave: "儲存",
    lmSavedSwitched: "已另存為新佈局「{0}」，工作台已切換過去。",
    lmSavedKept: "已另存為新佈局「{0}」。你仍在編輯目前佈局。",
  },
  EnUs: {
    lmRestoreNamed: "Restore initial settings of {0}",
    lmRestoreCustom: "Custom layouts have no initial settings.",
    lmRestoreUnchanged: "The current layout has not been changed.",
    lmRestored: "{0} is back to its initial settings.",
    lmSaveAsTitle: "Save as new layout",
    lmSaveAsMenuNote: "The new layout takes all settings of the current layout. Saving switches the workbench to it.",
    lmSaveAsEditNote: "The new layout takes the current layout's settings and the arrangement you are editing. You keep editing the current layout after saving.",
    lmSave: "Save",
    lmSavedSwitched: "Saved as the new layout “{0}”. The workbench switched to it.",
    lmSavedKept: "Saved as the new layout “{0}”. You are still editing the current layout.",
  },
  JaJp: {
    lmRestoreNamed: "{0}を初期設定に戻す",
    lmRestoreCustom: "カスタムレイアウトには初期設定がありません。",
    lmRestoreUnchanged: "現在のレイアウトは変更されていません。",
    lmRestored: "{0}を初期設定に戻しました。",
    lmSaveAsTitle: "新しいレイアウトとして保存",
    lmSaveAsMenuNote: "新しいレイアウトは現在のレイアウトの設定をすべて引き継ぎます。保存するとワークベンチはそのレイアウトに切り替わります。",
    lmSaveAsEditNote: "新しいレイアウトは現在のレイアウトの設定と編集中の並びを引き継ぎます。保存後も現在のレイアウトの編集を続けます。",
    lmSave: "保存",
    lmSavedSwitched: "新しいレイアウト「{0}」として保存し、ワークベンチを切り替えました。",
    lmSavedKept: "新しいレイアウト「{0}」として保存しました。現在のレイアウトの編集を続けています。",
  },
  KoKr: {
    lmRestoreNamed: "{0}을(를) 초기 설정으로 복원",
    lmRestoreCustom: "사용자 레이아웃에는 초기 설정이 없습니다.",
    lmRestoreUnchanged: "현재 레이아웃은 바뀐 적이 없습니다.",
    lmRestored: "{0}을(를) 초기 설정으로 복원했습니다.",
    lmSaveAsTitle: "새 레이아웃으로 저장",
    lmSaveAsMenuNote: "새 레이아웃은 현재 레이아웃의 설정을 모두 이어받습니다. 저장하면 작업대가 새 레이아웃으로 바뀝니다.",
    lmSaveAsEditNote: "새 레이아웃은 현재 레이아웃의 설정과 편집 중인 배치를 이어받습니다. 저장한 뒤에도 현재 레이아웃을 계속 편집합니다.",
    lmSave: "저장",
    lmSavedSwitched: "새 레이아웃 '{0}'(으)로 저장하고 작업대를 바꿨습니다.",
    lmSavedKept: "새 레이아웃 '{0}'(으)로 저장했습니다. 현재 레이아웃을 계속 편집하고 있습니다.",
  },
  ThTh: {
    lmRestoreNamed: "คืนค่าการตั้งค่าเริ่มต้นของ{0}",
    lmRestoreCustom: "เค้าโครงกำหนดเองไม่มีการตั้งค่าเริ่มต้น",
    lmRestoreUnchanged: "เค้าโครงปัจจุบันยังไม่ได้แก้ไข",
    lmRestored: "คืนค่าการตั้งค่าเริ่มต้นของ{0}แล้ว",
    lmSaveAsTitle: "บันทึกเป็นเค้าโครงใหม่",
    lmSaveAsMenuNote: "เค้าโครงใหม่จะใช้การตั้งค่าทั้งหมดของเค้าโครงปัจจุบัน เมื่อบันทึก พื้นที่ทำงานจะสลับไปใช้เค้าโครงใหม่",
    lmSaveAsEditNote: "เค้าโครงใหม่จะใช้การตั้งค่าของเค้าโครงปัจจุบันและการจัดเรียงที่กำลังแก้ไข หลังบันทึกคุณยังแก้ไขเค้าโครงปัจจุบันต่อได้",
    lmSave: "บันทึก",
    lmSavedSwitched: "บันทึกเป็นเค้าโครงใหม่ \"{0}\" และสลับพื้นที่ทำงานไปแล้ว",
    lmSavedKept: "บันทึกเป็นเค้าโครงใหม่ \"{0}\" แล้ว คุณยังแก้ไขเค้าโครงปัจจุบันอยู่",
  },
});

/** How long a result notice shows. */
const NOTICE_SECONDS = 5;

/** The current layout's name: a built-in one's is its Java menu item without the key. */
function currentName(): string {
  const layouts = state.view?.settings.layouts;
  if (!layouts) return "";
  const id = layouts.current;
  return "BuiltIn" in id ? formatName(id.BuiltIn) : layouts.custom.find((c) => c.id === id.Custom)?.name ?? "";
}

/** The current layout's format while it is a built-in layout. */
function currentBuiltIn(): Format | null {
  const id = state.view?.settings.layouts.current;
  return id && "BuiltIn" in id ? id.BuiltIn : null;
}

/** Why 恢复初始设置 does nothing now: the current layout is a custom one, or a built-in one as it
 *  started. */
function restoreReason(): Reason | null {
  const layouts = state.view?.settings.layouts;
  if (!layouts) return null;
  const format = currentBuiltIn();
  if (!format) return { key: "lmRestoreCustom", product: true };
  return layouts.built_in.find((b) => b.format === format)?.modified ? null : { key: "lmRestoreUnchanged", product: true };
}

async function restoreCurrent(): Promise<void> {
  const format = currentBuiltIn();
  if (!format || restoreReason()) return;
  const result = await run({ type: "RestoreBuiltInLayout", format });
  if (result?.type === "Done") timedMessage(product("lmRestored", formatName(format)), NOTICE_SECONDS);
}

/** The name dialog while it asks (acceptance probe). */
let asking: { field: HTMLInputElement; save: HTMLButtonElement; note: string } | null = null;

/** 另存为新布局's question: 名称 filled with "<current layout> 副本" and selected, `note` saying what
 *  the new layout takes and where the workbench is afterwards; 保存 takes no press while the name
 *  is empty. Resolves with the name, or null when cancelled. */
function askName(note: string): Promise<string | null> {
  const body = document.createElement("div");
  body.className = "modal-body layout-save-as";
  const field = input(product("lsCopyName", currentName()));
  field.dataset.name = "layout-save-as-name";
  field.maxLength = 80;
  row(body, product("lsName"), note, field);
  let name: string | null = null;
  const dialog = formPanel(product("lmSaveAsTitle"), body);
  const save = primaryButton(product("lmSave"), () => {
    if (!field.value.trim()) return;
    name = field.value;
    void dialog.close();
  });
  save.dataset.name = "layout-save-as-save";
  const cancel = button(product("cancel"), () => void dialog.close());
  cancel.dataset.name = "layout-save-as-cancel";
  footer(body, { primary: save, cancel });
  const sync = () => {
    const empty = !field.value.trim();
    save.disabled = empty;
    save.title = empty ? product("lsNameRequired") : "";
  };
  field.addEventListener("input", sync);
  sync();
  field.select();
  asking = { field, save, note };
  return dialog.closed.then(() => {
    asking = null;
    return name;
  });
}

/** 另存为新布局…: asks for a name, then saves `definition()` (taken once the name is given) as a new
 *  custom layout at the end of the list, without recorded windows. From the menu (`apply`) the
 *  workbench switches to it; from the edit bar the current layout and the edit session stay. */
export async function saveLayoutAs(apply: boolean, definition: () => LayoutDefinition | null): Promise<void> {
  const name = await askName(product(apply ? "lmSaveAsMenuNote" : "lmSaveAsEditNote"));
  const def = name === null ? null : definition();
  if (name === null || !def) return;
  const result = await run({ type: "SaveLayoutAs", name, definition: def, apply });
  if (result?.type === "Done") timedMessage(product(apply ? "lmSavedSwitched" : "lmSavedKept", name), NOTICE_SECONDS);
}

Object.assign(COMMANDS, {
  "menu.restoreLayout": {
    run: () => void restoreCurrent(),
    label: () => {
      const format = currentBuiltIn();
      return format ? product("lmRestoreNamed", formatName(format)) : t("Menu.restoreLayout");
    },
    disabledReason: restoreReason,
  },
  "menu.saveLayoutAs": { run: () => void saveLayoutAs(true, () => state.view?.settings.layouts.definition ?? null) },
  "menu.layoutSettings": { run: () => openLayoutSettings() },
} satisfies Record<string, CommandEntry>);

/** Acceptance probe: 另存为新布局's name dialog while it asks, its name, whether 保存 takes a press
 *  and its note. */
export function saveAsReport() {
  return asking ? { open: true, name: asking.field.value, ready: !asking.save.disabled, note: asking.note } : { open: false, name: null, ready: false, note: null };
}
