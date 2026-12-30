import { grantsCapture } from "./commandQueue.ts";
import type { DesktopResult } from "./contract/client";
import type { CaptureAction } from "./contract/generated";

type Request = {
  connection?: string;
  action: CaptureAction;
  replied: boolean;
  published?: number;
};

type Projection = {
  seq: number;
  readboard: { logging: { connection: string } | null; capture: { saving: boolean } | null };
};

// The prompt and the diagnostics panel can both close before a request even
// leaves the queue. Only the workbench view establishes actual permission.
export class CaptureRequests extends EventTarget {
  private current: () => Projection;
  private change?: Request;
  private denial?: Request;

  constructor(current: () => Projection) {
    super();
    this.current = current;
  }

  get busy() { return !!(this.change || this.denial); }
  get allowing() { return this.change?.action === "Allow"; }
  get revoking() { return !!this.denial; }

  async send(connection: string | undefined, action: CaptureAction, issue: () => Promise<DesktopResult | null>) {
    const request: Request = { connection, action, replied: false };
    if (action === "Revoke") {
      if (this.denial) return;
      if (this.change && grantsCapture(this.change.action)) this.change = undefined;
      this.denial = request;
    } else {
      if (this.busy) return;
      this.change = request;
    }
    this.dispatchEvent(new Event("change"));
    try {
      const reply = await issue();
      request.published = reply?.captureView;
    } finally {
      request.replied = true;
      this.observe();
    }
  }

  // IPC replies and pushed views travel independently. Never make the workbench
  // queue wait for a view: a revocation must still be able to reach the host.
  observe() {
    if (!this.busy) return;
    const { seq, readboard } = this.current();
    const saving = readboard.capture?.saving;
    const applied = (r: Request) => r.replied && (r.published === undefined || seq >= r.published);
    const changed = this.change && !saving && (applied(this.change) || this.change.connection !== readboard.logging?.connection);
    const denied = this.denial && applied(this.denial);
    if (changed) this.change = undefined;
    if (denied) this.denial = undefined;
    if (changed || denied) this.dispatchEvent(new Event("change"));
  }
}
