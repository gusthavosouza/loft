import { test } from "node:test";
import assert from "node:assert/strict";
import { agentFile, agentFileName, importPayload, MAX_AGENT_FILE, parseAgentFile, uniqueName } from "../src/lib/agentFile.ts";
import type { Agent } from "../src/lib/api.ts";

const agent = {
  id: "a1",
  name: "Loft Dev",
  group: "loft",
  project: "loft",
  projects: ["loft", "loft-workers"],
  role: "dev",
  prompt: "Build features for loft.",
  personality: "Direct.",
  model: "opus",
  interval_minutes: 60,
  quiet_hours: [{ days: [5, 6], start: "00:00", end: "23:59" }],
  avatar: { svg: "<svg xmlns=\"http://www.w3.org/2000/svg\"/>" },
  allowed_tools: ["Bash"],
  disallowed_tools: [],
  mcp_servers: { github: { env: { TOKEN: "secret" } } },
  permission_mode: "auto",
  session_id: "s1",
  memory_index: "memories",
  status_text: "Working on #978",
  total_cost_usd: 12,
  created_by: "lead",
} as unknown as Agent;

test("the export holds the agent's definition and none of what is private", () => {
  const f = agentFile(agent);
  assert.deepEqual(Object.keys(f).sort(), ["avatar", "interval_minutes", "loft_agent", "model", "name", "personality", "prompt", "quiet_hours", "role"]);
  assert.equal(f.loft_agent, 1);
  const text = JSON.stringify(f);
  for (const leak of ["a1", "loft-workers", "secret", "Bash", "s1", "memories", "Working on", "lead\"", "\"group\"", "\"projects\""]) {
    assert.ok(!text.includes(leak), `${leak} leaked: ${text}`);
  }
});

test("the file is named after the agent, with nothing a path could use", () => {
  assert.equal(agentFileName("Loft Dev"), "Loft Dev.loft-agent.json");
  assert.equal(agentFileName("../../etc/x"), "....etcx.loft-agent.json");
  assert.equal(agentFileName("///"), "agent.loft-agent.json");
});

test("export then import gives the same instructions, role, model, working hours and sticker, its schedule off", () => {
  const text = JSON.stringify(agentFile(agent), null, 2);
  const parsed = parseAgentFile(text, text.length);
  assert.ok("file" in parsed);
  assert.equal(parsed.file.interval_minutes, 60, "the file keeps the schedule");
  const { payload, notes } = importPayload(parsed.file, "acme", ["web"], []);
  assert.deepEqual(notes, ["Its schedule (every 1h) is off until you turn it on."]);
  assert.deepEqual(payload, {
    name: "Loft Dev", group: "acme", projects: ["web"], role: "dev", prompt: agent.prompt, personality: agent.personality,
    model: "opus", interval_minutes: 0, quiet_hours: agent.quiet_hours, avatar: agent.avatar,
  });
  // A manual agent has no schedule to turn off.
  assert.deepEqual(importPayload({ ...parsed.file, interval_minutes: 0 }, "", [], []).notes, []);
});

test("only known fields come through from a file", () => {
  const text = JSON.stringify({ ...agentFile(agent), mcp_servers: { x: {} }, permission_mode: "bypassPermissions", allowed_tools: ["*"] });
  const parsed = parseAgentFile(text, text.length);
  assert.ok("file" in parsed);
  const { payload } = importPayload(parsed.file, "", [], []);
  assert.ok(!("mcp_servers" in payload) && !("permission_mode" in payload) && !("allowed_tools" in payload));
});

test("a name already taken gets the first free suffix", () => {
  assert.equal(uniqueName("Loft Dev", ["Moss"]), "Loft Dev");
  assert.equal(uniqueName("Loft Dev", ["loft dev"]), "Loft Dev (2)");
  assert.equal(uniqueName("Loft Dev", ["Loft Dev", "Loft Dev (2)"]), "Loft Dev (3)");
  const parsed = parseAgentFile(JSON.stringify(agentFile(agent)), 10);
  assert.ok("file" in parsed);
  assert.equal(importPayload(parsed.file, "", [], ["Loft Dev"]).payload.name, "Loft Dev (2)");
});

test("a Lead always comes in as Custom, whatever the roster says, so no other agent loses the role", () => {
  const lead = { ...agentFile(agent), role: "lead", interval_minutes: 0 };
  for (const group of ["acme", "loft", ""]) {
    const { payload, notes } = importPayload(lead, group, [], []);
    assert.equal(payload.role, "custom", group);
    assert.deepEqual(notes, ["It comes in as Custom: make it Lead in its settings."]);
  }
});

