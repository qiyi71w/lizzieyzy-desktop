// Acceptance builds only (`acceptance::page_errors`): counts what goes wrong in this page (its
// uncaught exceptions and unhandled promise rejections, and the command calls the core refused)
// and adds the counts to the page's own `ui` report as `pageErrors`. The report also gets
// `dialogChoices`: the labelled choices of the open dialogs (a radio's or check box's label),
// which have no automation key of their own, with their text, state and client box; and
// `appearance`: how the page is styled now (the colour mode, interface skin and mark palette on
// the root element, and the bars' colour they resolve to).
(function () {
  if (window.__LIZZIEYZY_PAGE_ERRORS__) return;
  const counts = { uncaught: 0, rejectedInvokes: 0, recent: [] };
  Object.defineProperty(window, "__LIZZIEYZY_PAGE_ERRORS__", { value: counts });
  const note = (kind, text) => {
    counts.recent.push({ kind, text: String(text).slice(0, 500) });
    if (counts.recent.length > 20) counts.recent.shift();
  };
  const reason = (e) => (e && (e.stack || e.message)) || e;
  window.addEventListener("error", (e) => {
    counts.uncaught += 1;
    note("uncaught exception", e.error ? reason(e.error) : e.message);
  });
  window.addEventListener("unhandledrejection", (e) => {
    counts.uncaught += 1;
    note("unhandled rejection", reason(e.reason));
  });
  const dialogChoices = () =>
    [...document.querySelectorAll(".modal-box:not([hidden]) label")]
      .map((label) => ({ label, r: label.getBoundingClientRect(), input: label.querySelector("input") }))
      .filter(({ r }) => r.width > 0 && r.height > 0)
      .map(({ label, r, input }) => ({
        text: (label.textContent || "").trim(),
        checked: input ? input.checked : null,
        x: Math.round(r.left + r.width / 2),
        y: Math.round(r.top + r.height / 2),
        w: Math.round(r.width),
        h: Math.round(r.height),
      }));
  const appearance = () => {
    const root = document.documentElement;
    return {
      theme: root.dataset.theme ?? null,
      skin: root.dataset.skin ?? null,
      marks: root.dataset.marks ?? null,
      chrome: getComputedStyle(root).getPropertyValue("--ds-chrome").trim(),
    };
  };
  // Tauri's IPC posts each call to ipc://localhost/<command> and answers a refusal (an unknown
  // command, arguments of the wrong shape, an error result) without `Tauri-Response: ok`.
  const IPC = "ipc://localhost/";
  const fetch = window.fetch.bind(window);
  window.fetch = function (input, init) {
    const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
    if (!url.startsWith(IPC)) return fetch(input, init);
    const command = decodeURIComponent(url.slice(IPC.length));
    if (command === "acceptance_ui_report" && init && typeof init.body === "string") {
      const payload = JSON.parse(init.body);
      payload.report = Object.assign({}, payload.report, {
        pageErrors: { uncaught: counts.uncaught, rejectedInvokes: counts.rejectedInvokes, recent: counts.recent.slice() },
        dialogChoices: dialogChoices(),
        appearance: appearance(),
      });
      init = Object.assign({}, init, { body: JSON.stringify(payload) });
    }
    return fetch(input, init).then((response) => {
      if (response.headers.get("Tauri-Response") !== "ok") {
        counts.rejectedInvokes += 1;
        response.clone().text().then(
          (text) => note("rejected invoke", `${command}: ${text}`),
          () => note("rejected invoke", command),
        );
      }
      return response;
    });
  };
})();
