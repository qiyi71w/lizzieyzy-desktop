// node tools/check-modal-stack.mjs <acceptance binary> <fresh evidence directory>
// Standalone X11 rendering check. Share the isolated launcher and real input driver with
// smoke tests, but keep image capture and pixel assertions out of the scenario suite.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { prepareAssets } from "../e2e/harness/assets.ts";
import { chooseOption } from "../e2e/harness/controls.ts";
import { engineReady } from "../e2e/harness/engine.ts";
import { ENGINE_ID, Session } from "../e2e/harness/session.ts";

const [, , binary, output] = process.argv;
if (!binary || !output) throw new Error("expected an acceptance binary and a new output directory");
process.env.E2E_BINARY = resolve(binary);
process.env.E2E_ASSETS = JSON.stringify(await prepareAssets(console.log));
const s = new Session(resolve(output), Date.now() + 120_000, { engine: true, moreEngines: [{ id: "other", name: "Second" }] });
const target = (ui, key) => ui.targets.find((t) => t.key === key);
const themes = {
  light: { scrim: [50, 38, 14], opacity: 0.34, panel: [241, 235, 222] },
  dark: { scrim: [0, 0, 0], opacity: 0.55, panel: [42, 37, 31] },
};

async function capture(name, depth) {
  await s.waitFor(name, (o) => o.ui.dialogs.length === depth);
  // Park the pointer outside both the forms and their shadows before sampling.
  await s.input.clickAt({ x: 10, y: 100 });
  const ui = await s.ui();
  assert.equal(ui.dialogs.length, depth);
  const { display, id } = await s.mainWindow();
  const file = join(s.dir, `${name}.png`);
  execFileSync("import", ["-window", id, file], { env: { ...process.env, DISPLAY: display }, timeout: 5000 });
  writeFileSync(join(s.dir, `${name}.json`), JSON.stringify({ dialogs: ui.dialogs, targets: ui.targets }));
  const width = Number(execFileSync("identify", ["-format", "%w", file]));
  const data = execFileSync("convert", [file, "-depth", "8", "rgb:-"], { maxBuffer: 16 << 20 });
  return { ui, pixel(x, y) {
    const i = 3 * (Math.round(y) * width + Math.round(x));
    assert(i >= 0 && i + 3 <= data.length);
    return [...data.subarray(i, i + 3)];
  } };
}

function check(name, theme, before, during, after, key) {
  const { scrim, opacity, panel } = theme;
  const parent = before.ui.dialogs.at(-1);
  const top = during.ui.dialogs.at(-1).rect;
  assert.deepEqual(parent.rect, after.ui.dialogs.at(-1).rect);
  assert.deepEqual(parent.rect, during.ui.dialogs.at(-2).rect);
  const { x, y, w } = parent.rect;
  const ok = target(before.ui, key);
  // Inner margins of the header, scrolling body, footer and button. Keep clear of
  // text, rounded corners, outlines and the top dialog's 56px blur plus offset.
  const spots = {
    title: [x + w - 80, y + 20],
    body: [x + 10, parent.titleBottom + 30],
    footer: [x + w / 2, ok.y],
    primary: [ok.x - ok.w / 2 + 11, ok.y],
  };
  const close = (a, b) => a.every((v, i) => Math.abs(v - b[i]) <= 2);
  function verify(pixel) {
    for (const [area, [cx, cy]] of Object.entries(spots)) {
      assert(cy < top.y - 90 || cy > top.y + top.h + 110, `${area} too close to shadow`);
      const base = before.pixel(cx, cy);
      const expected = base.map((v, i) => Math.round(v * (1 - opacity) + scrim[i] * opacity));
      assert(!close(base, expected), `${area} lacks contrast`);
      for (let j = -2; j <= 2; j++) for (let i = -2; i <= 2; i++) {
        const px = cx + i, py = cy + j;
        assert(close(before.pixel(px, py), base) && close(after.pixel(px, py), base), `${area} unstable`);
        const actual = pixel(px, py);
        assert(close(actual, expected), `${name} ${area}: ${base} → ${actual}, expected ${expected}`);
      }
    }
    assert(close(pixel(top.x + 10, top.y + 20), panel), `${name} message dimmed`);
  }
  verify(during.pixel);
  // Negative control: keep input and all pixels above the footer unchanged.
  assert.throws(() => verify((px, py) => py >= ok.y - ok.h / 2 ? before.pixel(px, py) : during.pixel(px, py)), /footer:/);
  console.log(name, spots, "PASS; unmasked footer rejected");
}

async function overlay(name, theme, depth, trigger, primary) {
  const before = await capture(`${name}-before`, depth);
  await s.input.click(trigger);
  const during = await capture(`${name}-during`, depth + 1);
  const top = during.ui.dialogs.at(-1);
  if (depth === 1) assert.equal(top.body, '勾选"加载开局SGF"后请至少选择一个开局SGF棋谱');
  else assert.equal(top.title, "Genmove模式和分析模式");
  assert(top.buttons.some((b) => b.focused));
  await s.input.key("Escape");
  const after = await capture(`${name}-after`, depth);
  check(name, theme, before, during, after, primary);
}

try {
  await s.launch();
  await engineReady(s, ENGINE_ID);
  for (const [mode, theme] of Object.entries(themes)) {
    if (mode === "dark") {
      for (const key of ["Menu.viewMenu", "Menu.appearanceTheme", "Menu.appearanceMode", "Menu.appearanceModeDark"]) await s.input.click(key);
    }
    await s.waitFor(mode, ({ ui }) => ui.appearance.theme === mode && ui.appearance.skin === "modern");
    for (const key of ["Menu.game", "Menu.newGame", "Menu.newEngineGame"]) await s.input.click(key);
    for (const side of ["Black", "White"]) await chooseOption(s, `match.engine${side}`, "Second", (t) => t.endsWith("]Second"));
    const engine = target(await s.ui(), "match.engineBlack");
    await s.input.wheel({ x: engine.x, y: engine.y + 40 }, "down", 10);
    if (!target(await s.ui(), "match.sgfStart").checked) await s.input.click("match.sgfStart");
    await overlay(`${mode}-match`, theme, 1, "match-dialog-ok", "match-dialog-ok");
    await s.input.click("match.moreSettings");
    await overlay(`${mode}-settings`, theme, 2, "match.modeHelp", "match-config-ok");
    await s.input.key("Escape");
    await s.input.key("Escape");
    await s.waitFor("forms closed", ({ ui }) => !ui.dialogs.length);
  }
} finally {
  assert.deepEqual(await s.close(false, Date.now() + 5000), []);
}
