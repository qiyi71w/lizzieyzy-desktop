import { registerViewHandler, run, state } from "../app";
import type { EngineFailureView, RulesPromptView, WorkbenchView } from "../contract/generated";
import { chooseSave, closeBox, formPanel, message } from "../dialogs";
import { format, product, t } from "../i18n";
import { chooseEngine } from "./catalog";
import { actions, button, checkbox, footer, row } from "./controls";
import { remoteFailureText } from "./remote";
import { cloudStartText, VIP_ARGS } from "../cloud/service";
import { openEngineSettings } from "../setup/dialog";
import { diagnosisText } from "./diagnosis";
import { stoppedUnexpectedlyText } from "./loading";

/** The failure text: SSHController's or ZhiziGtpTransport's wording for a remote or 智子 engine,
 *  with the 智子 plan hint when the failed engine's plan is known in `view`, the view the failure
 *  came with (an empty plan starts as VIP 包月, as the socket token request sends it). Taken when
 *  the failure arrives, so a window queued behind others keeps the plan that failed. A start with
 *  a known cause adds what to do under it (Java's startup diagnostic summary); a packaged engine
 *  refused before it started (too old a macOS, a missing NVIDIA runtime) reads as that
 *  explanation alone (Java's refusal message). */
function failureText(failure: EngineFailureView, view: WorkbenchView | null): string {
  const diagnosis = failure.diagnosis;
  if (diagnosis?.type === "MacOsTooOld" || diagnosis?.type === "NvidiaRuntimeMissing") return diagnosisText(diagnosis);
  const text = causeText(failure, view);
  return diagnosis ? `${text}\n\n${diagnosisText(diagnosis)}` : text;
}

function causeText(failure: EngineFailureView, view: WorkbenchView | null): string {
  if (failure.remote) return remoteFailureText(failure.remote);
  if (!failure.cloud) return failure.message;
  const cloud = view?.settings.engine.engines.find((e) => e.id === failure.profile_id)?.cloud;
  return cloudStartText(failure.cloud, cloud ? cloud.args.trim() || VIP_ARGS : "");
}

/** The text 复制错误 copies. */
function errorText(failure: EngineFailureView, text: string): string {
  return `${failure.engine_name}: ${text}\n${t("EngineFailedMessage.engineCmd")} ${failure.command}\n${failure.output.join("\n")}`;
}

/** 复制错误 / 导出诊断包 (EngineFailedMessage.java:261-468), at the start of the failure window's
 *  footer, with what 复制错误 did beside them. Java put them in a 详细信息 window whose text was
 *  the engine's output; this window shows that output itself. */
function diagnosticActions(error: string): HTMLElement[] {
  const status = document.createElement("span");
  status.className = "engine-failure-status";
  status.setAttribute("role", "status");
  const copy = button(t("EngineFailedMessage.copyError"), async () => {
    try { await navigator.clipboard.writeText(error); status.textContent = t("EngineFailedMessage.copied"); } catch { status.textContent = t("EngineFailedMessage.copyFailed"); }
  });
  copy.dataset.key = "engine.failure.copyError";
  const exportPackage = button(t("EngineFailedMessage.exportDiagnostics"), () => void run({ type: "ExportDiagnostics" }));
  exportPackage.dataset.key = "engine.failure.exportDiagnostics";
  return [copy, exportPackage, status];
}

/** A configured engine that ended after it was ready (Leelaz.finishTerminatedReaderIncarnation):
 *  a non-modal EngineFailedMessage (tryToDignosticForTerminalReader, modal false) titled 引擎异常关闭
 *  (Java's title, 加载引擎失败, contradicted its own text), whose text starts with 引擎异常关闭
 *  (`engineEndUnormalHint`), then the cause and the engine's last lines. The window stays usable
 *  while an automatic restart brings the engine back. Escape, with the focus anywhere in it,
 *  presses its close box. */
