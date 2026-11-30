// 链接 tab of the 在线棋谱 window (OnlineDialog.java:262-420): what the tab follows, then one group
// of rows, the 链接 field (the clipboard's text on every 打开在线链接, all selected when focused)
// under its name and 刷新 seconds (digits only, 1 by default); a rejected link marks the field and
// says 无效的链接 under the name. 打开 (Enter anywhere on the tab) follows the link, 中断 stops the
// follow; either steps the window aside for the board. The fields and the error keep their state
// between openings like the Java dialog's. The main window turns the tab's input into commands and
// tells it of a rejected link (the core's dialog_error).
import { emitTo } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { digitsOnly, fieldValue } from "../display/dialogs";
import { button, footer, groupTitle, primaryButton, row } from "../engine/controls";
import { registerProduct, product, setLanguage, t } from "../i18n";
import { probeGate } from "../foxkifu/window";
import { LINK_DATA_EVENT, LINK_INPUT_EVENT, type LinkInput, type LinkPayload, type LinkReport } from "./model";
import type { OnlinePage, PageHost } from "./page";
import "./online.css";

registerProduct({
  ZhCn: {
    linkTitle: "打开在线链接",
    linkNote: "支持弈客直播和对局室、野狐和腾讯的分享链接、OGS 对局，以及直接指向 SGF 文件的链接。",
    linkRefreshNote: "跟随直播时取新棋步的间隔；留空按 10 秒",
    linkOpen: "打开",
  },
  ZhTw: {
    linkTitle: "開啟線上連結",
    linkNote: "支援弈客直播和對局室、野狐和騰訊的分享連結、OGS 對局，以及直接指向 SGF 檔案的連結。",
    linkRefreshNote: "跟隨直播時取得新棋步的間隔；留空按 10 秒",
    linkOpen: "開啟",
  },
  EnUs: {
    linkTitle: "Open from online",
    linkNote: "Yike live broadcasts and game rooms, Fox and Tencent share links, OGS games, and links straight to an SGF file.",
    linkRefreshNote: "How often a followed broadcast is checked for new moves; blank means 10 seconds",
    linkOpen: "Open",
  },
  JaJp: {
    linkTitle: "URLから開く",
    linkNote: "Yike のライブ中継と対局ルーム、野狐と Tencent の共有リンク、OGS の対局、SGF ファイルを直接指すリンクに対応します。",
    linkRefreshNote: "中継を追うときに新しい手を取りに行く間隔。空欄なら 10 秒",
    linkOpen: "開く",
  },
  KoKr: {
    linkTitle: "온라인에서 열기",
    linkNote: "Yike 생중계와 대국실, Fox와 Tencent 공유 링크, OGS 대국, SGF 파일을 바로 가리키는 링크를 열 수 있습니다.",
    linkRefreshNote: "생중계를 따라갈 때 새 수를 가져오는 간격. 비워 두면 10초",
    linkOpen: "열기",
  },
  ThTh: {
    linkTitle: "เปิดจากออนไลน์",
    linkNote: "รองรับการถ่ายทอดสดและห้องเกมของ Yike ลิงก์แชร์ของ Fox และ Tencent เกมของ OGS และลิงก์ที่ชี้ไปยังไฟล์ SGF โดยตรง",
    linkRefreshNote: "ระยะห่างในการดึงตาเดินใหม่ขณะติดตามการถ่ายทอดสด เว้นว่างไว้คือ 10 วินาที",
    linkOpen: "เปิด",
  },
});

