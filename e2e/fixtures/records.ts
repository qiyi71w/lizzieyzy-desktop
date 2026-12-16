// The record fixtures the scenarios open, as repository-relative paths for `Session.fixture()`,
// which copies one into the scenario's folder. They are the core tests' own records; add a file
// under this folder only for a record no existing test provides.

/** A 61-move game of the core tests, with stored analysis so the win-rate graph has a point per
 *  move. */
export const GAME_61_MOVES = { path: "crates/lizzie-core/tests/fixtures/strength/seed12-kata-61.sgf", file: "seed12-kata-61.sgf", moves: 61 };
