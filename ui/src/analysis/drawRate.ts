// 和棋率 (GLOSSARY.md): the chance a Gomoku or Caro engine gives the position of ending in a draw.
// The panels that show Go's score lead show it in the lead's place; its name is the same in each.
import { product, registerProduct } from "../i18n";

registerProduct({
  ZhCn: { drawRate: "和棋率" },
  ZhTw: { drawRate: "和棋率" },
  EnUs: { drawRate: "Draw rate" },
  JaJp: { drawRate: "引き分け率" },
  KoKr: { drawRate: "무승부율" },
  ThTh: { drawRate: "อัตราเสมอ" },
});

/** 和棋率, the draw rate's name. */
export function drawRateName(): string {
  return product("drawRate");
}

/** A draw rate (0–100) at one decimal with its unit: "18.0%". */
export function drawRateText(rate: number): string {
  return `${rate.toFixed(1)}%`;
}
