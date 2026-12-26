// Opt-in acceptance report. Follow the actual frame, including async mounts and tool
// windows that are hidden or destroyed before the next main-page probe.
(() => {
  const visible = (element) => {
    const r = element.getBoundingClientRect();
    if (!r.width || !r.height || r.bottom <= 0 || r.right <= 0 || r.top >= innerHeight || r.left >= innerWidth) return false;
    for (let node = element; node; node = node.parentElement) {
      const style = getComputedStyle(node);
      if (style.visibility !== "visible" || Number(style.opacity) === 0) return false;
    }
    return true;
  };
  const main = window.__TAURI_INTERNALS__.metadata.currentWindow.label === "main";
  const own = (el) => !(main && el.closest(".ts-panel")); // in-page fallback panel
  let previous, scheduled = false;
  function measure() {
    scheduled = false;
    const bars = [...document.querySelectorAll("#menubar, .window-bar")].filter(own).filter(visible);
    const controls = [...document.querySelectorAll(".window-buttons button, [data-key='window.maximize']")]
      .filter(own).filter(visible).sort((a, b) => a.getBoundingClientRect().left - b.getBoundingClientRect().left);
    const keys = (leading) => controls.filter((el) => !!el.closest(".leading") === leading)
      .map((el) => el.disabled || !bars[0]?.contains(el) ? null : el.dataset.key);
    const frameProbe = {
      bars: bars.length, barHeight: bars[0]?.getBoundingClientRect().height ?? 0,
      leading: keys(true), trailing: keys(false),
      maximize: controls.some((el) => el.dataset.key === "window.maximize" || el.classList.contains("maximize")),
      edges: !!document.querySelector(".window-edge"),
    };
    if (window.__TAURI_INTERNALS__.metadata.currentWindow.label === "tsumego-tool") return frameProbe;
    const value = JSON.stringify(frameProbe);
    if (value === previous) return;
    previous = value;
    void window.__TAURI_INTERNALS__.invoke("acceptance_ui_report", { report: { frameProbe } });
  }
  // The isolated panel cannot send application reports. The shell reads it after layout.
  if (window.__TAURI_INTERNALS__.metadata.currentWindow.label === "tsumego-tool") return measure();
  function schedule() {
    if (!scheduled) requestAnimationFrame(measure);
    scheduled = true;
  }
  new MutationObserver(schedule).observe(document.documentElement, {
    childList: true, subtree: true, attributes: true, attributeFilter: ["hidden", "class", "style", "disabled", "data-key"],
  });
  addEventListener("resize", schedule);
  schedule();
})();
