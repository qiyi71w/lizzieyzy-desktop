// Which choices of an import preview the next preview of the same settings starts with
// (ui/src/javaImportChoices.ts). Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { ImportEngineView, ImportPreviewView, ImportSlotView } from "../src/contract/generated.ts";
import { keptSwitches, switchSubjects, type ImportChoices } from "../src/javaImportChoices.ts";

const engine = (index: number, name: string, command = `ssh ${name} katago`) =>
  ({ index, name, command, credential: true, status: "Imported" }) as ImportEngineView;
const game = { status: "Imported" } as ImportSlotView;
const preview = (changes: Partial<ImportPreviewView> = {}) => ({
  engines: [engine(0, "Home"), engine(2, "Club")],
  commentary_credential: { source: "teacher.properties", base_url: "https://one.example" },
  analysis_ssh_credential: "user@host:22",
  cloud_credentials: { identifier: "account", token: true, password: true },
  contribution_credential: true, quick_link_credential: true, recovery: [game],
  ...changes,
}) as ImportPreviewView;
/** As left by a user who turned on the switches `keys` of `p`. */
const left = (p: ImportPreviewView, keys: string[]): ImportChoices =>
  ({ copy: true, configs: new Map(), program: null, on: new Set(keys.map((key) => switchSubjects(p).get(key)!)) });
const ALL = ["import-credential-0", "import-credential-2", "import-commentary-key", "import-analysis-ssh-password", "import-cloud-token",
  "import-cloud-password", "import-contribution-credentials", "import-quick-link-credentials", "import-recovery"];

test("the first preview of settings starts with every switch off", () => {
  assert.deepEqual([...keptSwitches(preview(), null)], []);
});

test("the next preview of the same settings keeps exactly the switches turned on", () => {
  for (const keys of [ALL, ["import-recovery"], ["import-credential-2", "import-cloud-password"], []]) {
    assert.deepEqual([...keptSwitches(preview(), left(preview(), keys))], keys);
  }
});

test("a switch the new preview no longer offers, or offers for something else, is off again", () => {
  const gone = preview({
    engines: [], commentary_credential: null, analysis_ssh_credential: null, cloud_credentials: null,
    contribution_credential: false, quick_link_credential: false, recovery: [{ status: "Incompatible" } as ImportSlotView],
  });
  assert.deepEqual([...keptSwitches(gone, left(preview(), ALL))], []);
  const other = preview({
    // The list moved up: another engine has the first one's place.
    engines: [engine(0, "Club"), engine(2, "Club", "ssh elsewhere katago")],
    commentary_credential: { source: "teacher.properties", base_url: "https://two.example" },
    analysis_ssh_credential: "other@host:22",
    cloud_credentials: { identifier: "another", token: true, password: true },
  });
  assert.deepEqual([...keptSwitches(other, left(preview(), ALL))], ["import-contribution-credentials", "import-quick-link-credentials", "import-recovery"]);
});
