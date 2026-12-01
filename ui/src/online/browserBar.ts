// The 弈客 web window's toolbar webview (BrowserFrame.java:286-445): the window bar as the window's
// title bar (as on the main window), then the strip of 后退, the address field, 加载 and 停止同步,
// above the remote 弈客 page. The page lives in its own webview; this strip only reports the
// requests to the main window, which loads the page and starts or stops the follow.
import { emitTo, listen } from "@tauri-apps/api/event";
import { mountWindowBar, setWindowTitle } from "../chrome/windowBar";
import { icon } from "../design/icons";
import { setLanguage, t } from "../i18n";
import { BAR_ADDRESS_EVENT, BAR_DATA_EVENT, BAR_INPUT_EVENT, type BarInput, type BarPayload } from "./model";
import "../design/window";
import "./bar.css";

export function bootYikeBar(): void {
  const send = (input: BarInput) => void emitTo("main", BAR_INPUT_EVENT, input);

  const windowBar = document.createElement("div");
  windowBar.className = "window-bar";
  const tools = document.createElement("div");
  tools.className = "yb-tools";

  const back = document.createElement("button");
  back.type = "button";
  back.id = "yb-back";
  back.dataset.key = "yikeBrowser.back";
  back.append(icon("back"));
  // setFocusable(false): the address field keeps the focus.
  back.tabIndex = -1;
  back.onmousedown = (e) => e.preventDefault();
  back.onclick = () => send({ type: "back" });

  const address = document.createElement("input");
  address.type = "text";
  address.id = "yb-address";
  address.dataset.key = "yikeBrowser.address";
  address.spellcheck = false;
  // The page's start address until the first address change arrives.
  address.value = new URLSearchParams(location.search).get("url") ?? "";

  // makeLabelButton: self-drawn label buttons, outside the focus cycle.
  const labelButton = (key: string) => {
    const b = document.createElement("span");
    b.className = "yb-label";
    b.dataset.key = `yikeBrowser.${key}`;
    b.setAttribute("role", "button");
    return b;
  };
  const load = labelButton("load");
  const stop = labelButton("stop");
  // 加载: startYikeSync(addr, true) then loadURL(addr).
  load.onclick = () => send({ type: "load", url: address.value, enter: false });
  stop.onclick = () => send({ type: "stop" });
  // Enter: loadURL(addr) then startYikeSync(addr, true). Java's action listener loads the address
  // a second time on the same Enter; one load is enough.
  address.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing) {
      e.preventDefault();
      send({ type: "load", url: address.value, enter: true });
    }
  });
  address.addEventListener("input", () => send({ type: "report", address: address.value }));

  const labels = () => {
    load.textContent = t("LizzieFrame.onLoad");
    stop.textContent = t("LizzieFrame.stopSync");
  };
  labels();
  tools.append(back, address, load, stop);
  document.body.append(windowBar, tools);
  // A new window's initial focus owner (BrowserFrame: the address field is the first focusable).
  address.focus();
  document.addEventListener("contextmenu", (e) => {
    if (e.target !== address) e.preventDefault();
  });

  // The window bar takes the interface language of the first payload (its buttons' names), then
  // each payload's title: the base title, and the follow's status after it.
  let mounted: Promise<void> | null = null;
  void listen<BarPayload>(BAR_DATA_EVENT, (e) => {
    const { language, title } = e.payload;
    setLanguage(language);
    labels();
    mounted ??= mountWindowBar(windowBar, { toBottom: false });
    void mounted.then(() => setWindowTitle({ text: title, game: { players: [title], result: "", file: "", fileLeftOut: false }, detail: [] }));
  });
  // onAddressChange: the field shows the page's address, hash routes included.
  void listen<{ url: string }>(BAR_ADDRESS_EVENT, (e) => {
    address.value = e.payload.url;
    send({ type: "report", address: address.value });
  }).then(() => send({ type: "ready" }));

  // Only builds with the acceptance channel send `acceptance-probe`: from then on the window bar
  // reports its state as drawn, again whenever it changes.
  let probing = false;
  const frame = () => {
    if (!probing) return;
    const buttons = [...windowBar.querySelectorAll<HTMLElement>(".window-buttons button")].map((b) => {
      const r = b.getBoundingClientRect();
      return { key: b.dataset.key ?? "", title: b.title, x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) };
    });
    send({ type: "frame", frame: { maximized: document.documentElement.hasAttribute("data-maximized"), buttons } });
  };
  new MutationObserver(frame).observe(document.documentElement, { attributes: true, attributeFilter: ["data-maximized", "title"], subtree: true });
  void listen("acceptance-probe", () => {
    probing = true;
    frame();
  });
}
