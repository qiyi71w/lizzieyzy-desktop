// A finished 人机对局 game that could not be saved automatically: a window over the workbench, not
// modal, since the next game may already be running. It says why and offers 另存为 for that very
// game (Rust keeps its text); the open record is not touched. The window stays until the game is
// saved or given up, one window for each.
import { registerViewHandler, run } from "../app";
import { cancelFirst } from "../design/theme";
import type { FailedGameCommand, FailedGameSaveView } from "../contract/generated";
import { ask, confirm, dragBy, focusFreeWindow } from "../dialogs";
import { button, primaryButton } from "../engine/controls";
import { messageText } from "../errorText";
import { product, registerProduct, t } from "../i18n";
import { toolWindow } from "../match/dialogs";

registerProduct({
  ZhCn: {
    failedGameTitle: "棋谱未能自动保存",
    failedGameText: "刚下完的人机对局没有保存到：",
    failedGameReason: "原因：{0}",
    failedGameSaveAs: "另存为…",
    failedGameDiscard: "不保存",
    failedGameDiscardTitle: "不保存这局棋谱？",
    failedGameDiscardText: "关闭后，不能再从这里保存这局棋谱。",
    failedGameKeep: "返回",
  },
  ZhTw: {
    failedGameTitle: "棋譜未能自動儲存",
    failedGameText: "剛下完的人機對局沒有儲存到：",
    failedGameReason: "原因：{0}",
    failedGameSaveAs: "另存為…",
    failedGameDiscard: "不儲存",
    failedGameDiscardTitle: "不儲存這局棋譜？",
    failedGameDiscardText: "關閉後，不能再從這裡儲存這局棋譜。",
    failedGameKeep: "返回",
  },
  EnUs: {
    failedGameTitle: "Game not saved automatically",
    failedGameText: "The game you just finished against the engine was not saved to:",
    failedGameReason: "Reason: {0}",
    failedGameSaveAs: "Save as…",
    failedGameDiscard: "Don't save",
    failedGameDiscardTitle: "Don't save this game?",
    failedGameDiscardText: "Once this notice is closed, the game can no longer be saved from here.",
    failedGameKeep: "Go back",
  },
  JaJp: {
    failedGameTitle: "棋譜を自動保存できませんでした",
    failedGameText: "終了したエンジンとの対局を次の場所に保存できませんでした:",
    failedGameReason: "理由: {0}",
    failedGameSaveAs: "名前を付けて保存…",
    failedGameDiscard: "保存しない",
    failedGameDiscardTitle: "この棋譜を保存しませんか？",
    failedGameDiscardText: "閉じると、ここからこの棋譜を保存できなくなります。",
    failedGameKeep: "戻る",
  },
  KoKr: {
    failedGameTitle: "기보를 자동 저장하지 못했습니다",
    failedGameText: "방금 끝난 엔진과의 대국을 다음 위치에 저장하지 못했습니다:",
    failedGameReason: "이유: {0}",
    failedGameSaveAs: "다른 이름으로 저장…",
    failedGameDiscard: "저장 안 함",
    failedGameDiscardTitle: "이 기보를 저장하지 않을까요?",
    failedGameDiscardText: "닫으면 여기에서 이 기보를 더 이상 저장할 수 없습니다.",
    failedGameKeep: "돌아가기",
  },
  ThTh: {
    failedGameTitle: "บันทึกเกมอัตโนมัติไม่สำเร็จ",
    failedGameText: "เกมกับเอนจินที่เพิ่งจบไม่ได้ถูกบันทึกไว้ที่:",
    failedGameReason: "สาเหตุ: {0}",
    failedGameSaveAs: "บันทึกเป็น…",
    failedGameDiscard: "ไม่บันทึก",
    failedGameDiscardTitle: "ไม่บันทึกเกมนี้ใช่ไหม",
    failedGameDiscardText: "เมื่อปิดแล้วจะบันทึกเกมนี้จากที่นี่ไม่ได้อีก",
    failedGameKeep: "กลับ",
  },
});

interface Notice {
  box: HTMLElement;
  sync: (game: FailedGameSaveView) => void;
}

const shown = new Map<number, Notice>();

function open(id: number): Notice {
  const send = (op: FailedGameCommand) => run({ type: "FailedGame", id, op });
  const saveAs = primaryButton(product("failedGameSaveAs"), async () => {
    const r = await send({ type: "ChooseAndSave" });
    if (r?.type === "NeedsOverwriteConfirmation" && await confirm(t("LizzieFrame.warning"), t("LizzieFrame.prompt.sgfExists"))) {
      await send({ type: "SaveTo", path: r.path });
    }
  });
  saveAs.dataset.key = "game.failedSaveAs";
  const giveUp = async () => {
    if (saveAs.disabled) return;
    const text = document.createElement("div");
    text.textContent = product("failedGameDiscardText");
    if (await ask(product("failedGameDiscardTitle"), text, product("failedGameDiscard"), product("failedGameKeep"), true)) await send({ type: "Discard" });
  };
  const discard = button(product("failedGameDiscard"), () => void giveUp());
  discard.dataset.key = "game.failedDiscard";

  const box = toolWindow("match-notice game-failed-save", product("failedGameTitle"), "game.failedClose", () => void giveUp());
  box.style.translate = `${(shown.size % 5) * -16}px ${(shown.size % 5) * -16}px`;
  dragBy(box.querySelector<HTMLElement>(".modal-title")!, box);
  // Return and Space press the focused button; the workbench's keys would take them.
  box.addEventListener("keydown", (e) => {
    if ((e.key === "Enter" || e.key === " ") && e.target instanceof HTMLButtonElement) e.stopPropagation();
  });
  const body = document.createElement("div");
  body.className = "modal-body";
  const intro = document.createElement("p");
  intro.textContent = product("failedGameText");
  const path = document.createElement("p");
  path.className = "game-failed-path";
  const reason = document.createElement("p");
  reason.setAttribute("role", "status");
  body.append(intro, path, reason);
  const buttons = document.createElement("div");
  buttons.className = "modal-buttons";
  buttons.append(...(cancelFirst ? [discard, saveAs] : [saveAs, discard]));
  box.append(body, buttons);
  document.body.append(box);
  focusFreeWindow(box, () => saveAs.focus());
  return {
    box,
    sync: (game) => {
      path.textContent = game.path;
      const text = product("failedGameReason", messageText(game.reason));
      if (reason.textContent !== text) reason.textContent = text;
      saveAs.disabled = discard.disabled = game.saving;
    },
  };
}

registerViewHandler((view) => {
  const games = view.failed_game_saves;
  for (const [id, notice] of shown) {
    if (games.some((game) => game.id === id)) continue;
    notice.box.remove();
    shown.delete(id);
  }
  for (const game of games) {
    const notice = shown.get(game.id) ?? open(game.id);
    shown.set(game.id, notice);
    notice.sync(game);
  }
});
