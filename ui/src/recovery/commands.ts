// 文件 > 更多保存, 存档与读档 and the clipboard copies in the command catalog (Menu.java:312-447,
// the toolbar's 存档 button at 6155-6160), plus the automatic save of 存档与读档: every 60 seconds
// while 自动存档 is on (LizzieFrame.autosaveMaybe) and when the window closes (Lizzie.shutdown).
import { copyRecord, exportRecord, run, state } from "../app";
import { COMMANDS, type CommandEntry } from "../commands";
import { barNotice } from "../chrome/barNotice";
import { onExitAutoSaveRequest, onExitFolderMove, onExitSaveFailed, onExitUnsavedGames, onPeriodicSave, resolveExitFolder, resolveExitGames, resolveExitSave, sendExitPicture } from "../contract/client";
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
    exitGamesTitle: "有棋谱还没有保存",
    exitGamesRisk: "有 {0} 局下完的人机对局没有保存。现在退出会丢失这些棋谱。",
    exitMoveTitle: "正在移动引擎与棋谱文件夹", exitMoveRisk: "现在退出会取消移动：新位置上已复制的部分会清除，仍使用原来的文件夹。", exitMoveLeave: "取消移动并退出",
  },
  ZhTw: {
    autoSaveMissed: "自動存檔失敗。請另存棋譜。",
    exitSaveFailed: "自動存檔失敗",
    exitSaveRisk: "現在結束可能會遺失未儲存的變更。您可以留在應用程式中，另存棋譜後再結束。",
    stayOpen: "留在應用程式中", leaveAnyway: "仍要結束",
    exitGamesTitle: "有棋譜還沒有儲存",
    exitGamesRisk: "有 {0} 局下完的人機對局沒有儲存。現在結束會遺失這些棋譜。",
    exitMoveTitle: "正在移動引擎與棋譜資料夾", exitMoveRisk: "現在結束會取消移動：新位置上已複製的部分會清除，仍使用原來的資料夾。", exitMoveLeave: "取消移動並結束",
  },
  EnUs: {
    autoSaveMissed: "Auto Save failed. Use Save As to keep your changes.",
    exitSaveFailed: "Auto Save failed",
    exitSaveRisk: "If you exit now, you may lose unsaved changes. You can stay and use Save As before exiting.",
    stayOpen: "Stay", leaveAnyway: "Exit anyway",
    exitGamesTitle: "Some games are not saved",
    exitGamesRisk: "Finished games against the engine that are not saved: {0}. If you exit now, they will be lost.",
    exitMoveTitle: "The engines and games folder is being moved", exitMoveRisk: "If you exit now, the move is cancelled: the part already copied to the new location is removed, and the original folder stays in use.", exitMoveLeave: "Cancel move and exit",
  },
  JaJp: {
    autoSaveMissed: "自動保存に失敗しました。棋譜に名前を付けて保存してください。",
    exitSaveFailed: "自動保存に失敗しました",
    exitSaveRisk: "今終了すると、未保存の変更が失われる可能性があります。終了せずに棋譜に名前を付けて保存できます。",
    stayOpen: "終了しない", leaveAnyway: "このまま終了",
    exitGamesTitle: "保存されていない棋譜があります",
    exitGamesRisk: "終局したエンジンとの対局のうち {0} 局が保存されていません。今終了すると、これらの棋譜は失われます。",
    exitMoveTitle: "エンジンと棋譜のフォルダーを移動しています", exitMoveRisk: "今終了すると移動はキャンセルされます。新しい場所にコピーした分は削除され、元のフォルダーを引き続き使用します。", exitMoveLeave: "移動をキャンセルして終了",
  },
  KoKr: {
    autoSaveMissed: "자동 저장에 실패했습니다. 기보를 다른 이름으로 저장하세요.",
    exitSaveFailed: "자동 저장에 실패했습니다",
    exitSaveRisk: "지금 종료하면 저장하지 않은 변경 사항을 잃을 수 있습니다. 종료하기 전에 기보를 다른 이름으로 저장할 수 있습니다.",
    stayOpen: "계속 사용", leaveAnyway: "그래도 종료",
    exitGamesTitle: "저장되지 않은 기보가 있습니다",
    exitGamesRisk: "끝난 엔진과의 대국 중 {0}국이 저장되지 않았습니다. 지금 종료하면 이 기보를 잃게 됩니다.",
    exitMoveTitle: "엔진과 기보 폴더를 옮기는 중입니다", exitMoveRisk: "지금 종료하면 옮기기가 취소됩니다. 새 위치에 복사된 부분은 지우고 원래 폴더를 계속 사용합니다.", exitMoveLeave: "옮기기 취소하고 종료",
  },
  ThTh: {
    autoSaveMissed: "บันทึกอัตโนมัติไม่สำเร็จ โปรดเลือกบันทึกเป็นเพื่อเก็บการเปลี่ยนแปลง",
    exitSaveFailed: "บันทึกอัตโนมัติไม่สำเร็จ",
    exitSaveRisk: "หากออกตอนนี้ การเปลี่ยนแปลงที่ยังไม่ได้บันทึกอาจสูญหาย คุณสามารถอยู่ในแอปแล้วเลือกบันทึกเป็นก่อนออกได้",
    stayOpen: "อยู่ในแอป", leaveAnyway: "ออกต่อไป",
    exitGamesTitle: "มีเกมที่ยังไม่ได้บันทึก",
    exitGamesRisk: "มีเกมกับเอนจินที่จบแล้ว {0} เกมที่ยังไม่ได้บันทึก หากออกตอนนี้ เกมเหล่านี้จะสูญหาย",
    exitMoveTitle: "กำลังย้ายโฟลเดอร์เอนจินและบันทึกเกม", exitMoveRisk: "หากออกตอนนี้ การย้ายจะถูกยกเลิก ส่วนที่คัดลอกไปยังตำแหน่งใหม่แล้วจะถูกลบ และจะใช้โฟลเดอร์เดิมต่อไป", exitMoveLeave: "ยกเลิกการย้ายและออก",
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
  let lastGames = 0;
  await onExitUnsavedGames(async (request, games) => {
    if (request <= lastGames) return;
    lastGames = request;
    const choice = await options(product("exitGamesTitle"), product("exitGamesRisk", String(games)), [
      [product("stayOpen"), "exitGames.stay"], [product("leaveAnyway"), "exitGames.exit"],
    ], 0);
    await resolveExitGames(request, choice === 1);
  });
  let asksMove = false;
  await onExitFolderMove(async () => {
    if (asksMove) return;
    asksMove = true;
    const choice = await options(product("exitMoveTitle"), product("exitMoveRisk"), [
      [product("stayOpen"), "exitFolder.stay"], [product("exitMoveLeave"), "exitFolder.exit"],
    ], 0);
    asksMove = false;
    await resolveExitFolder(choice === 1);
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
