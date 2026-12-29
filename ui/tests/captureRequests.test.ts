import assert from "node:assert/strict";
import { test } from "node:test";
import { CaptureRequests } from "../src/captureRequests.ts";
import { CommandQueue } from "../src/commandQueue.ts";
import type { CaptureAction, Command } from "../src/contract/generated.ts";
import type { DesktopResult } from "../src/contract/client.ts";

function controls() {
  const view = { seq: 5, readboard: { logging: { connection: "1" }, capture: { saving: false } } };
  const requests = new CaptureRequests(() => view);
  const sent: CaptureAction[] = [];
  const queue = new CommandQueue();
  function change(action: CaptureAction, reply: Promise<DesktopResult | null>) {
    const connection = view.readboard.logging.connection;
    const command: Command = { type: "ReadBoard", op: { type: "Capture", action, connection,
      process_session_id: "P1", generation: 11, session: 12 } };
    return requests.send(connection, action, () => queue.run(command, () => {
      sent.push(action);
      return reply;
    }));
  }
  function apply(seq: number, saving: boolean) {
    view.seq = seq;
    view.readboard.capture.saving = saving;
    requests.observe();
  }
  return { requests, sent, queue, change, apply, view };
}

const done = Promise.resolve<DesktopResult>({ type: "Done" });

test("an unissued grant can be revoked and its late cancellation cannot retire a new decision", async () => {
  const { requests, sent, queue, change, apply } = controls();
  const disk = Promise.withResolvers<DesktopResult>();
  queue.run({ type: "ClearDiagnosticHistory" }, () => disk.promise);
  const old = change("Allow", done);
  assert.ok(requests.allowing);
  await change("Revoke", done);
  assert.deepEqual(sent, ["Revoke"]);
  assert.equal(requests.busy, false);
  const fresh = change("Allow", Promise.resolve({ type: "Done", captureView: 8 }));
  disk.resolve({ type: "Done" });
  await Promise.all([old, fresh]);
  assert.deepEqual(sent, ["Revoke", "Allow"]);
  assert.ok(requests.allowing);
  apply(9, false);
  assert.equal(requests.busy, false);
});

test("the grant stays revocable through its saving view in either delivery order", async () => {
  for (const early of [true, false]) {
    const { requests, change, apply, sent } = controls();
    const grant = change("Allow", Promise.resolve({ type: "Done", captureView: 7 }));
    if (early) apply(7, true);
    await grant;
    assert.ok(requests.allowing);
    if (!early) apply(7, true);
    assert.ok(requests.allowing);
    await change("Revoke", Promise.resolve({ type: "Done", captureView: 9 }));
    apply(8, false);
    assert.ok(requests.revoking);
    apply(9, false);
    assert.equal(requests.busy, false);
    assert.deepEqual(sent, ["Allow", "Revoke"]);
  }
});

test("a pending mutation blocks stale confirmations until the published generation is visible", async () => {
  const { requests, sent, change, apply } = controls();
  await change("Boost", Promise.resolve({ type: "Done", captureView: 7 }));
  apply(6, false);
  await change("Clear", done);
  await change({ Limits: { mib: 512, days: 1 } }, done);
  assert.deepEqual(sent, ["Boost"]);
  apply(7, false);
  assert.equal(requests.busy, false);
  await change("Clear", done);
  assert.deepEqual(sent, ["Boost", "Clear"]);
});

test("failed, refused and obsolete requests do not lock a new helper", async () => {
  const { requests, view, apply, change } = controls();
  await change("Allow", Promise.resolve(null));
  assert.equal(requests.busy, false);
  await change("Allow", Promise.resolve({ type: "Unchanged" }));
  assert.equal(requests.busy, false);
  const reply = Promise.withResolvers<DesktopResult>();
  const old = change("Allow", reply.promise);
  view.readboard.logging.connection = "2";
  apply(6, false);
  assert.equal(requests.busy, false);
  reply.resolve({ type: "Unchanged" });
  await old;
  await change("Allow", Promise.resolve({ type: "Done", captureView: 7 }));
  apply(7, true);
  apply(8, false);
  assert.equal(requests.busy, false);
});
