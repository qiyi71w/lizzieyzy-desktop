// GTP 控制台 window (GtpConsolePane.java:85-177, 232-243, 293-319): the engines' protocol text in
// colour, bounded as Java bounds it, over a command row: the GTP> field, 发送, 清空 and the engine's
// 常用命令. The window reads the console lines from the core and keeps them while it is hidden;
// the main window sends the language, the type size and the command list, and runs each command
// sent from here, so the core's refusals and a modal dialog in the main window apply as before.
import { emitTo, listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { frameReport, mountProductBar } from "../chrome/windowBar";
import { engineConsole, onConsole } from "../contract/client";
import type { ConsoleLineView } from "../contract/generated";
import { applyTypeSizes } from "../design/theme";
import { errorText } from "../errorText";
import { setLanguage, t } from "../i18n";
import { CONSOLE_DATA_EVENT, CONSOLE_INPUT_EVENT, type ConsoleData, type ConsoleInput } from "./consoleModel";
import "../design/window";
import "./console.css";

/** Java keeps the last 15000 characters once the text passes 30000. */
const KEEP = 15000;
const LIMIT = 30000;

const send = (input: ConsoleInput) => void emitTo("main", CONSOLE_INPUT_EVENT, input);

export function bootGtpConsole(): void {
  // The protocol text is a dark console surface in either mode: its tokens are the dark set's.
  const output = document.createElement("pre");
  output.className = "gtp-output";
  output.tabIndex = 0;
  output.dataset.theme = "dark";
  output.dataset.key = "gtp.output";
  const command = document.createElement("input");
  command.type = "text";
  command.dataset.key = "gtp.command";
  command.spellcheck = false;
  command.autocomplete = "off";
  const prompt = document.createElement("label");
  prompt.className = "gtp-prompt";
  prompt.append("GTP>", command);
  const sendButton = document.createElement("button");
  sendButton.dataset.key = "gtp.send";
  const clear = document.createElement("button");
  clear.dataset.key = "gtp.clear";
  const commands = document.createElement("select");
  commands.dataset.key = "gtp.commands";
  const row = document.createElement("div");
  row.className = "gtp-row";
  row.append(prompt, sendButton, clear, commands);
  const bar = document.createElement("div");
  const content = document.createElement("main");
  content.append(output, row);
  document.body.append(bar, content);

  let sequence = 0;
  let chars = 0;
  let known: string[] = [];
  /** Lines that arrive while the history is being read. */
  let pending: ConsoleLineView[] | null = [];
  /** Only builds with the acceptance channel send `acceptance-probe`: until one arrives the
   *  window reports nothing. */
  let probed = false;

  const report = () => {
    if (!probed) return;
    send({
      type: "report",
      report: {
        width: window.innerWidth,
        height: window.innerHeight,
        frame: frameReport(),
        tail: (output.textContent ?? "").slice(-600),
        lines: output.childElementCount,
        command: command.value,
        commands: [...commands.options].slice(1).map((o) => o.value),
        focused: (document.activeElement as HTMLElement | null)?.dataset.key ?? null,
        controls: [...bar.querySelectorAll<HTMLButtonElement>("button[data-key]"), output, command, sendButton, clear, commands].map((el) => {
          const r = el.getBoundingClientRect();
          const text = el === commands ? commands.selectedOptions[0]?.text ?? "" : el === output ? "" : el.textContent ?? "";
          return { key: el.dataset.key ?? "", text, x: r.x, y: r.y, width: r.width, height: r.height };
        }),
      },
    });
  };

  const append = (lines: ConsoleLineView[]) => {
    for (const line of lines) {
      if (line.seq <= sequence) continue;
      sequence = line.seq;
      const text = (line.kind === "Sent" ? `${line.engine}> ${line.text}` : line.kind === "Output" ? ` ${line.text}` : line.text) + "\n";
      const span = document.createElement("span");
      span.className = `gtp-line-${line.kind.toLowerCase()}`;
      span.textContent = text;
      output.append(span);
      chars += text.length;
    }
    if (chars > LIMIT) {
      let remove = chars - KEEP;
      while (remove > 0 && output.firstChild) {
        const node = output.firstChild;
        const length = node.textContent?.length ?? 0;
        if (length <= remove) { node.remove(); remove -= length; chars -= length; }
        else { node.textContent = node.textContent!.slice(remove); chars -= remove; remove = 0; }
      }
    }
    output.scrollTop = output.scrollHeight;
    report();
  };

  const fillCommands = () => {
    commands.replaceChildren(new Option(t("GtpConsolePane.commands"), ""));
    for (const text of known) commands.add(new Option(text, text));
  };
  const submit = () => {
    const text = command.value.trim();
    command.focus();
    if (!text) return;
    command.value = "";
    send({ type: "send", command: text });
    report();
  };
  command.onkeydown = (event) => {
    if (event.key === "Enter") { event.preventDefault(); submit(); }
  };
  // Java's buttons never take the keyboard: after either the command field has it again.
  sendButton.onclick = submit;
  clear.onclick = () => { output.replaceChildren(); chars = 0; command.focus(); report(); };
  commands.onfocus = fillCommands;
  commands.onchange = () => { command.value = commands.value; command.focus(); report(); };
  // Escape hides the console from any of its controls, the command field included.
  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    send({ type: "hide" });
  }, true);
  window.addEventListener("resize", report);
  void listen("acceptance-probe", () => {
    probed = true;
    report();
  });

  const self = getCurrentWebviewWindow();
  void self.listen<ConsoleData>(CONSOLE_DATA_EVENT, (e) => {
    const data = e.payload;
    if (data.type === "focus") {
      command.focus();
    } else {
      setLanguage(data.view.language);
      applyTypeSizes(data.view.frameFontSize);
      if (!bar.hasChildNodes()) void mountProductBar(bar, t("GtpConsolePane.title")).then(report);
      command.setAttribute("aria-label", `${t("GtpConsolePane.title")} - ${t("GtpConsolePane.send")}`);
      output.setAttribute("aria-label", t("GtpConsolePane.title"));
      sendButton.textContent = t("GtpConsolePane.send");
      clear.textContent = t("GtpConsolePane.clear");
      commands.setAttribute("aria-label", t("GtpConsolePane.commands"));
      known = data.view.commands;
      // An open list keeps its entries until it is opened again.
      if (document.activeElement !== commands) fillCommands();
    }
    report();
  }).then(() => send({ type: "ready" }));

  // Listen before reading the history; merge by sequence so no line is lost or shown twice.
  void (async () => {
    try {
      await onConsole((lines) => { if (pending) pending.push(...lines); else append(lines); });
      const history = await engineConsole(0);
      const buffered = pending ?? [];
      pending = null;
      append([...history, ...buffered].sort((a, b) => a.seq - b.seq));
    } catch (error) {
      pending = null;
      const span = document.createElement("span");
      span.className = "gtp-line-error";
      span.textContent = `${errorText(error)}\n`;
      output.append(span);
    }
  })();
  command.focus();
}
