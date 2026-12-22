// 综合设置 > 对局与操作 > 读秒声 (this product's own card): 播放读秒声, independent volume,
// replacement mode (统一读秒声 / 逐秒自定义) and imported WAV or MP3 files in place of the
// program's ten descending countdown tones. Both modes' files are kept when switching modes; edits
// stay a draft until 保存设置, and 试听 plays the draft.
import { state } from "../app";
import { chooseSoundFiles, chooseStoneSound } from "../contract/client";
import type { ByoyomiSoundMode, ByoyomiSoundSettings, CustomStoneSound } from "../contract/generated";
import { button, groupTitle, row, switchRow } from "../engine/controls";
import type { PageSave } from "../engine/settingsSave";
import { product, registerProduct } from "../i18n";
import { BYOYOMI_SECONDS, planByoyomiBatch, type ByoyomiSecond } from "./byoyomiMatch";
import {
  builtInByoyomiSound,
  byoyomiSlotFile,
  byoyomiSoundStatus,
  configuredByoyomiSound,
  followByoyomiSounds,
  onByoyomiSoundStatus,
  previewByoyomiDefault,
  previewByoyomiSingle,
  type ByoyomiSlotKey,
} from "./byoyomiSounds";
import { checkSound, soundFileName } from "./settingsCard";
import { followStoneSounds, stopPreview } from "./stoneSounds";
import "./sound.css";

