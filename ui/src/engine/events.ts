import { registerViewHandler, run, state } from "../app";
import type { EngineFailureView, RulesPromptView, WorkbenchView } from "../contract/generated";
import { chooseSave, closeBox, formPanel, message } from "../dialogs";
import { product, registerProduct, t } from "../i18n";
import { chooseEngine } from "./catalog";
import { actions, button, checkbox, footer, row } from "./controls";
import { remoteFailureText } from "./remote";
import { cloudStartText, VIP_ARGS } from "../cloud/service";
import { openEngineSettings } from "../setup/dialog";
import { diagnosisText } from "./diagnosis";
import { stoppedUnexpectedlyText } from "./loading";

registerProduct({
  ZhCn: {
    rulesPromptTitle: "棋谱的规则引擎用不了",
    rulesPromptTitleChosen: "选定的规则引擎用不了",
    rulesPromptRecord: "棋谱的规则：{0}",
    rulesPromptChosen: "选定的规则：{0}",
    rulesPromptEngine: "引擎现在的规则：{0}",
    rulesPromptSecondary: "副引擎现在的规则：{0}",
    rulesPromptUnknown: "还不知道",
    rulesPromptQuoted: "「{0}」",
    rulesPromptQuestion: "要按引擎现在的规则继续吗？不继续的话，分析会暂停。",
    rulesPromptGoOn: "按引擎规则继续",
    rulesPromptStop: "不继续",
    rulesFailureInvalid: "引擎不认识这种规则写法。",
    rulesFailureRejected: "引擎不接受这些规则。",
    rulesFailureMismatch: "引擎设好规则后，报告的规则和要求的不一样。",
    rulesFailureUnconfirmed: "引擎没有说明它实际用的规则。",
    rulesFailureUnavailable: "引擎没有在运行。",
  },
  ZhTw: {
    rulesPromptTitle: "棋譜的規則引擎用不了",
    rulesPromptTitleChosen: "選定的規則引擎用不了",
    rulesPromptRecord: "棋譜的規則：{0}",
    rulesPromptChosen: "選定的規則：{0}",
    rulesPromptEngine: "引擎目前的規則：{0}",
    rulesPromptSecondary: "副引擎目前的規則：{0}",
    rulesPromptUnknown: "還不知道",
    rulesPromptQuoted: "「{0}」",
    rulesPromptQuestion: "要按引擎目前的規則繼續嗎？不繼續的話，分析會暫停。",
    rulesPromptGoOn: "按引擎規則繼續",
    rulesPromptStop: "不繼續",
    rulesFailureInvalid: "引擎不認識這種規則寫法。",
    rulesFailureRejected: "引擎不接受這些規則。",
    rulesFailureMismatch: "引擎設好規則後，回報的規則和要求的不一樣。",
    rulesFailureUnconfirmed: "引擎沒有說明它實際用的規則。",
    rulesFailureUnavailable: "引擎沒有在執行。",
  },
  EnUs: {
    rulesPromptTitle: "The engine cannot use the record's rules",
    rulesPromptTitleChosen: "The engine cannot use the chosen rules",
    rulesPromptRecord: "Record's rules: {0}",
    rulesPromptChosen: "Chosen rules: {0}",
    rulesPromptEngine: "Engine's current rules: {0}",
    rulesPromptSecondary: "Secondary engine's current rules: {0}",
    rulesPromptUnknown: "not known yet",
    rulesPromptQuoted: "\"{0}\"",
    rulesPromptQuestion: "Go on with the engine's current rules? If not, analysis pauses.",
    rulesPromptGoOn: "Use engine's rules",
    rulesPromptStop: "Don't go on",
    rulesFailureInvalid: "The engine does not recognise how these rules are written.",
    rulesFailureRejected: "The engine does not accept these rules.",
    rulesFailureMismatch: "After setting them, the engine reported different rules.",
    rulesFailureUnconfirmed: "The engine did not say which rules it actually uses.",
    rulesFailureUnavailable: "The engine is not running.",
  },
  JaJp: {
    rulesPromptTitle: "エンジンが棋譜のルールを使えません",
    rulesPromptTitleChosen: "エンジンが選んだルールを使えません",
    rulesPromptRecord: "棋譜のルール：{0}",
    rulesPromptChosen: "選んだルール：{0}",
    rulesPromptEngine: "エンジンの現在のルール：{0}",
    rulesPromptSecondary: "サブエンジンの現在のルール：{0}",
    rulesPromptUnknown: "まだ不明",
    rulesPromptQuoted: "「{0}」",
    rulesPromptQuestion: "エンジンの現在のルールで続けますか？続けない場合、解析は一時停止します。",
    rulesPromptGoOn: "エンジンのルールで続ける",
    rulesPromptStop: "続けない",
    rulesFailureInvalid: "エンジンはこのルールの書き方を認識できません。",
    rulesFailureRejected: "エンジンはこのルールを受け付けません。",
    rulesFailureMismatch: "ルールを設定した後、エンジンが報告したルールが指定と異なります。",
    rulesFailureUnconfirmed: "エンジンが実際に使っているルールを報告していません。",
    rulesFailureUnavailable: "エンジンが実行されていません。",
  },
  KoKr: {
    rulesPromptTitle: "엔진이 기보의 룰을 쓸 수 없습니다",
    rulesPromptTitleChosen: "엔진이 선택한 룰을 쓸 수 없습니다",
    rulesPromptRecord: "기보의 룰: {0}",
    rulesPromptChosen: "선택한 룰: {0}",
    rulesPromptEngine: "엔진의 현재 룰: {0}",
    rulesPromptSecondary: "보조 엔진의 현재 룰: {0}",
    rulesPromptUnknown: "아직 모름",
    rulesPromptQuoted: "'{0}'",
    rulesPromptQuestion: "엔진의 현재 룰로 계속할까요? 계속하지 않으면 분석이 일시 정지됩니다.",
    rulesPromptGoOn: "엔진 룰로 계속",
    rulesPromptStop: "계속하지 않음",
    rulesFailureInvalid: "엔진이 이 룰 표기를 알아보지 못합니다.",
    rulesFailureRejected: "엔진이 이 룰을 받아들이지 않습니다.",
    rulesFailureMismatch: "룰을 설정한 뒤 엔진이 알린 룰이 지정한 룰과 다릅니다.",
    rulesFailureUnconfirmed: "엔진이 실제로 쓰는 룰을 알리지 않았습니다.",
    rulesFailureUnavailable: "엔진이 실행 중이 아닙니다.",
  },
  ThTh: {
    rulesPromptTitle: "เอนจินใช้กติกาของบันทึกนี้ไม่ได้",
    rulesPromptTitleChosen: "เอนจินใช้กติกาที่เลือกไม่ได้",
    rulesPromptRecord: "กติกาของบันทึก: {0}",
    rulesPromptChosen: "กติกาที่เลือก: {0}",
    rulesPromptEngine: "กติกาปัจจุบันของเอนจิน: {0}",
    rulesPromptSecondary: "กติกาปัจจุบันของเอนจินรอง: {0}",
    rulesPromptUnknown: "ยังไม่ทราบ",
    rulesPromptQuoted: "\"{0}\"",
    rulesPromptQuestion: "เล่นต่อด้วยกติกาปัจจุบันของเอนจินไหม? ถ้าไม่ต่อ การวิเคราะห์จะหยุดชั่วคราว",
    rulesPromptGoOn: "ใช้กติกาของเอนจิน",
    rulesPromptStop: "ไม่ต่อ",
    rulesFailureInvalid: "เอนจินไม่รู้จักรูปแบบการเขียนกติกานี้",
    rulesFailureRejected: "เอนจินไม่รับกติกานี้",
    rulesFailureMismatch: "หลังตั้งกติกาแล้ว เอนจินรายงานกติกาที่ต่างจากที่กำหนด",
    rulesFailureUnconfirmed: "เอนจินไม่ได้แจ้งว่าใช้กติกาใดจริง",
    rulesFailureUnavailable: "เอนจินไม่ได้ทำงานอยู่",
  },
});