export function mountLink(host: PageHost): OnlinePage {
  const self = getCurrentWebviewWindow();
  const emit = (input: LinkInput) => void emitTo("main", LINK_INPUT_EVENT, input);

  const form = document.createElement("div");
  form.className = "online-link";
  const heading = groupTitle(form, "", " ");
  const note = heading.nextElementSibling as HTMLElement;
  const url = document.createElement("input");
  url.type = "text";
  url.spellcheck = false;
  url.dataset.key = "OnlineDialog.url";
  url.addEventListener("focus", () => url.select());
  const refresh = document.createElement("input");
  refresh.type = "text";
  refresh.inputMode = "numeric";
  refresh.value = "1";
  refresh.dataset.key = "OnlineDialog.refresh";
  digitsOnly(refresh);
  const urlRow = row(form, "", "", url);
  urlRow.classList.add("online-url");
  const urlName = urlRow.querySelector<HTMLElement>(".ds-row-title")!;
  const error = document.createElement("span");
  error.className = "ds-row-sub online-error";
  error.dataset.key = "OnlineDialog.error";
  error.setAttribute("role", "alert");
  urlName.after(error);
  const refreshRow = row(form, "", " ", refresh, "");
  const refreshName = refreshRow.querySelector<HTMLElement>(".ds-row-title")!;
  const refreshNote = refreshRow.querySelector<HTMLElement>(".ds-row-sub")!;
  const refreshUnit = refreshRow.querySelector<HTMLElement>(".ds-row-unit")!;
  const open = primaryButton("", () => apply());
  open.dataset.key = "OnlineDialog.ok";
  const interrupt = button("", () => {
    // stopSync: the link field empties.
    url.value = "";
    report();
    emit({ type: "interrupt" });
  });
  interrupt.dataset.key = "OnlineDialog.interrupt";
  footer(form, { primary: open, others: [interrupt] });
  host.root.append(form);

  /** Whether 无效的链接 shows (OnlineDialog.errorShown). */
  let errorShown = false;
  let fill = -1;
  let rejected: number | null = null;

  const markError = () => {
    error.hidden = !errorShown;
    url.classList.toggle("invalid", errorShown);
    if (errorShown) url.setAttribute("aria-invalid", "true");
    else url.removeAttribute("aria-invalid");
    report();
  };
  // A rejected link's mark and reason go as soon as the link is edited.
  url.addEventListener("input", () => {
    if (errorShown) {
      errorShown = false;
      markError();
    } else report();
  });
  refresh.addEventListener("input", () => report());

  /** applyChange: the main window has the core read the link; a rejected one comes back. */
  const apply = () => {
    errorShown = false;
    markError();
    // Utils.txtFieldValue.
    emit({ type: "open", url: url.value, refresh: fieldValue(refresh) });
  };
  // getRootPane().setDefaultButton(okButton): Enter anywhere on the tab applies.
  form.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing) {
      e.preventDefault();
      apply();
    }
  });

  const render = (p: LinkPayload) => {
    setLanguage(p.language);
    heading.textContent = product("linkTitle");
    note.textContent = product("linkNote");
    urlName.textContent = t("OnlineDialog.title.url");
    url.placeholder = t("OnlineDialog.lblPrompt1.text");
    error.textContent = t("OnlineDialog.lblError.text");
    refreshName.textContent = t("OnlineDialog.title.refresh");
    refreshNote.textContent = product("linkRefreshNote");
    refreshUnit.textContent = t("OnlineDialog.title.refreshTime");
    open.textContent = product("linkOpen");
    interrupt.textContent = t("OnlineDialog.button.interrupt");
    if (p.fill.id !== fill) {
      fill = p.fill.id;
      url.value = p.fill.url;
    }
    // A rejection from before this page loaded is not shown.
    if (rejected !== null && p.rejected !== rejected) errorShown = true;
    rejected = p.rejected;
    markError();
  };

  // ---------------------------------------------------------------- report
  const probe = probeGate(() => report());
  let lastReport = "";
  function report(): void {
    if (!probe.on) return;
    const name = (e: Element) => (e instanceof HTMLElement && (e.dataset.key || e.id)) || e.tagName.toLowerCase();
    const targets = [...form.querySelectorAll<HTMLElement>("[data-key]")].map((e) => {
      const r = e.getBoundingClientRect();
      return {
        key: e.dataset.key!,
        text: e instanceof HTMLInputElement ? e.value : (e.textContent ?? ""),
        enabled: !(e instanceof HTMLButtonElement && e.disabled),
        x: Math.round(r.left + r.width / 2),
        y: Math.round(r.top + r.height / 2),
      };
    });
    const clipped = [...form.querySelectorAll<HTMLElement>(".ds-group-title, .ds-group-note, .ds-row-title, .ds-row-sub, .ds-row-unit, button")]
      .filter((e) => e.getClientRects().length > 0)
      .filter((e) => {
        const r = e.getBoundingClientRect();
        return e.scrollWidth > e.clientWidth + 1 || e.scrollHeight > e.clientHeight + 1 || r.right > window.innerWidth + 0.5 || r.bottom > window.innerHeight + 0.5;
      })
      .map((e) => `${name(e)}:${e.textContent ?? ""}`);
    const r: LinkReport = {
      url: url.value,
      refresh: refresh.value,
      error: !error.hidden,
      focus: document.activeElement ? name(document.activeElement) : "",
      clipped,
      targets,
    };
    const text = JSON.stringify(r);
    if (text === lastReport) return;
    lastReport = text;
    emit({ type: "report", report: r });
  }
  document.addEventListener("focusin", () => report());
  window.addEventListener("resize", () => report());

  void self.listen<LinkPayload>(LINK_DATA_EVENT, (e) => render(e.payload)).then(() => emit({ type: "ready" }));

  return {
    shown(focus) {
      report();
      if (focus) url.focus();
    },
  };
}
