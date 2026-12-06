// Which board synchronization tool the workbench offers. The core's view names the platform's
// tool (readboard.kind): 棋盘同步工具 on Windows, 棋盘同步工具(简易版) on macOS and Linux. Its
// entries (同步 menu, the bottom bar's 同步 popup, function search) and Alt+O follow that kind;
// the other tool's entries are not shown. Kept free of the DOM so the rules can be tested.
import type { HelperKind } from "../contract/generated.ts";

/** The function (catalog and menu id) that opens each tool. */
export const TOOL_ENTRY: Record<HelperKind, string> = {
  // Menu.readBoard / BottomToolbar.syncBoard (Java Menu.java, BottomToolbar.java).
  Native: "sync.board",
  // Menu.readBoardJava / BottomToolbar.syncBoardJava (Java f718484e Menu.java:4119-4128,
  // BottomToolbar.java:1143-1152).
  Simplified: "menu.readBoardJava",
};

/** Menu `when` conditions of the two tools' items. */
const TOOL_WHEN: Record<string, HelperKind> = { readBoard: "Native", readBoardJava: "Simplified" };

/** A menu item's `when` that names a tool: whether it is shown for `kind`; null for any other
 *  condition. */
export function toolWhen(when: string | undefined, kind: HelperKind | null): boolean | null {
  const tool = when === undefined ? undefined : TOOL_WHEN[when];
  return tool === undefined ? null : tool === kind;
}

/** Whether function search lists `id` for `kind`: a tool's entry only for its own platform, every
 *  other function always. */
export function toolEntryOffered(id: string, kind: HelperKind | null): boolean {
  const owner = (Object.keys(TOOL_ENTRY) as HelperKind[]).find((k) => TOOL_ENTRY[k] === id);
  return owner === undefined || owner === kind;
}

/** What Alt+O opens: the platform's tool, none without one. */
export function toolShortcut(kind: HelperKind | null): string | null {
  return kind === null ? null : TOOL_ENTRY[kind];
}
