// The keys of a message / confirm dialog (dialogs.ts `show`), apart from the DOM so the rule can be
// checked on its own. While an input method composes (a name typed in Chinese), Enter commits the
// text and Escape cancels the composition: the dialog leaves both alone. WebView2 marks these keys
// `isComposing`; WKWebView sends them as keyCode 229 ("Process") without that flag.

/** What a key does in the dialog: `dismiss` answers as the close box does, `primary` chooses the
 *  primary button (Enter outside a button and a folded detail's summary), `cycle` moves the focus
 *  (Tab); null leaves the key to the focused control. */
export function dialogKey(e: { key: string; isComposing: boolean; keyCode: number; onButton: boolean }): "dismiss" | "primary" | "cycle" | null {
  if (e.isComposing || e.keyCode === 229) return null;
  if (e.key === "Escape") return "dismiss";
  if (e.key === "Enter" && !e.onButton) return "primary";
  if (e.key === "Tab") return "cycle";
  return null;
}
