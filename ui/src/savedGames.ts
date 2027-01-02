// Where the games saved automatically go (Rust's GameFoldersView), as the switches that turn the
// saving on say it.
import type { GameFoldersView } from "./contract/generated";
import { state } from "./app";
import { product, registerProduct } from "./i18n";

registerProduct({
  ZhCn: { savedGamesIn: "保存到 {0}", savedGamesContribution: "观看过并已下完的棋谱保存到 {0}", savedGamesAnalysis: "棋谱已有文件时保存到同一文件夹，否则保存到 {0}" },
  ZhTw: { savedGamesIn: "儲存到 {0}", savedGamesContribution: "觀看過並已下完的棋譜儲存到 {0}", savedGamesAnalysis: "棋譜已有檔案時儲存到同一資料夾，否則儲存到 {0}" },
  EnUs: { savedGamesIn: "Saved to {0}", savedGamesContribution: "Finished games you watched are saved to {0}", savedGamesAnalysis: "Saved beside the game's own file. A game without a file is saved to {0}" },
  JaJp: { savedGamesIn: "保存先: {0}", savedGamesContribution: "観戦して終局した棋譜を {0} に保存", savedGamesAnalysis: "棋譜にファイルがあれば同じフォルダーに、なければ {0} に保存" },
  KoKr: { savedGamesIn: "저장 위치: {0}", savedGamesContribution: "관전하여 끝난 대국을 {0}에 저장", savedGamesAnalysis: "기보 파일이 있으면 같은 폴더에, 없으면 {0}에 저장" },
  ThTh: { savedGamesIn: "บันทึกไว้ที่ {0}", savedGamesContribution: "เกมที่ดูและจบแล้วจะบันทึกไว้ที่ {0}", savedGamesAnalysis: "บันทึกไว้ในโฟลเดอร์เดียวกับไฟล์ของเกม หากไม่มีไฟล์จะบันทึกไว้ที่ {0}" },
});

const TEXT: Record<keyof GameFoldersView, string> = {
  play: "savedGamesIn",
  engine_match: "savedGamesIn",
  analysis: "savedGamesAnalysis",
  contribution: "savedGamesContribution",
};

export function savedGamesText(kind: keyof GameFoldersView): string {
  const folder = state.view?.game_folders[kind];
  return folder ? product(TEXT[kind], folder) : "";
}