registerProduct({
  ZhCn: {
    byoyomiSoundTitle: "读秒声",
    byoyomiSoundNote: "人机对弈读秒最后 10 秒播放。可换成自己的 WAV 或 MP3 文件，最长 3 秒。",
    byoyomiSoundPlay: "播放读秒声",
    byoyomiSoundMode: "替换方式",
    byoyomiSoundModeUnified: "统一读秒声",
    byoyomiSoundModePerSecond: "逐秒自定义",
    byoyomiSoundUnifiedSlot: "读秒声",
    byoyomiSoundSecondSlot: "剩余 {0} 秒",
    byoyomiSoundBatchTitle: "按秒替换",
    byoyomiSoundBatchHint: "批量选择时按文件名中的数字 0–9 自动匹配对应秒数。",
    byoyomiSoundBatchChoose: "批量选择文件…",
    byoyomiSoundResetAll: "全部恢复默认",
    byoyomiSoundChooseTitle: "选择读秒声文件",
    byoyomiSoundBatchChooseTitle: "批量选择读秒声文件",
    byoyomiSoundBatchApplied: "已匹配并导入 {0} 个秒位。",
    byoyomiSoundBatchNone: "未导入任何文件。",
    byoyomiSoundBatchUnmatched: "未匹配秒数：{0}",
    byoyomiSoundBatchConflict: "剩余 {0} 秒存在多个匹配文件（未覆盖）：{1}",
    byoyomiSoundBatchRejected: "未通过校验：{0}",
    byoyomiSoundBatchSeparator: "、",
    byoyomiSoundBatchItem: "「{0}」（{1}）",
  },
  ZhTw: {
    byoyomiSoundTitle: "讀秒聲",
    byoyomiSoundNote: "人機對弈讀秒最後 10 秒播放。可換成自己的 WAV 或 MP3 檔案，最長 3 秒。",
    byoyomiSoundPlay: "播放讀秒聲",
    byoyomiSoundMode: "替換方式",
    byoyomiSoundModeUnified: "統一讀秒聲",
    byoyomiSoundModePerSecond: "逐秒自訂",
    byoyomiSoundUnifiedSlot: "讀秒聲",
    byoyomiSoundSecondSlot: "剩餘 {0} 秒",
    byoyomiSoundBatchTitle: "按秒替換",
    byoyomiSoundBatchHint: "批次選擇時按檔案名稱中的數字 0–9 自動對應秒數。",
    byoyomiSoundBatchChoose: "批次選擇檔案…",
    byoyomiSoundResetAll: "全部恢復預設",
    byoyomiSoundChooseTitle: "選擇讀秒聲檔案",
    byoyomiSoundBatchChooseTitle: "批次選擇讀秒聲檔案",
    byoyomiSoundBatchApplied: "已對應並匯入 {0} 個秒位。",
    byoyomiSoundBatchNone: "未匯入任何檔案。",
    byoyomiSoundBatchUnmatched: "未對應秒數：{0}",
    byoyomiSoundBatchConflict: "剩餘 {0} 秒有多個符合的檔案（未覆蓋）：{1}",
    byoyomiSoundBatchRejected: "未通過檢查：{0}",
    byoyomiSoundBatchSeparator: "、",
    byoyomiSoundBatchItem: "「{0}」（{1}）",
  },
  EnUs: {
    byoyomiSoundTitle: "Byoyomi sounds",
    byoyomiSoundNote: "Played during the last 10 seconds of byoyomi against an engine. Each sound can be replaced with a WAV or MP3 file of up to 3 seconds.",
    byoyomiSoundPlay: "Play byoyomi sounds",
    byoyomiSoundMode: "Replacement mode",
    byoyomiSoundModeUnified: "Single sound for all 10 seconds",
    byoyomiSoundModePerSecond: "Per-second sounds",
    byoyomiSoundUnifiedSlot: "Byoyomi sound",
    byoyomiSoundSecondSlot: "{0} s left",
    byoyomiSoundBatchTitle: "Import by second",
    byoyomiSoundBatchHint: "Files are matched to seconds 0–9 by the digit in their file name.",
    byoyomiSoundBatchChoose: "Choose files…",
    byoyomiSoundResetAll: "Reset all",
    byoyomiSoundChooseTitle: "Choose a byoyomi sound file",
    byoyomiSoundBatchChooseTitle: "Choose byoyomi sound files",
    byoyomiSoundBatchApplied: "Matched and loaded {0} slot(s).",
    byoyomiSoundBatchNone: "No files were loaded.",
    byoyomiSoundBatchUnmatched: "Not matched to 0–9: {0}",
    byoyomiSoundBatchConflict: "{0} s left had multiple matches (not changed): {1}",
    byoyomiSoundBatchRejected: "Not used: {0}",
    byoyomiSoundBatchSeparator: ", ",
    byoyomiSoundBatchItem: "“{0}” ({1})",
  },
  JaJp: {
    byoyomiSoundTitle: "秒読み音",
    byoyomiSoundNote: "エンジン対局の秒読み残り 10 秒で再生されます。3 秒以内の WAV または MP3 ファイルに置き換えられます。",
    byoyomiSoundPlay: "秒読み音を再生",
    byoyomiSoundMode: "置き換え方法",
    byoyomiSoundModeUnified: "共通の秒読み音",
    byoyomiSoundModePerSecond: "秒ごとに設定",
    byoyomiSoundUnifiedSlot: "秒読み音",
    byoyomiSoundSecondSlot: "残り {0} 秒",
    byoyomiSoundBatchTitle: "秒ごとの一括設定",
    byoyomiSoundBatchHint: "ファイル名に含まれる数字 0–9 から対応する秒数に自動で割り当てます。",
    byoyomiSoundBatchChoose: "複数ファイルを選択…",
    byoyomiSoundResetAll: "すべて既定に戻す",
    byoyomiSoundChooseTitle: "秒読み音のファイルを選択",
    byoyomiSoundBatchChooseTitle: "秒読み音のファイルをまとめて選択",
    byoyomiSoundBatchApplied: "{0} 件の秒数に割り当てました。",
    byoyomiSoundBatchNone: "読み込まれたファイルはありません。",
    byoyomiSoundBatchUnmatched: "0–9 に一致しないファイル：{0}",
    byoyomiSoundBatchConflict: "残り {0} 秒に複数のファイルが一致しました（変更しません）：{1}",
    byoyomiSoundBatchRejected: "使用できないファイル：{0}",
    byoyomiSoundBatchSeparator: "、",
    byoyomiSoundBatchItem: "「{0}」（{1}）",
  },
  KoKr: {
    byoyomiSoundTitle: "초읽기 소리",
    byoyomiSoundNote: "엔진 대국 초읽기 마지막 10초에 재생됩니다. 3초 이하의 WAV 또는 MP3 파일로 바꿀 수 있습니다.",
    byoyomiSoundPlay: "초읽기 소리 재생",
    byoyomiSoundMode: "교체 방식",
    byoyomiSoundModeUnified: "하나의 초읽기 소리",
    byoyomiSoundModePerSecond: "초별 사용자 지정",
    byoyomiSoundUnifiedSlot: "초읽기 소리",
    byoyomiSoundSecondSlot: "{0}초 남음",
    byoyomiSoundBatchTitle: "초별 일괄 지정",
    byoyomiSoundBatchHint: "파일 이름의 숫자 0–9에 따라 해당 초에 자동으로 연결합니다.",
    byoyomiSoundBatchChoose: "여러 파일 선택…",
    byoyomiSoundResetAll: "모두 기본값으로",
    byoyomiSoundChooseTitle: "초읽기 소리 파일 선택",
    byoyomiSoundBatchChooseTitle: "초읽기 소리 파일 여러 개 선택",
    byoyomiSoundBatchApplied: "{0}개 초 슬롯에 적용했습니다.",
    byoyomiSoundBatchNone: "적용된 파일이 없습니다.",
    byoyomiSoundBatchUnmatched: "0–9와 일치하지 않음: {0}",
    byoyomiSoundBatchConflict: "{0}초 남음에 여러 파일이 일치함(변경 안 함): {1}",
    byoyomiSoundBatchRejected: "사용할 수 없음: {0}",
    byoyomiSoundBatchSeparator: ", ",
    byoyomiSoundBatchItem: "“{0}” ({1})",
  },
  ThTh: {
    byoyomiSoundTitle: "เสียงเบียโยมิ",
    byoyomiSoundNote: "เล่นในช่วง 10 วินาทีสุดท้ายของเบียโยมิเมื่อแข่งกับเอนจิน เปลี่ยนเป็นไฟล์ WAV หรือ MP3 ยาวไม่เกิน 3 วินาทีได้",
    byoyomiSoundPlay: "เล่นเสียงเบียโยมิ",
    byoyomiSoundMode: "รูปแบบการเปลี่ยนเสียง",
    byoyomiSoundModeUnified: "ใช้เสียงเดียวทั้ง 10 วินาที",
    byoyomiSoundModePerSecond: "กำหนดเองทีละวินาที",
    byoyomiSoundUnifiedSlot: "เสียงเบียโยมิ",
    byoyomiSoundSecondSlot: "เหลือ {0} วินาที",
    byoyomiSoundBatchTitle: "เลือกหลายไฟล์ตามวินาที",
    byoyomiSoundBatchHint: "จับคู่กับวินาที 0–9 อัตโนมัติจากตัวเลขในชื่อไฟล์",
    byoyomiSoundBatchChoose: "เลือกหลายไฟล์…",
    byoyomiSoundResetAll: "คืนค่าเริ่มต้นทั้งหมด",
    byoyomiSoundChooseTitle: "เลือกไฟล์เสียงเบียโยมิ",
    byoyomiSoundBatchChooseTitle: "เลือกไฟล์เสียงเบียโยมิหลายไฟล์",
    byoyomiSoundBatchApplied: "จับคู่และโหลดแล้ว {0} ช่อง",
    byoyomiSoundBatchNone: "ไม่ได้โหลดไฟล์ใด",
    byoyomiSoundBatchUnmatched: "ไม่ตรงกับ 0–9: {0}",
    byoyomiSoundBatchConflict: "เหลือ {0} วินาที มีหลายไฟล์ที่ตรงกัน (ไม่ได้เปลี่ยน): {1}",
    byoyomiSoundBatchRejected: "ใช้งานไม่ได้: {0}",
    byoyomiSoundBatchSeparator: ", ",
    byoyomiSoundBatchItem: "“{0}” ({1})",
  },
});

