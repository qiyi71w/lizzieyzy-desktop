// Only the main-window presentation lives here. Hiding leaves the session and its fields mounted.
let unpinnedHide: (() => void) | null = null;

/** Capture at press time. A subsequent recall, pin or session change supersedes this click. */
export function trialDismissal(): (() => void) | null {
  return unpinnedHide;
}

export function floatingPanel(panel: HTMLElement, grip: HTMLElement, pin: HTMLButtonElement, hide: HTMLButtonElement) {
  const main = document.getElementById("main")!;
  let pinned = true;
  let position: { x: number; y: number } | null = null;
  let drag: { id: number; dx: number; dy: number } | null = null;

  function place() {
    if (panel.hidden) return;
    const bounds = main.getBoundingClientRect();
    panel.style.maxHeight = `${bounds.height}px`;
    const x = position?.x ?? window.innerWidth - panel.offsetWidth - 6;
    const y = position?.y ?? bounds.top;
    panel.style.left = `${Math.max(0, Math.min(x, window.innerWidth - panel.offsetWidth))}px`;
    panel.style.top = `${Math.max(bounds.top, Math.min(y, bounds.bottom - panel.offsetHeight))}px`;
  }

  function updatePin() {
    pin.setAttribute("aria-pressed", String(pinned));
    unpinnedHide = pinned || panel.hidden ? null : () => {
      if (unpinnedHide === dismiss) conceal();
    };
    const dismiss = unpinnedHide;
  }

  function conceal() {
    panel.hidden = true;
    main.classList.remove("with-ts-panel");
    unpinnedHide = null;
    drag = null;
  }

  function show(reset: boolean) {
    if (reset) {
      pinned = true;
      position = null;
      panel.scrollTop = 0;
    }
    main.classList.add("with-ts-panel");
    panel.hidden = false;
    updatePin();
    place();
  }

  pin.addEventListener("click", () => {
    pinned = !pinned;
    updatePin();
  });
  hide.addEventListener("click", conceal);
  grip.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || !e.isPrimary) return;
    e.preventDefault();
    drag = { id: e.pointerId, dx: e.clientX - panel.offsetLeft, dy: e.clientY - panel.offsetTop };
    grip.setPointerCapture(e.pointerId);
  });
  grip.addEventListener("pointermove", (e) => {
    if (e.pointerId !== drag?.id) return;
    position = { x: e.clientX - drag.dx, y: e.clientY - drag.dy };
    place();
  });
  grip.addEventListener("lostpointercapture", () => { drag = null; });
  const observer = new ResizeObserver(place);
  observer.observe(main);
  observer.observe(panel);
  window.addEventListener("resize", place);
  return { show, conceal };
}