function endedWindow(failure: EngineFailureView, text: string): void {
  const name = stoppedUnexpectedlyText();
  const box = document.createElement("section"); box.className = "engine-limit-notice engine-failure engine-ended";
  box.setAttribute("role", "dialog"); box.setAttribute("aria-label", name); box.setAttribute("data-free-window", "");
  box.dataset.key = "engine.failure.ended";
  box.tabIndex = -1;
  box.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Escape") { e.preventDefault(); box.remove(); }
  });
  // The title row ends in the close box (its own key: a modal dialog's close box may be open at
  // the same time); 复制错误 and 导出诊断包 stay at the footer's start.
  const head = document.createElement("div"); head.className = "engine-ended-title";
  const title = document.createElement("strong"); title.textContent = name; title.dataset.key = "engine.failure.ended.title";
  const x = closeBox(() => box.remove()); x.dataset.key = "engine.failure.ended.closeBox";
  head.append(title, x);
  const summary = document.createElement("pre");
  summary.textContent = [t("Leelaz.engineEndUnormalHint"), `${failure.engine_name}: ${text}`, ...failure.output].join("\n");
  const label = document.createElement("div"); label.textContent = t("EngineFailedMessage.engineCmd");
  const command = document.createElement("pre"); command.textContent = failure.command;
  box.append(head, summary, label, command);
  const close = button(product("close"), () => box.remove()); close.dataset.key = "engine.failure.ended.close";
  footer(box, { start: diagnosticActions(errorText(failure, text)), cancel: close });
  document.body.append(box);
}

/** EngineFailedMessage: the failure text, the engine's output when it wrote any, then the launch
 *  command as a row whose text takes a line of its own, with 复制错误 and 导出诊断包. A remote
 *  engine's failure takes SSHController's wording; a configured engine whose login or connection
 *  failed opens 更多引擎 afterwards (SSHController.java:38-54). The 跑谱贡献 engine's failure also
 *  offers 重启引擎 (restartContribute, EngineFailedMessage.java:331-340). */
async function failureDialog(failure: EngineFailureView, text: string, restartContribution = false): Promise<void> {
  const body = document.createElement("div"); body.className = "engine-failure";
  const summary = document.createElement("pre"); summary.className = "engine-failure-summary"; summary.textContent = `${failure.engine_name}: ${text}`;
  const command = document.createElement("pre"); command.textContent = failure.command;
  body.append(summary);
  if (failure.output.length > 0) {
    const output = document.createElement("pre"); output.className = "engine-failure-output"; output.textContent = failure.output.join("\n");
    body.append(output);
  }
  row(body, t("EngineFailedMessage.engineCmd").replace(/[:：]\s*$/, ""), "").append(command);
  const error = errorText(failure, text);
  const dialog = formPanel(t("Leelaz.engineFailed"), body);
  // Buttons that end the dialog another way sit with 关闭; 复制错误 and 导出诊断包 stay at the start.
  const others: HTMLElement[] = [];
  if (failure.repair) {
    const repair = button(t("EngineFailedMessage.openTensorRtRepair"), async () => { await dialog.close(); await openEngineSettings("acceleration", { engineId: failure.repair!.profileId }); });
    repair.dataset.key = "engine.failure.repair";
    repair.setAttribute("aria-label", t("EngineFailedMessage.openTensorRtRepairAccessibleName"));
    repair.setAttribute("aria-description", t("EngineFailedMessage.openTensorRtRepairAccessibleDescription"));
    repair.title = t("EngineFailedMessage.openTensorRtRepairAccessibleDescription");
    others.push(repair);
  }
  const remote = failure.remote;
  const index = state.view?.settings.engine.engines.findIndex((e) => e.id === failure.profile_id) ?? -1;
  // The engine starts again in the seat it failed in: a secondary engine stays secondary. As a
  // retry, the entry's 切换到此引擎时显示Kata形势 does not apply.
  const restart = () => run(failure.secondary ? { type: "SwitchSecondaryEngine", index } : { type: "RetryEngine", index });
  if (remote?.type === "HostKeyChanged") {
    // The analysis engine connects again at its next analysis; a configured engine restarts.
    // Only the key shown here is trusted: a key offered since has its own refusal.
    const trust = button(index >= 0 ? product("sshTrustAndRetry") : product("sshTrust"), async () => {
      const r = await run({ type: "SshCredential", op: { type: "TrustHostKey", host: remote.host, port: remote.port, offered: remote.offered } });
      await dialog.close();
      if (r?.type === "Done" && index >= 0) await restart();
    });
    trust.dataset.key = "engine.failure.trustHostKey";
    others.push(trust);
  }
  if (restartContribution) {
    const restart = button(t("EngineFailedMessage.btnRestart"), async () => {
      await dialog.close();
      await run({ type: "Contribution", op: { type: "Start" } });
    });
    restart.dataset.key = "engine.failure.restartContribution";
    others.push(restart);
  }
  footer(body, { start: diagnosticActions(error), others, cancel: button(product("close"), () => dialog.close()) });
  await dialog.closed;
  // SSHController.java:21-30 opens 更多引擎; here the engine list with the failed entry selected.
  if (index >= 0 && (remote?.type === "Authentication" || remote?.type === "Connect" || remote?.type === "PasswordMissing")) await openEngineSettings("engines", { engineId: failure.profile_id });
}

