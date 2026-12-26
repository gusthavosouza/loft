import { test } from "node:test";
import assert from "node:assert/strict";
import { CI_LOCKS_LINE, CI_LOCKS_PLACEHOLDER, sharedLines, withLock, withoutLock } from "../src/lib/ciLocks.ts";

test("each CI lock says which other projects list it too, or that none does", () => {
  const lines = sharedLines("kiln", [
    { name: "port:5432", projects: ["atlas"] },
    { name: "db:test", projects: [] },
    { name: "redis", projects: ["atlas", "forge"] },
    { name: "sim", projects: ["atlas", "forge", "mill"] },
  ]);
  assert.deepEqual(lines, [
    { text: "atlas lists `port:5432` too: its CI runs and kiln's never run together.", shared: true },
    { text: "No other project lists `db:test`.", shared: false },
    { text: "atlas and forge list `redis` too: their CI runs and kiln's never run together.", shared: true },
    { text: "atlas, forge and mill list `sim` too: their CI runs and kiln's never run together.", shared: true },
  ]);
  assert.deepEqual(sharedLines("kiln", []), [], "none listed: no line");
});

test("Add puts the typed name at the end, trimmed, and has nothing to add with an empty field", () => {
  assert.deepEqual(withLock(["port:5432"], " db:test "), ["port:5432", "db:test"]);
  assert.deepEqual(withLock([], "my port"), ["my port"], "the server says why it refuses one");
  assert.equal(withLock(["port:5432"], ""), null);
  assert.equal(withLock(["port:5432"], "   "), null);
  assert.deepEqual(withoutLock(["port:5432", "db:test"], "port:5432"), ["db:test"]);
});

test("the row's words", () => {
  assert.equal(CI_LOCKS_LINE, "Things two CI runs can't use at once, like a port or a database. Projects that list the same name never run together.");
  assert.equal(CI_LOCKS_PLACEHOLDER, "port:5432");
});
