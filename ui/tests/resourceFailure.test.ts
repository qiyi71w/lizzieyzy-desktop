// 引擎设置's failure window is titled by what the user asked for, in each language; the Java import
// preview shows its program folder row for missing engine files, a folder already given, or a
// remembered 智子 sign-in the core says the folder could find. Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { ImportEngineView, ResourceOperation } from "../src/contract/generated.ts";
import { product, setLanguage, t } from "../src/i18n/index.ts";
import { programFolderRow } from "../src/javaImportProgram.ts";
import { failureTitle, resourceText } from "../src/setup/setupText.ts";

// setLanguage also sets the document language.
Object.assign(globalThis, { document: { documentElement: {} } });

const LANGUAGES = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const;
type Language = (typeof LANGUAGES)[number];
const OPERATIONS: ResourceOperation[] = ["Inspect", "Download", "Verify", "ChooseLocalEngine", "RepairTensorRt", "CleanNvidiaCache", "ImportWeight", "ImportPackage", "ImportHumanSlModel", "RepairAnalysisConfig"];

// Each operation's initiating control text in the active language.
const CONTROL_LABEL: Record<ResourceOperation, () => string> = {
  Inspect: () => product("pkgRecheck"),
  Download: () => t("AutoSetup.downloadShort"),
  Verify: () => t("AutoSetup.engineValidation"),
  ChooseLocalEngine: () => t("AutoSetup.chooseExistingKataGo"),
  RepairTensorRt: () => t("AutoSetup.repairTensorRt"),
  CleanNvidiaCache: () => t("AutoSetup.cleanTensorRtCache"),
  ImportWeight: () => t("AutoSetup.importWeight"),
  ImportPackage: () => product("setupImportPackage"),
  ImportHumanSlModel: () => t("AutoSetup.importHumanSlModel"),
  RepairAnalysisConfig: () => t("AutoSetup.repairAnalysisConfig"),
};

/** Derives the action phrase tokens that `failureTitle(operation)` must carry from the initiating
 *  control's existing wording in `language`, without pinning whole translated titles. */
function expectedActionParts(operation: ResourceOperation, language: Language): string[] {
  let label = CONTROL_LABEL[operation]().replace(/…$/u, "").trim();
  if (operation === "Inspect") {
    // Strip the "again" modifier from the recheck button to get the base inspection action.
    label = label.replace(/^重新| again$|再| 다시|อีกครั้ง$/u, "").replace(/\s+/g, " ").trim();
  }
  if (language === "JaJp") {
    // Japanese titles nominalize `<object>を<verb>` into `<object>の<stem>`.
    const parts = label.split("を");
    if (parts.length === 2) {
      const object = parts[0].trim();
      const verb = parts[1].trim().replace(/(?:する|む)$/u, "");
      return [object, `の${verb}`];
    }
  }
  return [label];
}

function titleMatchesAction(title: string, parts: string[], language: Language): boolean {
  const haystack = language === "EnUs" ? title.toLowerCase() : title;
  let from = 0;
  for (const part of parts) {
    const needle = language === "EnUs" ? part.toLowerCase() : part;
    const at = haystack.indexOf(needle, from);
    if (at < 0) return false;
    from = at + needle.length;
  }
  return true;
}

test("each resource operation has its own failure title derived from its initiating control in every language", () => {
  for (const language of LANGUAGES) {
    setLanguage(language);
    const general = t("AutoSetup.failed");
    const titles = new Map(OPERATIONS.map((operation) => [operation, failureTitle(operation)]));
    assert.equal(new Set(titles.values()).size, OPERATIONS.length, `${language}: ${[...titles.values()].join(" | ")}`);
    for (const operation of OPERATIONS) {
      const title = titles.get(operation)!;
      const expected = expectedActionParts(operation, language);
      assert.ok(title && title !== general && !title.startsWith("setupFailed"), `${language} ${operation}: ${title}`);
      assert.ok(titleMatchesAction(title, expected, language), `${language} ${operation}: "${title}" should match ${JSON.stringify(expected)}`);
      // No other operation's title may satisfy this operation's expectation (catches any swap).
      for (const other of OPERATIONS) {
        if (other === operation) continue;
        const otherTitle = titles.get(other)!;
        assert.ok(!titleMatchesAction(otherTitle, expected, language), `${language}: ${other} ("${otherTitle}") must not satisfy ${operation} (${JSON.stringify(expected)})`);
      }
    }
  }
});

test("commands that run no task keep the general failure title", () => {
  for (const language of LANGUAGES) {
    setLanguage(language);
    for (const command of ["PlanSetup", "ApplySetup", "CancelTask", "EnableTensorRt"] as const) assert.equal(failureTitle(command), t("AutoSetup.failed"));
  }
});

test("default-entry import of an experimental backend package has a localized reason naming Experimental backends in every language", () => {
  for (const language of LANGUAGES) {
    setLanguage(language);
    const reason = resourceText("AutoSetup.importPackageExperimental");
    assert.ok(reason && reason !== "AutoSetup.importPackageExperimental" && reason !== t("AutoSetup.failed"), `${language}: ${reason}`);
    assert.ok(reason.includes(t("AutoSetup.experimentalBackends")), `${language}: ${reason}`);
  }
});

const engine = (problems: ImportEngineView["problems"]) => ({ problems }) as ImportEngineView;
const preview = (over: Partial<Parameters<typeof programFolderRow>[0]>) => programFolderRow({ engines: [], program_dir: null, program_dir_for_credentials: false, program_dir_refused: null, ...over });

test("the program folder row explains itself only when it could find a remembered sign-in", () => {
  assert.deepEqual(preview({ program_dir_for_credentials: true }), { shown: true, credentials: true });
  // Nothing remembered, already found, or another system: the core does not ask.
  assert.deepEqual(preview({}), { shown: false, credentials: false });
});

test("the program folder row stays for missing engine files and for a folder already given", () => {
  assert.deepEqual(preview({ engines: [engine([{ type: "ProgramNotFound", path: "katago" }])] }), { shown: true, credentials: false });
  assert.deepEqual(preview({ engines: [engine([{ type: "FileNotFound", option: "-model", path: "w.bin.gz" }])] }), { shown: true, credentials: false });
  assert.deepEqual(preview({ engines: [engine([{ type: "EmptyCommand" }])] }), { shown: false, credentials: false });
  assert.deepEqual(preview({ program_dir: "C:/LizzieYzy Next" }), { shown: true, credentials: false });
  assert.deepEqual(preview({ program_dir: "C:/LizzieYzy Next", program_dir_for_credentials: true }), { shown: true, credentials: true });
  // A folder left out as this program's own: the row stays so another folder can be given.
  assert.deepEqual(preview({ program_dir_refused: "/Applications/LizzieYzy Next.app" }), { shown: true, credentials: false });
});
