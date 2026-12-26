/** Controls that keep their own editing keys, including the system's Paste action. */
export function textTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable || target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return true;
  return target instanceof HTMLInputElement && target.type !== "checkbox";
}

/** macos_paste asks only the key window. Returning the action to AppKit preserves
 *  native selection, undo, numeric editing and the normal paste event in a field. */
export function bindSystemPaste(blocked: () => boolean, paste: () => void): void {
  document.addEventListener("workbench-paste", event => {
    const target = document.activeElement;
    const focused = document.hasFocus();
    if (focused && textTarget(target)) return;
    event.preventDefault();
    if (focused && !blocked() && !target?.closest("[inert]")) paste();
  });
}

/** The menu owns the unmodified Cmd+V chord, even if WebKit also delivers keydown. */
export function systemPasteKey(e: KeyboardEvent): boolean {
  return e.metaKey && !e.altKey && !e.shiftKey && !e.ctrlKey && (e.code === "KeyV" || e.key.toUpperCase() === "V")
    && navigator.userAgent.includes("Mac OS");
}
