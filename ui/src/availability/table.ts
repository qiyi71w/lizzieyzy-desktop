// 功能可用性表 as the UI reads it: the core's table (crates/lizzie-core/src/availability.rs, in the
// generated contract) looked up by function id. The menus, toolbars, shortcuts and function search
// take a feature's unavailable reason from here only; the core refuses the same commands with the
// same reason.
import { FEATURE_AVAILABILITY, type GameType } from "../contract/generated.ts";

/** A product message key saying why a function is unavailable. */
export interface UnavailableReason {
  key: string;
  product: true;
}

const BY_FUNCTION = new Map<string, Readonly<Partial<Record<GameType, string>>>>(
  FEATURE_AVAILABILITY.flatMap((row) => row.functions.map((id) => [id, row.unavailable] as const)),
);

/** Why function `id` (a menu item's Java action id or resource key, a toolbar control's or a
 *  function search target's id) cannot be used on a record of `gameType`; null when it can, or
 *  while no record is known. */
export function unavailableReason(id: string, gameType: GameType | undefined): UnavailableReason | null {
  const key = gameType && BY_FUNCTION.get(id)?.[gameType];
  return key ? { key, product: true } : null;
}

/** The reason keys the core refuses commands with (`product.` + a reason key). */
export function isUnavailableRefusal(messageKey: string): boolean {
  const key = messageKey.startsWith("product.") ? messageKey.slice("product.".length) : null;
  return key !== null && FEATURE_AVAILABILITY.some((row) => Object.values(row.unavailable).includes(key));
}
