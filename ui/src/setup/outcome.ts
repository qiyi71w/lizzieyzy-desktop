// What a resource task's end says, wherever it is shown (引擎设置's status line and failure window,
// the first-use guide, HumanSL 训练's download): the engine check's own explanation, a download
// this computer could not write, a download no address delivered with why the last one failed,
// else the core's message and its detail.
import type { ResourceOutcome } from "../contract/generated";
import { product } from "../i18n/index.ts";
import { diagnosisText } from "../engine/diagnosis";
import { javaFormat, localFailureText, resourceText, sourcesFailedText } from "./setupText";

export function outcomeText(outcome: ResourceOutcome, cancelledText?: string): string {
  const text = outcome.status === "cancelled" && cancelledText ? cancelledText : resultText(outcome);
  return outcome.keptConfigs?.length ? `${text}\n${product("setupKeptConfigs")} ${outcome.keptConfigs.join(", ")}` : text;
}

function resultText(outcome: ResourceOutcome): string {
  if (outcome.diagnosis) return diagnosisText(outcome.diagnosis);
  if (outcome.localFailure) return localFailureText(outcome.localFailure);
  // An intercepted HTTPS connection keeps its own advice (exclude this program from the filter).
  if (outcome.sourceFailure && outcome.messageKey !== "AutoSetup.httpsIntercepted") return sourcesFailedText(outcome.sourceFailure, outcome.followsDownloadSource);
  const text = resourceText(outcome.messageKey);
  return text.includes("%s") ? javaFormat(text, outcome.detail) : [text, outcome.detail].filter(Boolean).join("\n");
}
