// 引擎设置's failure window is titled by what the user asked for, in each language; the Java import
// preview shows its program folder row for missing engine files, a folder already given, or a
// remembered 智子 sign-in the core says the folder could find. Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { ImportEngineView, ResourceOperation } from "../src/contract/generated.ts";
import { setLanguage, t } from "../src/i18n/index.ts";
import { programFolderRow } from "../src/javaImportProgram.ts";
import { failureTitle, resourceText } from "../src/setup/setupText.ts";

// setLanguage also sets the document language.
Object.assign(globalThis, { document: { documentElement: {} } });

const LANGUAGES = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const;
const OPERATIONS: ResourceOperation[] = ["Inspect", "Download", "Verify", "ChooseLocalEngine", "RepairTensorRt", "CleanNvidiaCache", "ImportWeight", "ImportPackage", "ImportHumanSlModel", "RepairAnalysisConfig"];

test("each resource operation has its own failure title in every language", () => {
  for (const language of LANGUAGES) {
    setLanguage(language);
    const general = t("AutoSetup.failed");
    const titles = OPERATIONS.map((operation) => failureTitle(operation));
    assert.equal(new Set(titles).size, OPERATIONS.length, `${language}: ${titles.join(" | ")}`);
    for (const title of titles) assert.ok(title && title !== general && !title.startsWith("setupFailed"), `${language}: ${title}`);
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