/** The 跑谱贡献 engine ended abnormally: the failure window with 重启引擎, queued with the others. */
export function contributionFailure(failure: EngineFailureView): void {
  const text = failureText(failure, state.view);
  failures = failures.then(() => failureDialog(failure, text, true));
}

let notice: HTMLElement | null = null;
function limitNotice(): void {
  if (notice) return;
  const box = document.createElement("section"); notice = box;
  box.className = "engine-limit-notice"; box.setAttribute("role", "dialog"); box.setAttribute("aria-label", t("leelaz.stopByLimitTitle"));
  const title = document.createElement("strong"); title.textContent = t("leelaz.stopByLimitTitle");
  const text = document.createElement("p"); text.textContent = `${t("leelaz.stopByLimit")}\n${t("leelaz.stopByLimit2")}`;
  const suppress = checkbox(t("LizzieFrame.noNoticeAgain"), false);
  suppress.input.onchange = () => { if (suppress.input.checked) void run({ type: "SetPonderLimitTips", enabled: false }); };
  box.append(title, text, suppress.label);
  actions(box, button(product("close"), () => { box.remove(); notice = null; }));
  document.body.append(box);
}

/** LizzieFrame.offerContinueAfterRulesFailure: YES analyses with the engine's current rules, NO
 *  pauses analysis (JOptionPane YES_NO, warning). */
async function rulesPrompt(prompt: RulesPromptView): Promise<void> {
  const text = format(t("KifuRules.failurePrompt"), prompt.target, prompt.observed ?? t("KifuRules.actualUnconfirmed"), prompt.failure);
  const accept = await chooseSave(t("KifuRules.failureTitle"), text, product("yes"), product("no"));
  await run({ type: "AnswerRulesPrompt", prompt: prompt.prompt, accept });
}

let startupSeen = false;
let failures: Promise<void> = Promise.resolve();
registerViewHandler((view) => {
  for (const failure of view.engine_failures) {
    const text = failureText(failure, view);
    // A configured engine that ended after start-up; analysis processes keep their dialog.
    if (!failure.during_startup && failure.profile_id) endedWindow(failure, text);
    else failures = failures.then(() => failureDialog(failure, text));
  }
  if (view.engine_notice === "StoppedByLimit") limitNotice();
  // EngineManager.showSetupModeEngineUnavailable: Utils.showMsg.
  if (view.engine_notice === "SetupModeActive") void message(t("Message.title"), t("EngineManager.setupModeActive"));
  // EngineManager.rejectSameEngineSelection: the foreground and the secondary engine must differ.
  if (view.engine_notice === "SameEngine") void message(t("Message.title"), t("EngineManager.sameEngineHint"));
  if (view.rules_prompt) {
    const prompt = view.rules_prompt;
    failures = failures.then(() => rulesPrompt(prompt));
  }
  if (!startupSeen) {
    startupSeen = true;
    if (view.settings.engine.startup === "Manual" && view.engine.engines.length > 0 && !view.engine.foreground) void chooseEngine(true);
  }
});
