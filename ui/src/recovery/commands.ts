// 文件 > 更多保存, 存档与读档 and the clipboard copies in the command catalog (Menu.java:312-447,
// the toolbar's 存档 button at 6155-6160), plus the automatic save of 存档与读档: every 60 seconds
// while 自动存档 is on (LizzieFrame.autosaveMaybe) and when the window closes (Lizzie.shutdown).
import { copyRecord, exportRecord, run, state } from "../app";
import { COMMANDS, type CommandEntry } from "../commands";
import { barNotice } from "../chrome/barNotice";
import { onExitAutoSaveRequest, onExitSaveFailed, onPeriodicSave, resolveExitSave, sendExitPicture } from "../contract/client";
import { options } from "../dialogs";
import { product, registerProduct } from "../i18n";
import { copyMainBoardPicture, copySubBoardPicture, saveMainBoardPicture, saveSubBoardPicture, saveWinratePicture, slotThumbnail } from "./capture";
import { openRecovery } from "./panel";

Object.assign(COMMANDS, {
  "menu.saveRaw": { run: () => void exportRecord("Raw") },
  "menu.saveCommentRaw": { run: () => void exportRecord("RawWithComments") },
  "menu.saveBranchRaw": { run: () => void exportRecord("Branch") },
  "menu.saveMainBoardScreen": { run: () => void saveMainBoardPicture() },
  "menu.saveSubBoardScreen": { run: () => void saveSubBoardPicture() },
  "menu.saveWinrate": { run: () => void saveWinratePicture() },
  "menu.saveAndLoad": { run: openRecovery },
  "menu.openAutoSavedGames": { run: () => run({ type: "OpenGamesFolder" }) },
  "menu.copyBoardScreen": { run: () => void copyMainBoardPicture() },
  "menu.copySubBoardScreen": { run: () => void copySubBoardPicture() },
  "menu.copySgf": { run: copyRecord },
  "menu.appendWinrateToComment": {
    run: () => run({ type: "SetAppendWinrateToComment", enabled: !state.view?.settings.append_winrate_to_comment }),
    checked: () => state.view?.settings.append_winrate_to_comment ?? true,
  },
} satisfies Record<string, CommandEntry>);

const AUTO_SAVE_INTERVAL = 60_000;

registerProduct({
  ZhCn: {
    autoSaveMissed: "自动存档失败。请另存棋谱。",
    exitSaveFailed: "自动存档失败",
    exitSaveRisk: "现在退出可能会丢失未保存的更改。您可以留在应用中，另存棋谱后再退出。",
    stayOpen: "留在应用中", leaveAnyway: "仍然退出",
  },
  ZhTw: {
    autoSaveMissed: "自動存檔失敗。請另存棋譜。",
    exitSaveFailed: "自動存檔失敗",
    exitSaveRisk: "現在結束可能會遺失未儲存的變更。您可以留在應用程式中，另存棋譜後再結束。",
    stayOpen: "留在應用程式中", leaveAnyway: "仍要結束",
  },
  EnUs: {
    autoSaveMissed: "Auto Save failed. Use Save As to keep your changes.",
    exitSaveFailed: "Auto Save failed",
    exitSaveRisk: "If you exit now, you may lose unsaved changes. You can stay and use Save As before exiting.",
    stayOpen: "Stay", leaveAnyway: "Exit anyway",
  },
  JaJp: {
    autoSaveMissed: "自動保存に失敗しました。棋譜に名前を付けて保存してください。",
    exitSaveFailed: "自動保存に失敗しました",
    exitSaveRisk: "今終了すると、未保存の変更が失われる可能性があります。終了せずに棋譜に名前を付けて保存できます。",
    stayOpen: "終了しない", leaveAnyway: "このまま終了",
  },
  KoKr: {
    autoSaveMissed: "자동 저장에 실패했습니다. 기보를 다른 이름으로 저장하세요.",
    exitSaveFailed: "자동 저장에 실패했습니다",
    exitSaveRisk: "지금 종료하면 저장하지 않은 변경 사항을 잃을 수 있습니다. 종료하기 전에 기보를 다른 이름으로 저장할 수 있습니다.",
    stayOpen: "계속 사용", leaveAnyway: "그래도 종료",
  },
  ThTh: {
    autoSaveMissed: "บันทึกอัตโนมัติไม่สำเร็จ โปรดเลือกบันทึกเป็นเพื่อเก็บการเปลี่ยนแปลง",
    exitSaveFailed: "บันทึกอัตโนมัติไม่สำเร็จ",
    exitSaveRisk: "หากออกตอนนี้ การเปลี่ยนแปลงที่ยังไม่ได้บันทึกอาจสูญหาย คุณสามารถอยู่ในแอปแล้วเลือกบันทึกเป็นก่อนออกได้",
    stayOpen: "อยู่ในแอป", leaveAnyway: "ออกต่อไป",
  },
});

/** Starts the periodic automatic save and answers the exit request. */
export async function startAutoSave(): Promise<void> {
  let warned: number | null = null;
  await onPeriodicSave((document, saved) => {
    if (state.view?.document.id !== document) return;
    if (!saved && warned !== document) barNotice(product("autoSaveMissed"), 8000, "warning");
    warned = saved ? null : document;
  });
  let lastQuestion = 0;
  await onExitSaveFailed(async (request) => {
    if (request <= lastQuestion) return;
    lastQuestion = request;
    const choice = await options(product("exitSaveFailed"), product("exitSaveRisk"), [
      [product("stayOpen"), "recovery.stay"], [product("leaveAnyway"), "recovery.exit"],
    ], 0);
    await resolveExitSave(request, choice === 1);
  });
  // Answer directly, outside the command queue. The timeout competes for this same request.
  await onExitAutoSaveRequest(async (request) => {
    await sendExitPicture(request, await slotThumbnail());
  });
  setInterval(async () => {
    const view = state.view;
    if (!view?.recovery.settings.autoSaveOnExit) return;
    const thumbnail = await slotThumbnail();
    if (view.document.id !== state.view?.document.id) return;
    await run({ type: "Recovery", op: { type: "AutoSave", thumbnail } }, view.document.id);
  }, AUTO_SAVE_INTERVAL);
}
