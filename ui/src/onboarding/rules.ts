// 规则: KataGo's startup rules, as the 规则面板 saves them with 启动时自动应用 (启动默认配置). The list is
// the 规则面板's rule sets, 中国规则 2002 first, and 不指定 (启动时自动应用 off). A first use with the
// rules still at their defaults and no rules imported preselects by the interface language: Chinese
// (简体, 繁體) 中国规则 2002, Japanese and Korean 日本规则, others 不指定. 下一步 applies them as the
// 规则面板's 确定 does when a KataGo is ready, going on once KataGo read them back, else only saves
// them for the next engine start.
import { registerViewHandler, run, shownRecord, state } from "../app";
import { OTHER_RECORD } from "../contract/client";
import { RULE_SETS, type Language, type WorkbenchView } from "../contract/generated";
import { groupNote, groupTitle } from "../engine/controls";
import { sameRules, type Rules } from "../engine/rules";
import { product, t } from "../i18n";
import { tagged } from "../setup/card";
import { el, pageHead, trackImportedChoice, type GuideContext, type Step } from "./step";

const NONE = "none";
const CUSTOM = "custom";
/** 中国规则 2002 first, then the 规则面板's order. */
const SETS = [...RULE_SETS.filter((s) => s.id === "CHINESE"), ...RULE_SETS.filter((s) => s.id !== "CHINESE")];
/** How long 下一步 waits for KataGo to read the applied rules back before it stays with the failure. */
const READ_BACK_WAIT_MS = 10_000;

/** The rule set a first use starts with for the interface language `language` (跟随系统 resolved). */
function preselected(language: Language): string {
  if (language === "ZhCn" || language === "ZhTw") return "CHINESE";
  if (language === "JaJp" || language === "KoKr") return "JAPANESE";
  return NONE;
}

/** Where the rules are changed later, as the menus name it. */
export function rulesPath(): string {
  return `${product("obEngineMenu")} > ${t("Menu.engineRules")}`;
}

/** The startup rules as saved: the rule set new games follow (`RuleSet::chosen`), 不指定, or
 *  rules no set is chosen for (自定义). */
export function savedRules(): string {
  const engine = state.view?.settings.engine;
  if (!engine?.auto_load_kata_rules) return NONE;
  return engine.chosen_rule_set ?? CUSTOM;
}

/** The rules' line on 完成. */
export function rulesSummary(id: string): string {
  if (id === NONE) return product("obRulesOff");
  if (id === CUSTOM) return product("obRulesCustomAuto");
  const set = RULE_SETS.find((s) => s.id === id);
  return set ? product("obRulesAuto", t(set.labelKey)) : product("obRulesCustomAuto");
}

