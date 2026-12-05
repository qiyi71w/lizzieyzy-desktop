// 禁手点 on the board: the core lists them for the position shown (有禁手, Black to play); the
// board paints a translucent red square on each, and hovering one says what playing there would
// be (replay and editing) or that Black cannot play there (a game, where the click is refused).
import type { ForbiddenKind, ForbiddenPoint, Point } from "../contract/generated";
import { product, registerProduct } from "../i18n";
import "./forbidden.css";

registerProduct({
  ZhCn: {
    forbiddenDoubleThree: "黑方下在这里是禁手（三三）",
    forbiddenDoubleFour: "黑方下在这里是禁手（四四）",
    forbiddenOverline: "黑方下在这里是禁手（长连）",
    forbiddenRefusedDoubleThree: "黑方不能下在这里：禁手（三三）",
    forbiddenRefusedDoubleFour: "黑方不能下在这里：禁手（四四）",
    forbiddenRefusedOverline: "黑方不能下在这里：禁手（长连）",
  },
  ZhTw: {
    forbiddenDoubleThree: "黑方下在這裡是禁手（三三）",
    forbiddenDoubleFour: "黑方下在這裡是禁手（四四）",
    forbiddenOverline: "黑方下在這裡是禁手（長連）",
    forbiddenRefusedDoubleThree: "黑方不能下在這裡：禁手（三三）",
    forbiddenRefusedDoubleFour: "黑方不能下在這裡：禁手（四四）",
    forbiddenRefusedOverline: "黑方不能下在這裡：禁手（長連）",
  },
  EnUs: {
    forbiddenDoubleThree: "A forbidden move for Black here (double three)",
    forbiddenDoubleFour: "A forbidden move for Black here (double four)",
    forbiddenOverline: "A forbidden move for Black here (overline)",
    forbiddenRefusedDoubleThree: "Black cannot play here: forbidden move (double three)",
    forbiddenRefusedDoubleFour: "Black cannot play here: forbidden move (double four)",
    forbiddenRefusedOverline: "Black cannot play here: forbidden move (overline)",
  },
  JaJp: {
    forbiddenDoubleThree: "黒がここに打つと禁手です（三三）",
    forbiddenDoubleFour: "黒がここに打つと禁手です（四四）",
    forbiddenOverline: "黒がここに打つと禁手です（長連）",
    forbiddenRefusedDoubleThree: "黒はここに打てません：禁手（三三）",
    forbiddenRefusedDoubleFour: "黒はここに打てません：禁手（四四）",
    forbiddenRefusedOverline: "黒はここに打てません：禁手（長連）",
  },
  KoKr: {
    forbiddenDoubleThree: "흑이 여기에 두면 금수입니다(삼삼)",
    forbiddenDoubleFour: "흑이 여기에 두면 금수입니다(사사)",
    forbiddenOverline: "흑이 여기에 두면 금수입니다(장목)",
    forbiddenRefusedDoubleThree: "흑은 여기에 둘 수 없습니다: 금수(삼삼)",
    forbiddenRefusedDoubleFour: "흑은 여기에 둘 수 없습니다: 금수(사사)",
    forbiddenRefusedOverline: "흑은 여기에 둘 수 없습니다: 금수(장목)",
  },
  // A non-breaking hyphen (U+2011) keeps a wrapped tip from splitting the kind's name.
  ThTh: {
    forbiddenDoubleThree: "ถ้าฝ่ายดำเดินตรงนี้จะเป็นตาต้องห้าม (สาม\u2011สาม)",
    forbiddenDoubleFour: "ถ้าฝ่ายดำเดินตรงนี้จะเป็นตาต้องห้าม (สี่\u2011สี่)",
    forbiddenOverline: "ถ้าฝ่ายดำเดินตรงนี้จะเป็นตาต้องห้าม (เรียงเกินห้า)",
    forbiddenRefusedDoubleThree: "ฝ่ายดำเดินตรงนี้ไม่ได้: ตาต้องห้าม (สาม\u2011สาม)",
    forbiddenRefusedDoubleFour: "ฝ่ายดำเดินตรงนี้ไม่ได้: ตาต้องห้าม (สี่\u2011สี่)",
    forbiddenRefusedOverline: "ฝ่ายดำเดินตรงนี้ไม่ได้: ตาต้องห้าม (เรียงเกินห้า)",
  },
});

/** What playing at a 禁手点 of this kind would be, or (`refused`: in a game, where the click does
 *  not play) that Black cannot play there. */
export function forbiddenText(kind: ForbiddenKind, refused = false): string {
  return product(`forbidden${refused ? "Refused" : ""}${kind}`);
}

/** The 禁手点 the board shows at `point`, or null. */
export function forbiddenAt(points: ForbiddenPoint[], point: Point | null): ForbiddenPoint | null {
  return point ? points.find((f) => f.point.x === point.x && f.point.y === point.y) ?? null : null;
}

/** A hover tip on a board: its text and the intersection it explains, in `host` coordinates,
 *  with the half-width of a grid square so it stays clear of the stone there. */
export interface BoardTip {
  text: string;
  x: number;
  y: number;
  clear: number;
}

/** A tip as shown, for the acceptance probe: its text and client box. */
export interface ShownTip {
  text: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** The tip element `host` shows (created on first use), placed below and right of the
 *  intersection, or flipped left or up where the host's edge would cut it; hidden for null. */
export function showBoardTip(host: HTMLElement, tip: BoardTip | null): ShownTip | null {
  let el = host.querySelector<HTMLElement>(":scope > .board-tip");
  if (!tip) {
    el?.remove();
    return null;
  }
  if (!el) {
    el = document.createElement("div");
    el.className = "board-tip";
    el.setAttribute("role", "tooltip");
    host.append(el);
  }
  if (el.textContent !== tip.text) el.textContent = tip.text;
  const w = el.offsetWidth, h = el.offsetHeight;
  const W = host.clientWidth, H = host.clientHeight;
  let left = tip.x + tip.clear, top = tip.y + tip.clear;
  if (left + w > W - 4) left = Math.max(4, tip.x - tip.clear - w);
  if (top + h > H - 4) top = Math.max(4, tip.y - tip.clear - h);
  el.style.left = `${Math.round(left)}px`;
  el.style.top = `${Math.round(top)}px`;
  const r = el.getBoundingClientRect();
  return { text: tip.text, x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) };
}