/** Why the engine could not take the record's rules (`SessionRulesSynchronizer.Failure`), said
 *  plainly; an unknown failure is shown by its name. */
const RULES_FAILURES: Record<string, string> = {
  INVALID_DECLARATION: "rulesFailureInvalid",
  OPERATION_REJECTED: "rulesFailureRejected",
  TARGET_MISMATCH: "rulesFailureMismatch",
  UNCONFIRMED: "rulesFailureUnconfirmed",
  ENGINE_UNAVAILABLE: "rulesFailureUnavailable",
};

/** The failure text: SSHController's or ZhiziGtpTransport's wording for a remote or 智子 engine,
 *  with the 智子 plan hint when the failed engine's plan is known in `view`, the view the failure
 *  came with (an empty plan starts as VIP 包月, as the socket token request sends it). Taken when
 *  the failure arrives, so a window queued behind others keeps the plan that failed. A start with
 *  a known cause adds what to do under it (Java's startup diagnostic summary); an engine refused
 *  before it started (a packaged one on too old a macOS or without its NVIDIA runtime, an iKataGo
 *  command without its saved password) reads as that explanation alone (Java's refusal message). */
function failureText(failure: EngineFailureView, view: WorkbenchView | null): string {
  const diagnosis = failure.diagnosis;
  if (diagnosis?.type === "MacOsTooOld" || diagnosis?.type === "NvidiaRuntimeMissing" || diagnosis?.type === "IkatagoPasswordMissing") return diagnosisText(diagnosis);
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
 *  failed opens 更多引擎 afterwards (SSHController.java:38-54), as does one whose iKataGo password
 *  is not saved. The 跑谱贡献 engine's failure also offers 重启引擎 (restartContribute,
 *  EngineFailedMessage.java:331-340). */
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
  // SSHController.java:21-30 opens 更多引擎; here the engine list with the failed entry selected,
  // also for an iKataGo entry without its saved password (scanned again there).
  const opens = remote?.type === "Authentication" || remote?.type === "Connect" || remote?.type === "PasswordMissing" || failure.diagnosis?.type === "IkatagoPasswordMissing";
  if (index >= 0 && opens) await openEngineSettings("engines", { engineId: failure.profile_id });
}

