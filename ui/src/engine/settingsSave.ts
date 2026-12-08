// What 综合设置 sends while 野狐 AI 直连 has the engine, and what it makes of the core's answers.
// The core decides which commands it refuses then (`Fox.conflict`); nothing here lists them.
// Outside 野狐 AI 直连 everything goes as it always did.
import type { Command, CommandResult } from "../contract/generated";

/** Sends a command and resolves to its result, null when it failed. A refusal is shown to the
 *  user unless `presented` returns true for its message key: the caller then shows it itself. */
export type Send = (command: Command, presented?: (key: string) => boolean) => Promise<CommandResult | null>;

/** A command of 保存设置: saved, kept as it was because 野狐 AI 直连 has the engine, or failed
 *  (the save stops and the dialog stays open). */
export type Sent = "saved" | "kept" | "failed";

/** 保存设置 as the parts of the dialog that save with it use it. */
export interface PageSave {
  /** Sends one command of the save; `names` are the settings it carries, as their rows name
   *  them. Only "failed" stops the save. */
  send(command: Command, names: string[]): Promise<Sent>;
  /** The row names of those `controls` whose value was edited since the dialog opened. */
  edited(...controls: Element[]): string[];
}

/** The core's refusal of a command while 野狐 AI 直连 has the engine. */
const FOX_REFUSAL = "Fox.conflict";

/** No engine analyses while 综合设置 is open (LizzieFrame.openConfigDialog2): asks for the pause
 *  and resolves to what takes it back. While 野狐 AI 直连 has the engine (`fox`) the pause is not
 *  asked for, and one that was not asked for is not taken back. */
export async function holdAnalysis(fox: boolean, send: Send): Promise<() => Promise<void>> {
  if (fox) return async () => {};
  await send({ type: "HoldAnalysis", held: true });
  return async () => {
    await send({ type: "HoldAnalysis", held: false });
  };
}

/** One 保存设置. `fox`: 野狐 AI 直连 has the engine. */
export class SettingsSave {
  /** The settings the core kept as they were because of 野狐 AI 直连, each once, in the order
   *  they were met. */
  readonly kept: string[] = [];
  readonly fox: boolean;
  /** The message key of the refusal inside the last failed command's own result (a `Resource`
   *  command's `Refused`), which no message showed: the caller says why at the field. */
  refused: string | null = null;
  private readonly run: Send;

  constructor(fox: boolean, run: Send) {
    this.fox = fox;
    this.run = run;
  }

  /** Whether a group of settings is sent. During 野狐 AI 直连 only one edited since the dialog
   *  opened (`edited`); otherwise as before (`before`), which for 网络代理 and the analysis
   *  settings includes values nobody edited. */
  sends(edited: boolean, before: boolean): boolean {
    return this.fox ? edited : before;
  }

  /** Sends one command of the save. `names` are the settings it carries, as their rows name
   *  them. During 野狐 AI 直连 a command the core refuses for it is not an error: its settings
   *  join `kept`, no message shows, and the save goes on. */
  async send(command: Command, names: string[]): Promise<Sent> {
    this.refused = null;
    const result = this.fox ? await this.run(command, (key) => key === FOX_REFUSAL) : await this.run(command);
    if (!result) return "failed";
    const key = result.type === "Refused" ? result.message_key
      : result.type === "Resource" && result.result.type === "Refused" ? result.result.message_key : null;
    if (key === null) return "saved";
    if (this.fox && key === FOX_REFUSAL) {
      for (const name of names) if (!this.kept.includes(name)) this.kept.push(name);
      return "kept";
    }
    if (result.type === "Resource") this.refused = key;
    return "failed";
  }
}