export function rulesStep(ctx: GuideContext): Step {
  const element = el("section", "ob-page");
  // The record shown when the page was built: 下一步 applies the rules to that record's session.
  const record = shownRecord();
  pageHead(element, product("obRulesTitle"), product("obRulesLead"));
  const listName = groupTitle(element, t("SetKataRules.lblClassicRules").replace(/[:：]\s*$/, ""));
  listName.id = "guide-rules-name";
  const list = el("div", "rules-sets ob-rules");
  list.setAttribute("role", "radiogroup");
  list.setAttribute("aria-labelledby", listName.id);
  element.append(list);
  // How KataGo took the rules 下一步 applied, as the 规则面板's status line says it.
  const status = groupNote(element, "");
  status.setAttribute("role", "status");
  const note = el("p", "ds-note", product("obRulesNote", rulesPath(), t("NewEngineGameDialog.matchRules.custom")));
  element.append(note);
  const radios: HTMLInputElement[] = [];
  const option = (id: string, text: string) => {
    const radio = el("input");
    radio.type = "radio";
    radio.name = "guide-rule";
    radio.value = id;
    radio.dataset.key = `guide.rules.${id}`;
    const choice = el("label", "ds-row rules-set");
    choice.append(radio, el("span", "ds-row-title", text));
    list.append(choice);
    radios.push(radio);
    return choice;
  };
  for (const set of SETS) option(set.id, t(set.labelKey));
  option(NONE, product("obRulesNone"));
  // Filled while the page is built: the guide draws its foot once the page is in place.
  let update: Step["update"];
  const view = state.view;
  if (view) {
    const saved = savedRules();
    const engine = view.settings.engine;
    const untouched = !engine.auto_load_kata_rules && engine.kata_rules.trim() === "";
    // Preserve an explicit 不指定 even after a user edit removed the imported badge.
    const imported = ctx.importedRules();
    const configured = imported !== false || view.java_import.guide?.rules_configured;
    const language = view.settings.language === "System" ? view.settings.system_language : view.settings.language;
    const chosen = !ctx.reopen && untouched && !configured ? preselected(language) : saved;
    // Rules no rule set is (set in the 规则面板's 逐项设置) stay as they are when kept.
    if (chosen === CUSTOM) option(CUSTOM, product("obRulesCustom"));
    for (const radio of radios) radio.checked = radio.value === chosen;
    if (imported) {
      const original = radios.find((r) => r.checked)!;
      const badge = tagged(el("span", "ob-tag-end", product("obImported")), "neutral");
      original.closest("label")!.append(badge);
      update = trackImportedChoice(list, badge, () => original.checked && ctx.importedRules() === true);
    }
  }

  /** SetKataRules.watchEngineRulesStatus: whether KataGo `instance`, which took `rules` before view
   *  `after`, reads them back. That engine going away fails them, and so does no answer in time. */
  const readBack = (after: number, instance: number, rules: Rules): Promise<boolean> => {
    const { promise, resolve } = Promise.withResolvers<boolean>();
    const finish = (ok: boolean, text: string) => {
      clearTimeout(timer);
      stop();
      status.textContent = text;
      resolve(ok);
    };
    const timer = setTimeout(() => finish(false, t("SetKataRules.status.unconfirmed")), READ_BACK_WAIT_MS);
    const watch = (v: WorkbenchView) => {
      if (v.seq <= after) return;
      if (v.engine.foreground?.instance !== instance) return finish(false, t("SetKataRules.status.setFailed"));
      const applied = v.engine.session_rules;
      if (!applied || !sameRules(applied.rules, rules)) return;
      if (applied.status === "Confirmed") finish(true, "");
      else if (applied.status === "Failed") finish(false, t("SetKataRules.status.setFailed"));
      else status.textContent = t("SetKataRules.status.pending");
    };
    const stop = registerViewHandler(watch);
    if (state.view) watch(state.view);
    return promise;
  };

  return {
    element,
    update,
    primary: () => ({ label: product("obNext"), enabled: radios.some((r) => r.checked) }),
    async commit() {
      const chosen = radios.find((r) => r.checked)?.value;
      if (!chosen || chosen === CUSTOM) return true;
      const view = state.view;
      const set = RULE_SETS.find((s) => s.id === chosen);
      const foreground = view?.engine.foreground;
      if (set && foreground?.ready && foreground.katago) {
        // As the 规则面板's 确定 with this rule set picked: applied now, saved for every start.
        // Nothing to apply when they are the startup rules now and KataGo confirmed them.
        const applied = view!.engine.session_rules;
        if (savedRules() === chosen && applied?.status === "Confirmed" && sameRules(applied.rules, set.rules)) return true;
        status.textContent = "";
        const result = await run({ type: "SetKataRules", rules: JSON.stringify(set.rules), komi: set.komi, rule_set: set.id, auto_load: true }, record);
        // Another record was opened under the guide: nothing was applied to it, and the rules
        // are only saved for the next engine start, as without an engine.
        if (result !== OTHER_RECORD) {
          if (result?.type !== "RulesApplied") {
            status.textContent = t("SetKataRules.status.setFailed");
            return false;
          }
          return readBack(result.after, result.instance, set.rules);
        }
      }
      status.textContent = "";
      const result = await run({ type: "SaveStartupRules", rule_set: set ? set.id : null });
      return !!result && result.type !== "Refused";
    },
  };
}
