// 综合设置's settings that only one 棋类 uses: each stays shown and editable (settings are global
// preferences, not part of a record), its name followed by the neutral tag 「仅围棋」 or
// 「仅五子棋」.
import type { GameType } from "../contract/generated";
import { product } from "../i18n/index.ts";
import "./text.ts";

/** The settings (their `data-setting-target`: a row, or a group's title) only one 棋类 uses. */
export const SETTING_GAME_TYPES: Readonly<Record<string, GameType>> = {
  // 读取棋谱贴目: Gomoku has no komi.
  "config.kifu.read-komi": "Go",
  // 变化图中去掉死子: Gomoku removes no stones.
  "config.pv.remove-dead": "Go",
  // 错误节点 同时考虑胜率与目数, 目数曲线颜色: Gomoku has no score lead.
  "config.theme.score-blunders": "Go",
  "config.theme.score-color": "Go",
  // 开局库: only a Gomoku game starts from one.
  "config.play.opening-library": "Gomoku",
};

const TAGS: Record<GameType, string> = { Go: "goOnlyTag", Gomoku: "gomokuOnlyTag" };

/** Puts the tag after the name of every such setting row, or group title, under `root`. */
export function tagGameTypeSettings(root: ParentNode): void {
  for (const [target, gameType] of Object.entries(SETTING_GAME_TYPES)) {
    for (const name of root.querySelectorAll(`[data-setting-target="${target}"] .ds-row-title, .ds-group-title[data-setting-target="${target}"]`)) {
      const tag = document.createElement("span");
      tag.className = "setup-tag game-type-tag";
      tag.dataset.gameType = gameType;
      tag.textContent = product(TAGS[gameType]);
      // The space keeps the tag a word of its own in the row's accessible name.
      name.append(" ", tag);
    }
  }
}
