// 开始: the interface language and where the settings come from. The language row is also the
// first group of 界面主题 when the guide is opened again.
import { run, state } from "../app";
import type { Language } from "../contract/generated";
import { options } from "../dialogs";
import { groupTitle, row } from "../engine/controls";
import { product, productIn, t } from "../i18n";
import { LANGUAGES } from "../workbench/displayPage";
import { reopenPath } from "./guide";
import { choiceList, el, pageHead, type GuideContext, type Step } from "./step";

/** 语言(Language): the 语言 menu's choices. Another language asks, in that language, to restart now:
 *  语言 is saved, the guide records this step (a first use its progress, the reopened guide the
 *  step to reopen at once, its progress left finished) and the program starts again back here;
 *  取消 keeps the old choice. A choice that shows the same language (跟随系统 resolving to it) is
 *  only saved. */
export function languageRow(host: HTMLElement, ctx: GuideContext): void {
  groupTitle(host, t("FirstUseSettings.lblLanguage"));
  const select = el("select");
  select.dataset.key = "guide.language";
  for (const [value, text] of LANGUAGES) select.append(new Option(text(), value));
  const saved = () => state.view?.settings.language ?? "System";
  select.value = saved();
  row(host, product("obLanguage"), product("obLanguageSub"), select);
  select.addEventListener("change", async () => {
    const view = state.view;
    if (!view) return;
    const chosen = select.value as Language;
    const shows = chosen === "System" ? view.settings.system_language : chosen;
    if (shows === view.settings.active_language) {
      const result = await run({ type: "SetLanguage", language: chosen });
      if (!result || result.type === "Refused") select.value = saved();
      return;
    }
    const name = LANGUAGES.find(([value]) => value === shows)?.[1]() ?? shows;
    const answer = await options("LizzieYzy Next", productIn(shows, "obRestartText", name),
      [[productIn(shows, "obRestartNow"), "guide.language.restart"], [productIn(shows, "cancel"), "guide.language.cancel"]], 0, "info");
    if (answer !== 0) { select.value = saved(); return; }
    const result = await run({ type: "SetLanguage", language: chosen });
    if (!result || result.type === "Refused") { select.value = saved(); return; }
    if (ctx.reopen) await run({ type: "SetOnboardingReopen", step: "Interface" });
    else await run({ type: "SetOnboarding", onboarding: { state: "InProgress", step: "Welcome", import: ctx.importChoice() } });
    await run({ type: "Restart" });
  });
}

export function welcomeStep(ctx: GuideContext): Step {
  const element = el("section", "ob-page");
  pageHead(element, product("obWelcomeTitle"), product("obWelcomeLead", reopenPath()));
  languageRow(element, ctx);
  const folder = state.view?.java_import.candidates[0];
  groupTitle(element, product("obSourceImport"));
  const found = el("span");
  if (folder) {
    const [before, after] = product("obSourceFound", "\u0000").split("\u0000");
    found.append(before, el("span", "ob-path", folder), after);
  } else found.textContent = product("obSourceNone");
  const [full, engines, fresh] = choiceList(element, product("obSource"), "source", [
    { key: "import", title: product("jei_full"), sub: "" },
    { key: "engines", title: product("jei_only"), sub: product("jei_keep") },
    { key: "fresh", title: product("obSourceFresh"), sub: product("obSourceFreshSub") },
  ]);
  full.sub.replaceChildren(found);
  const choices = { Full: full, Engines: engines, Fresh: fresh };
  const initial = ctx.importChoice() ?? (folder ? "Full" : "Fresh");
  choices[initial].radio.checked = true;
  for (const source of ["Full", "Engines", "Fresh"] as const) {
    choices[source].radio.onchange = () => ctx.setImportChoice(source);
  }
  ctx.setImportChoice(initial);
  return {
    element,
    primary: () => ({ label: product("obNext"), enabled: true }),
    commit: async () => true,
  };
}
