// 网络设置's GitHub download accelerator as entered, checked the way the core checks it
// (`resources::github_accelerator`), so 保存设置 can say why before sending it.

/** What the core saves for `input`: "" for none, the address ending in `/`, or null when it is
 *  refused. Leading and trailing spaces, tabs and line breaks are dropped; the rest must start
 *  with `https://`, name a host right after it with no user name or password (no `@` before the
 *  first `/` after it), and hold only visible ASCII characters with no `\`, `?` or `#`. */
export function githubAccelerator(input: string): string | null {
  const text = input.replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, "");
  if (text === "") return "";
  if (!text.startsWith("https://") || !/^[\x21-\x7e]+$/.test(text) || /[\\?#]/.test(text)) return null;
  const rest = text.slice("https://".length);
  if (rest === "" || rest.startsWith("/") || rest.split("/")[0].includes("@")) return null;
  try {
    if (new URL(text).hostname === "") return null;
  } catch {
    return null;
  }
  return text.endsWith("/") ? text : `${text}/`;
}
