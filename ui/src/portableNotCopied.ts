// After the portable program's first-start copy, once the main window is open: the entries of
// the installed program's folders the copy did not bring (links, and what the 0.1.0 data
// migration left in Roaming), once and only when there are some (portableNotCopiedText.ts). A
// start-up notice: the first-use guide waits until it is closed (startNotices.ts).
import { registerViewHandler } from "./app";
import { message } from "./dialogs";
import { notCopiedNotice } from "./portableNotCopiedText";
import { startNotice } from "./startNotices";
import "./portableNotCopied.css";

registerViewHandler((view) => {
  const notice = notCopiedNotice(view.portable_not_copied);
  if (!notice) return;
  const body = document.createElement("div");
  body.className = "not-copied";
  const intro = document.createElement("p");
  intro.textContent = notice.intro;
  const list = document.createElement("ul");
  list.className = "not-copied-list";
  for (const line of notice.lines) {
    const item = document.createElement("li");
    item.textContent = line;
    list.append(item);
  }
  body.append(intro, list);
  startNotice(message(notice.title, body, "info"));
});