test("invalid, oversized and newer files are refused with a plain message", () => {
  const ok = agentFile(agent);
  const refused = (text: string, size = text.length) => {
    const r = parseAgentFile(text, size);
    assert.ok("error" in r, text);
    return r.error;
  };
  assert.equal(refused("not json"), "This isn't a Loft agent file.");
  assert.equal(refused("[]"), "This isn't a Loft agent file.");
  assert.equal(refused(JSON.stringify({ name: "x" })), "This isn't a Loft agent file.");
  assert.equal(refused(JSON.stringify({ ...ok, loft_agent: "1" })), "This isn't a Loft agent file.");
  assert.equal(refused(JSON.stringify({ ...ok, name: "  " })), "This isn't a Loft agent file.");
  assert.equal(refused(JSON.stringify({ ...ok, prompt: 3 })), "This isn't a Loft agent file.");
  assert.equal(refused(JSON.stringify({ ...ok, interval_minutes: -5 })), "This isn't a Loft agent file.");
  assert.equal(refused(JSON.stringify({ ...ok, avatar: "<svg/>" })), "This isn't a Loft agent file.");
  assert.equal(refused(JSON.stringify({ ...ok, loft_agent: 2 })), "This agent file comes from a newer Loft: update Loft to import it.");
  assert.equal(refused(JSON.stringify(ok), MAX_AGENT_FILE + 1), "This file is too big for an agent file (over 256 KB).");
  // Roles and models this Loft knows (QA saw "wizard" shown raw).
  assert.equal(refused(JSON.stringify({ ...ok, role: "wizard" })), "This isn't a Loft agent file.");
  assert.equal(refused(JSON.stringify({ ...ok, model: "gpt-5" })), "This isn't a Loft agent file.");
  for (const role of ["lead", "dev", "code_reviewer", "qa", "security", "designer", "custom"]) assert.ok("file" in parseAgentFile(JSON.stringify({ ...ok, role }), 1), role);
  for (const model of ["haiku", "sonnet", "opus", "fable"]) assert.ok("file" in parseAgentFile(JSON.stringify({ ...ok, model }), 1), model);
  // Each working-hours window (security L1: `[null]` blanked the page).
  for (const bad of [[null], [{}], [1], [{ days: [7], start: "09:00", end: "17:00" }], [{ days: [1.5], start: "09:00", end: "17:00" }], [{ days: [1], start: "9", end: "17:00" }], [{ days: [1], start: "09:00", end: "24:00" }], [{ days: "1", start: "09:00", end: "17:00" }]]) {
    assert.equal(refused(JSON.stringify({ ...ok, quiet_hours: bad })), "This isn't a Loft agent file.", JSON.stringify(bad));
  }
  const extra = parseAgentFile(JSON.stringify({ ...ok, quiet_hours: [{ days: [0], start: "09:00", end: "17:00", x: 1 }] }), 1);
  assert.ok("file" in extra);
  assert.deepEqual(extra.file.quiet_hours, [{ days: [0], start: "09:00", end: "17:00" }]);
  // The name: at most 100 characters, no control characters (security N1).
  assert.ok("file" in parseAgentFile(JSON.stringify({ ...ok, name: "x".repeat(100) }), 1));
  assert.equal(refused(JSON.stringify({ ...ok, name: "x".repeat(101) })), "This isn't a Loft agent file.");
  assert.equal(refused(JSON.stringify({ ...ok, name: "Loft\nDev" })), "This isn't a Loft agent file.");
  assert.equal(refused(JSON.stringify({ ...ok, name: "Loft\u0007Dev" })), "This isn't a Loft agent file.");
  // Counted in characters, not UTF-16 units: 100 emoji pass, 101 don't.
  assert.ok("file" in parseAgentFile(JSON.stringify({ ...ok, name: "🤖".repeat(100) }), 1));
  assert.equal(refused(JSON.stringify({ ...ok, name: "🤖".repeat(101) })), "This isn't a Loft agent file.");
  // No invisible format characters or line separators, so it can't pass for another agent's name.
  for (const c of ["\u200b", "\u202e", "\u2066", "\ufeff", "\u2028", "\u2029"]) {
    assert.equal(refused(JSON.stringify({ ...ok, name: `Loft${c}Dev` })), "This isn't a Loft agent file.", JSON.stringify(c));
  }
  assert.ok("file" in parseAgentFile(JSON.stringify({ ...ok, name: "Zoë Ålund-Dev 2" }), 1), "letters with accents pass");
});