interface SlotHandle {
  key: ByoyomiSlotKey;
  mode: ByoyomiSoundMode;
  rowEl: HTMLElement;
  choose: HTMLButtonElement;
  show: () => void;
  recheck: () => Promise<"usable" | "refused" | "changed">;
  acceptBatch: (path: string, name: string, url: string) => void;
  resetLocal: () => void;
  bump: () => number;
  currentPick: () => number;
}

/** Adds the 读秒声 card to the 对局与操作 page, immediately after 落子声. `save` waits for all
 *  in-flight file checks, rechecks every newly chosen file in both modes (since switching modes
 *  preserves files), and commits with SetByoyomiSounds. */
export function buildByoyomiSoundSettings(host: HTMLElement): {
  save: (saving: PageSave) => Promise<boolean>;
  showRefusal: () => void;
  closed: () => void;
} {
  const initial = state.view!.settings.byoyomi_sounds;
  const draft: ByoyomiSoundSettings = structuredClone(initial);
  const chosen = new Map<ByoyomiSlotKey, { path: string; url: string }>();
  const pending = new Set<Promise<void>>();
  let closed = false;

  const committed = (key: ByoyomiSlotKey): CustomStoneSound | null =>
    byoyomiSlotFile(state.view?.settings.byoyomi_sounds ?? initial, key);
  const draftOf = (key: ByoyomiSlotKey): CustomStoneSound | null => byoyomiSlotFile(draft, key);
  const writeDraft = (key: ByoyomiSlotKey, value: CustomStoneSound | null): void => {
    if (key === "unified") draft.unified = value;
    else draft.seconds[key] = value;
  };
  const drop = (key: ByoyomiSlotKey) => {
    const previous = chosen.get(key);
    if (previous) URL.revokeObjectURL(previous.url);
    chosen.delete(key);
  };

  groupTitle(host, product("byoyomiSoundTitle"), product("byoyomiSoundNote"));
  const enabled = switchRow(host, product("byoyomiSoundPlay"), "", draft.enabled);
  enabled.input.dataset.key = "settings.byoyomiSound.enabled";
  enabled.input.onchange = () => {
    draft.enabled = enabled.input.checked;
  };

  const volume = document.createElement("input");
  volume.type = "range";
  volume.min = "0";
  volume.max = "100";
  volume.step = "1";
  volume.value = String(draft.volume);
  volume.dataset.key = "settings.byoyomiSound.volume";
  volume.setAttribute("aria-label", product("stoneSoundVolume"));
  const volumeText = document.createElement("output");
  volumeText.className = "stone-sound-percent";
  const showVolume = () => {
    volumeText.textContent = `${volume.value}%`;
    volume.setAttribute("aria-valuetext", `${volume.value}%`);
  };
  volume.oninput = () => {
    draft.volume = Number(volume.value);
    showVolume();
  };
  showVolume();
  row(host, product("stoneSoundVolume"), "", volume, volumeText).classList.add("stone-sound-volume");

  const modeSelect = document.createElement("select");
  modeSelect.dataset.key = "settings.byoyomiSound.mode";
  for (const [value, text] of [
    ["Unified", product("byoyomiSoundModeUnified")],
    ["PerSecond", product("byoyomiSoundModePerSecond")],
  ] as const) {
    const option = document.createElement("option");
    option.value = value;
    option.textContent = text;
    modeSelect.append(option);
  }
  modeSelect.value = draft.mode;
  const modeRow = row(host, product("byoyomiSoundMode"), "", modeSelect);
  modeRow.classList.add("byoyomi-sound-mode");

  const draftUrl = (key: ByoyomiSlotKey): string | null => {
    const custom = draftOf(key);
    if (!custom) return null;
    const picked = chosen.get(key);
    if (picked?.path === custom.path) return picked.url;
    return configuredByoyomiSound(key);
  };

  const slots: SlotHandle[] = [];
  const perSecondMap = new Map<ByoyomiSecond, SlotHandle>();
  let refused: { mode: ByoyomiSoundMode; button: HTMLButtonElement } | undefined;

  const updateResetAll = () => {
    resetAllBtn.disabled = draft.seconds.every((slot) => slot === null);
  };

  const buildSlot = (key: ByoyomiSlotKey, name: string, dataKey: string, extraClass?: string): SlotHandle => {
    const slotMode: ByoyomiSoundMode = key === "unified" ? "Unified" : "PerSecond";
    let picks = 0;
    let rejected: string | null = null;
    const preview = button(product("stoneSoundPreview"), () => {
      const url = draftUrl(key);
      if (url) {
        previewByoyomiSingle(url, draft.volume);
      } else if (key === "unified") {
        previewByoyomiDefault(draft.volume);
      } else {
        previewByoyomiSingle(builtInByoyomiSound(key), draft.volume);
      }
    });
    const choose = button(product("stoneSoundChoose"), () => {
      const choice = pick();
      pending.add(choice);
      void choice.finally(() => pending.delete(choice));
    });
    const reset = button(product("stoneSoundReset"), () => {
      picks++;
      drop(key);
      writeDraft(key, null);
      rejected = null;
      show();
      updateResetAll();
      choose.focus();
    });
    for (const [control, suffix, action] of [
      [preview, "preview", "stoneSoundPreview"],
      [choose, "choose", "stoneSoundChoose"],
      [reset, "reset", "stoneSoundReset"],
    ] as const) {
      control.type = "button";
      control.dataset.key = `${dataKey}.${suffix}`;
      control.setAttribute("aria-label", product("stoneSoundFor", name, product(action)));
    }
    const line = row(host, name, product("stoneSoundDefault"), preview, choose, reset);
    line.classList.add("stone-sound-slot");
    if (extraClass) line.classList.add(extraClass);
    line.dataset.key = dataKey;
    const status = line.querySelector<HTMLElement>(".ds-row-sub")!;
    status.setAttribute("role", "status");
    status.dataset.key = `${dataKey}.status`;
    const refusal = document.createElement("span");
    refusal.className = "stone-sound-rejected";
    const current = document.createElement("span");
    status.replaceChildren(refusal, current);

    const show = () => {
      const custom = draftOf(key);
      const unavailable = !!custom && custom.path === committed(key)?.path && byoyomiSoundStatus(key) === "unavailable";
      refusal.textContent = rejected ?? "";
      current.textContent = !custom
        ? product("stoneSoundDefault")
        : unavailable
          ? product("stoneSoundUnavailable", custom.name)
          : custom.name;
      current.classList.toggle("stone-sound-unavailable", unavailable);
      reset.disabled = !custom;
    };

    const pick = async () => {
      const mine = ++picks;
      const path = await chooseStoneSound(product("byoyomiSoundChooseTitle"), product("stoneSoundFilter"));
      if (!path || mine !== picks || closed) return;
      const checked = await checkSound(path);
      if (mine !== picks || closed) {
        if ("url" in checked) URL.revokeObjectURL(checked.url);
        return;
      }
      if ("refused" in checked) {
        rejected = product("stoneSoundRejected", soundFileName(path), checked.refused);
        show();
        return;
      }
      drop(key);
      chosen.set(key, { path, url: checked.url });
      writeDraft(key, { path, name: soundFileName(path) });
      rejected = null;
      show();
      updateResetAll();
    };

    const recheck = async (): Promise<"usable" | "refused" | "changed"> => {
      const custom = draftOf(key);
      if (!custom || custom.path === committed(key)?.path) return "usable";
      const mine = picks;
      const checked = await checkSound(custom.path);
      if ("url" in checked) URL.revokeObjectURL(checked.url);
      if (mine !== picks) return "changed";
      if ("url" in checked) return "usable";
      picks++;
      drop(key);
      writeDraft(key, structuredClone(committed(key)));
      rejected = product("stoneSoundRejected", custom.name, checked.refused);
      show();
      updateResetAll();
      return "refused";
    };

    const handle: SlotHandle = {
      key,
      mode: slotMode,
      rowEl: line,
      choose,
      show,
      recheck,
      acceptBatch: (path, fileName, url) => {
        drop(key);
        chosen.set(key, { path, url });
        writeDraft(key, { path, name: fileName });
        rejected = null;
        show();
      },
      resetLocal: () => {
        picks++;
        drop(key);
        writeDraft(key, null);
        rejected = null;
        show();
      },
      bump: () => ++picks,
      currentPick: () => picks,
    };
    slots.push(handle);
    if (key !== "unified") perSecondMap.set(key, handle);
    show();
    return handle;
  };

  // Unified row (visible only in Unified mode).
  const unifiedSlot = buildSlot(
    "unified",
    product("byoyomiSoundUnifiedSlot"),
    "settings.byoyomiSound.unified",
    "byoyomi-sound-unified",
  );

  // Per-second batch action row (visible only in PerSecond mode).
  let batchGen = 0;
  const batchChooseBtn = button(product("byoyomiSoundBatchChoose"), () => {
    const task = runBatchPick();
    pending.add(task);
    void task.finally(() => pending.delete(task));
  });
  batchChooseBtn.type = "button";
  batchChooseBtn.dataset.key = "settings.byoyomiSound.batchChoose";

  const resetAllBtn = button(product("byoyomiSoundResetAll"), () => {
    batchGen++;
    for (const sec of BYOYOMI_SECONDS) perSecondMap.get(sec)?.resetLocal();
    setBatchSummary(null, []);
    updateResetAll();
    batchChooseBtn.focus();
  });
  resetAllBtn.type = "button";
  resetAllBtn.dataset.key = "settings.byoyomiSound.resetAll";

  const batchRow = row(
    host,
    product("byoyomiSoundBatchTitle"),
    product("byoyomiSoundBatchHint"),
    batchChooseBtn,
    resetAllBtn,
  );
  batchRow.classList.add("byoyomi-sound-batch");
  batchRow.dataset.key = "settings.byoyomiSound.batch";
  const batchStatus = batchRow.querySelector<HTMLElement>(".ds-row-sub")!;
  batchStatus.setAttribute("role", "status");
  batchStatus.dataset.key = "settings.byoyomiSound.batch.status";
  const batchSummaryLine = document.createElement("span");
  const batchWarnings = document.createElement("span");
  batchWarnings.className = "stone-sound-rejected";
  batchStatus.replaceChildren(batchSummaryLine, batchWarnings);

  const setBatchSummary = (summary: string | null, warnings: string[]) => {
    batchSummaryLine.textContent = summary ?? product("byoyomiSoundBatchHint");
    batchWarnings.textContent = warnings.join(" ");
  };
  setBatchSummary(null, []);

  // Ten per-second rows, ordered 9 down to 0.
  for (const sec of BYOYOMI_SECONDS) {
    buildSlot(sec, product("byoyomiSoundSecondSlot", String(sec)), `settings.byoyomiSound.second.${sec}`);
  }
  updateResetAll();

  const applyModeVisibility = () => {
    const unified = draft.mode === "Unified";
    unifiedSlot.rowEl.hidden = !unified;
    batchRow.hidden = unified;
    for (const sec of BYOYOMI_SECONDS) perSecondMap.get(sec)!.rowEl.hidden = unified;
  };
  modeSelect.onchange = () => {
    draft.mode = modeSelect.value === "PerSecond" ? "PerSecond" : "Unified";
    applyModeVisibility();
  };
  applyModeVisibility();

  const runBatchPick = async () => {
    const myBatch = ++batchGen;
    const paths = await chooseSoundFiles(product("byoyomiSoundBatchChooseTitle"), product("stoneSoundFilter"));
    if (!paths.length || myBatch !== batchGen || closed) return;
    const plan = planByoyomiBatch(paths, soundFileName);
    const sep = product("byoyomiSoundBatchSeparator");
    const warnings: string[] = [];
    if (plan.unmatched.length) {
      warnings.push(product("byoyomiSoundBatchUnmatched", plan.unmatched.join(sep)));
    }
    for (const conflict of plan.conflicts) {
      warnings.push(product("byoyomiSoundBatchConflict", String(conflict.second), conflict.names.join(sep)));
    }

    // Reserve each matched slot's generation token so a manual edit during decoding wins.
    const tokens = new Map<ByoyomiSecond, number>();
    for (const entry of plan.matched) {
      tokens.set(entry.second, perSecondMap.get(entry.second)!.bump());
    }
    const rejectedItems: string[] = [];
    let applied = 0;
    for (const entry of plan.matched) {
      const checked = await checkSound(entry.path);
      const slot = perSecondMap.get(entry.second)!;
      if (closed || myBatch !== batchGen || slot.currentPick() !== tokens.get(entry.second)) {
        if ("url" in checked) URL.revokeObjectURL(checked.url);
        continue;
      }
      if ("refused" in checked) {
        rejectedItems.push(product("byoyomiSoundBatchItem", entry.name, checked.refused));
        continue;
      }
      slot.acceptBatch(entry.path, entry.name, checked.url);
      applied++;
    }
    if (closed || myBatch !== batchGen) return;
    if (rejectedItems.length) {
      warnings.push(product("byoyomiSoundBatchRejected", rejectedItems.join(sep)));
    }
    setBatchSummary(
      applied > 0 ? product("byoyomiSoundBatchApplied", String(applied)) : product("byoyomiSoundBatchNone"),
      warnings,
    );
    updateResetAll();
  };

  const stopFollowing = onByoyomiSoundStatus(() => slots.forEach((slot) => slot.show()));

  return {
    save: async (saving) => {
      await Promise.all(pending);
      refused = undefined;
      let usable = true;
      for (const slot of slots) {
        const checked = await slot.recheck();
        if (checked === "refused") refused ??= { mode: slot.mode, button: slot.choose };
        usable &&= checked === "usable";
      }
      const now = state.view?.settings;
      if (!usable || !now || closed) return false;
      if (JSON.stringify(draft) !== JSON.stringify(now.byoyomi_sounds)) {
        const renewed = new Set<ByoyomiSlotKey>(
          slots
            .map((slot) => slot.key)
            .filter((key) => {
              const custom = draftOf(key);
              return !!custom && custom.path !== committed(key)?.path;
            }),
        );
        const sent = await saving.send({ type: "SetByoyomiSounds", settings: draft }, [product("byoyomiSoundTitle")]);
        if (sent === "failed") return false;
        if (sent === "saved") {
          const latest = state.view?.settings ?? now;
          const renewedPaths = new Set(
            [...renewed].map((key) => byoyomiSlotFile(latest.byoyomi_sounds, key)?.path).filter((path): path is string => !!path),
          );
          followByoyomiSounds(latest.byoyomi_sounds, renewed);
          if (renewedPaths.size) followStoneSounds(latest.stone_sounds, new Set(), renewedPaths);
        }
      }
      return true;
    },
    showRefusal: () => {
      if (!refused) return;
      if (draft.mode !== refused.mode) {
        draft.mode = refused.mode;
        modeSelect.value = refused.mode;
        applyModeVisibility();
      }
      refused.button.focus();
    },
    closed: () => {
      closed = true;
      batchGen++;
      stopFollowing();
      stopPreview();
      for (const slot of slots) drop(slot.key);
    },
  };
}
