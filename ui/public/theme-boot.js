// Before the first paint of every window: data-theme and data-skin from what the workbench left
// in storage (design/theme.ts writes these keys and takes over once its module runs), so a window
// in a dark interface theme never shows the light one first.
(() => {
  const root = document.documentElement;
  const mode = localStorage.getItem("lizzieyzy.themeMode");
  const dark = mode === "Dark" || (mode === "System" && matchMedia("(prefers-color-scheme: dark)").matches);
  let skins = null;
  try {
    skins = JSON.parse(localStorage.getItem("lizzieyzy.skins") ?? "null");
  } catch {
    skins = null;
  }
  root.dataset.theme = dark ? "dark" : "light";
  root.dataset.skin = (skins && skins[dark ? "dark" : "light"]) || "modern";
})();
