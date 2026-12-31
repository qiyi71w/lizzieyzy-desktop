import type { DesktopResult } from "./contract/client";
import type { CaptureAction, Command } from "./contract/generated";

export function grantsCapture(action: CaptureAction | null) {
  return action === "Allow" || action === "Boost" || action === "Normal";
}

// Each disk operation opens a bypass only for revocation. Its entry fence is
// the preceding workbench command (including any grant already in flight).
// Its exit fence keeps later commands behind both the disk and all revocations.
export class CommandQueue {
  private tail: Promise<unknown> = Promise.resolve();
  private history: { fence: Promise<unknown> }[] = [];
  private consent = 0;

  get pending() { return this.tail; }

  run(command: Command, send: () => Promise<DesktopResult | null>): Promise<DesktopResult | null> {
    const action = command.type === "ReadBoard" && command.op.type === "Capture" ? command.op.action : null;
    if (action === "Revoke") {
      this.consent++;
      const first = this.history[0];
      if (first) {
        const next = first.fence.then(send);
        first.fence = next;
        return next;
      }
    }

    const before = this.tail;
    const grant = grantsCapture(action);
    const consent = this.consent;
    const next = before.then(() => grant && consent !== this.consent ? null : send());
    if (command.type === "ExportDiagnostics" || command.type === "ClearDiagnosticHistory") {
      const wait = { fence: before };
      this.history.push(wait);
      this.tail = next.then(async () => {
        // Another revocation can join while the previous one is settling.
        let fence;
        do {
          fence = wait.fence;
          await fence;
        } while (wait.fence !== fence);
        this.history.shift();
      });
    } else {
      this.tail = next;
    }
    return next;
  }
}
