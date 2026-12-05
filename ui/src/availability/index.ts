// The 功能可用性表 for the open record: why a function cannot be used on it now, and the message a
// shortcut or an opener gives instead of acting, as the core's refusal would.
import { state } from "../app";
import { message } from "../dialogs";
import { product, t } from "../i18n";
import { unavailableReason, type UnavailableReason } from "./table";
import "./text";

/** Why function `id` cannot be used on the open record, or null. */
export function gameTypeReason(id: string): UnavailableReason | null {
  return unavailableReason(id, state.view?.document.game_type);
}

/** A shortcut or an opener reaching function `id` the open record cannot use: says why and returns
 *  true; false when it can be used. */
export function refuseUnavailable(id: string): boolean {
  const reason = gameTypeReason(id);
  if (!reason) return false;
  void message(t("Message.title"), product(reason.key), "warning");
  return true;
}