/** The 跑谱贡献 engine ended abnormally: the failure window with 重启引擎, queued with the others. */
export function contributionFailure(failure: EngineFailureView): void {
  const text = failureText(failure, state.view);
  failures = failures.then(() => failureDialog(failure, text, true));
}

/** The analysis limit notice, one at a time. A limit stop while it is still open (the notice was
 *  turned off in it, then turned back on in 设置) shows the same notice with 不再提示 unticked. */
let notice: { box: HTMLElement; suppress: HTMLInputElement } | null = null;
function limitNotice(): void {
  if (notice) { notice.suppress.checked = false; return; }
  const box = document.createElement("section");
  box.className = "engine-limit-notice"; box.setAttribute("role", "dialog"); box.setAttribute("aria-label", t("leelaz.stopByLimitTitle"));
  const title = document.createElement("strong"); title.textContent = t("leelaz.stopByLimitTitle");
  const text = document.createElement("p"); text.textContent = `${t("leelaz.stopByLimit")}\n${t("leelaz.stopByLimit2")}`;
  const suppress = checkbox(t("LizzieFrame.noNoticeAgain"), false);
  suppress.input.dataset.key = "engine.limitNotice.noNoticeAgain";
  suppress.input.onchange = () => { if (suppress.input.checked) void run({ type: "SetPonderLimitTips", enabled: false }); };
  box.append(title, text, suppress.label);
  const close = button(product("close"), () => { box.remove(); notice = null; });
  close.dataset.key = "engine.limitNotice.close";
  actions(box, close);
  notice = { box, suppress: suppress.input };
  document.body.append(box);
}

/** LizzieFrame.offerContinueAfterRulesFailure: going on analyses with the engine's current rules,
 *  not going on pauses analysis. Unlike Java (the KataGo rule fields and the failure's name), the
 *  rules are named as the board names them and the failure is a sentence. */
async function rulesPrompt(prompt: RulesPromptView): Promise<void> {
  // Rules chosen in the rules panel are no declaration of the record's.
  const chosen = prompt.declared === null;
  const rules = prompt.target_key ? t(prompt.target_key) : product("rulesPromptQuoted", prompt.declared ?? "");
  const observed = prompt.observed_key ? t(prompt.observed_key) : product("rulesPromptUnknown");
  const failure = RULES_FAILURES[prompt.failure];
  const text = [
    product(chosen ? "rulesPromptChosen" : "rulesPromptRecord", rules),
    product(prompt.secondary ? "rulesPromptSecondary" : "rulesPromptEngine", observed),
    failure ? product(failure) : prompt.failure,
    "",
    product("rulesPromptQuestion"),
  ].join("\n");
  const title = product(chosen ? "rulesPromptTitleChosen" : "rulesPromptTitle");
  const accept = await chooseSave(title, text, product("rulesPromptGoOn"), product("rulesPromptStop"));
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
