// 智子模型 offers the Gomoku weights the service starts without listing them (measured: renju,
// freestyle, standard) besides the service's list of models (the live service lists only Go
// weights), and a refresh keeps such a weight chosen. Weights the service does not start
// (bigboard, caro) are not added.
// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { unlistedServiceWeight, unlistedWeights } from "../src/cloud/weights.ts";

const GO_ONLY = [{ name: "10b384t" }, { name: "10b512t" }, { name: "11b768t" }];

test("a service list of Go weights only leaves renju, freestyle and standard to add, not bigboard or caro", () => {
  assert.deepEqual(unlistedWeights(GO_ONLY), ["renju", "freestyle", "standard"]);
});

test("a weight the service lists, in any spelling, is not added twice", () => {
  assert.deepEqual(unlistedWeights([...GO_ONLY, { name: "Renju" }, { name: "standard" }]), ["freestyle"]);
});

test("only the weights the service starts without listing them are kept without its list", () => {
  assert.equal(unlistedServiceWeight(" RENJU "), "renju");
  assert.equal(unlistedServiceWeight("Freestyle"), "freestyle");
  assert.equal(unlistedServiceWeight("caro"), undefined);
  assert.equal(unlistedServiceWeight("bigboard"), undefined);
  assert.equal(unlistedServiceWeight("10b512t"), undefined);
  assert.equal(unlistedServiceWeight("gomoku-exp-0412"), undefined);
});
