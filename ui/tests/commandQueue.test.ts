import assert from "node:assert/strict";
import { test } from "node:test";
import { setImmediate } from "node:timers/promises";
import { CommandQueue } from "../src/commandQueue.ts";
import type { CaptureAction, Command } from "../src/contract/generated.ts";

const open: Command = { type: "ReadBoard", op: { type: "Open" } };
const capture = (action: CaptureAction, connection = "1"): Command => ({ type: "ReadBoard", op: {
  type: "Capture", connection, process_session_id: "P" + connection, generation: 1, session: 2, action,
} });
const zip: Command = { type: "ExportDiagnostics", selection: null, images: null };
const clear: Command = { type: "ClearDiagnosticHistory" };

function commands() {
  const queue = new CommandQueue();
  const sent: Command[] = [];
  function send(command: Command, hold?: Promise<void>) {
    const started = Promise.withResolvers<void>();
    const done = queue.run(command, async () => {
      sent.push(command);
      started.resolve();
      await hold;
      return { type: "Done" };
    });
    return { started: started.promise, done };
  }
  return { send, sent };
}

for (const history of [zip, clear]) {
  test(`${history.type} cannot let an old grant overtake a helper restart`, async () => {
    const { send, sent } = commands();
    const release = Promise.withResolvers<void>();
    await send(history, release.promise).started;
    send(open);
    const grant = send(capture("Allow"));
    release.resolve();
    await grant.done;
    assert.deepEqual(sent, [history, open, capture("Allow")]);
  });

  test(`only revocation passes ${history.type}; earlier pending grants stay cancelled`, async () => {
    const { send, sent } = commands();
    const release = Promise.withResolvers<void>();
    const refused = Promise.withResolvers<void>();
    await send(history, release.promise).started;
    send(open);
    send(capture("Allow"));
    send(capture("Boost"));
    send(capture("Normal"));
    send(capture("Clear"));
    send(capture({ Limits: { mib: 128, days: 3 } }));
    await send(capture("Revoke"), refused.promise).started;
    const fresh = send(capture("Allow", "2"));
    release.resolve();
    await setImmediate();
    assert.deepEqual(sent, [history, capture("Revoke")]);
    refused.resolve();
    await fresh.done;
    assert.deepEqual(sent, [history, capture("Revoke"), open, capture("Clear"),
      capture({ Limits: { mib: 128, days: 3 } }), capture("Allow", "2")]);
  });
}

test("a second disk wait cannot let revocation race an issued grant or another revocation", async () => {
  const { send, sent } = commands();
  const first = Promise.withResolvers<void>();
  const grant = Promise.withResolvers<void>();
  const second = Promise.withResolvers<void>();
  const revoke = Promise.withResolvers<void>();
  await send(zip, first.promise).started;
  const allowed = send(capture("Allow"), grant.promise);
  send(clear, second.promise);
  first.resolve();
  await allowed.started;
  const denial = send(capture("Revoke"), revoke.promise);
  send(capture("Allow"));
  const again = send(capture("Revoke"));
  const next = send({ type: "ToggleAnalysis" });
  await setImmediate();
  assert.deepEqual(sent, [zip, capture("Allow")]);
  grant.resolve();
  await denial.started;
  assert.deepEqual(sent, [zip, capture("Allow"), clear, capture("Revoke")]);
  revoke.resolve();
  await again.done;
  assert.deepEqual(sent.slice(3), [capture("Revoke"), capture("Revoke")]);
  second.resolve();
  await next.done;
  assert.deepEqual(sent.slice(5), [{ type: "ToggleAnalysis" }]);
});
