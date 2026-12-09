import assert from "node:assert/strict";
import { test } from "node:test";
import { heldRestart, restartDisabled, restartHeld } from "../src/lib/restartButton.ts";

const s = (running_agents: number, why: string | null = null) => ({ running_agents, why });

test("the button is on when idle", () => assert.equal(restartDisabled(s(0), false), false));
test("it is off while agents run", () => assert.equal(restartDisabled(s(2, "2 agents are running; restarts when they finish"), false), true));
test("it is off while a restart is in progress", () => assert.equal(restartDisabled(s(0), true), true));
test("a failed restart frees it", () => assert.equal(restartDisabled(s(0, "restart failed: boom"), true), false));

test("a restart held by a sweep or clean says which and links to that run's log", () => {
  assert.deepEqual(heldRestart("sweeping"), { text: "Sweeping workspaces before the restart", log: "/settings/mac?log=sweep#workspaces" });
  assert.deepEqual(heldRestart("sweep"), { text: "Waiting for a sweep before the restart", log: "/settings/mac?log=sweep#workspaces" });
  assert.deepEqual(heldRestart("clean"), { text: "Waiting for a clean before the restart", log: "/settings/mac?log=clean#workspaces" });
});

test("a restart held by runs says how many, with no log", () => {
  assert.deepEqual(heldRestart("runs", 2), { text: "Waiting for 2 runs to finish before restarting", log: null });
  assert.deepEqual(heldRestart("runs", 1), { text: "Waiting for 1 run to finish before restarting", log: null });
  const since = "2026-12-04T10:00:00Z";
  assert.deepEqual(restartHeld({ before_restart: { what: "runs", since }, running_agents: 3 }), { text: "Waiting for 3 runs to finish before restarting", log: null, since });
});

test("the wait shows whenever before_restart is set, also while still updating", () => {
  const since = "2026-12-04T10:00:00Z";
  assert.deepEqual(restartHeld({ before_restart: { what: "sweeping", since } }), { text: "Sweeping workspaces before the restart", log: "/settings/mac?log=sweep#workspaces", since });
  assert.equal(restartHeld({ before_restart: null }), null);
  assert.equal(restartHeld({}), null);
});
