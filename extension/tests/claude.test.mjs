import assert from "node:assert/strict";
import { test } from "node:test";
import { readFileSync } from "node:fs";

const code = readFileSync(new URL("../claude/hooks/register.js", import.meta.url), "utf8");
const { register } = await import(`data:text/javascript,${encodeURIComponent(code)}`);

const LIMITS = [
  { kind: "five_hour", percentUsed: 76, resetsAt: "2026-12-28T13:10:00.000Z" },
  { kind: "seven_day", percentUsed: 43.5 },
  { kind: "spend_limit", percentUsed: 9 },
];

/** What is written when a session with these variables is measured. */
async function measured(event, env = { HOME: "/h" }, write = async () => {}, model = async () => "claude-opus-5-6[1m]") {
  const written = [];
  const $ = {
    env: { get: async (name) => env[name] },
    session: { model },
    clock: { now: async () => 1_000 },
    fs: { write: async (path, text) => { written.push([path, JSON.parse(text)]); await write(); } },
  };
  let hook;
  register((_, found) => { hook = found; });
  assert.equal(await hook($, event, async (e) => e), event, "the session goes on");
  return written;
}

const CONTEXT = { window: 1_000_000, tokens: 77 };

test("a response writes the two windows, the size of the context and nothing else", async () => {
  const document = { at: 1_000, context: { model: "claude-opus-5-6", window: 1_000_000 }, five_hour: { percentUsed: 76, resetsAt: "2026-12-28T13:10:00.000Z" }, seven_day: { percentUsed: 43.5, resetsAt: null } };
  const event = { rateLimits: LIMITS, changed: ["cost"], context: CONTEXT, other: "private" };
  assert.deepEqual(await measured(event), [["/h/.toktach/claude-limits.json", document]]);
  assert.equal((await measured(event, { HOME: "/x", USERPROFILE: "D:/h" }))[0][0], "D:/h/.toktach/claude-limits.json");
});

test("the app, which can have another account, has a file of its own", async () => {
  const [[path, document]] = await measured({ rateLimits: LIMITS, changed: ["cost"], context: CONTEXT }, { HOME: "/a", CLAUDE_CODE_ENTRYPOINT: "claude-desktop" });
  assert.deepEqual([path, document.five_hour.percentUsed], ["/a/.toktach/claude-app-limits.json", 76]);
});

test("nothing is written without a new response or without limits", async () => {
  assert.deepEqual(await measured({ rateLimits: LIMITS, changed: ["promptCache", "context"], context: CONTEXT }), []);
  assert.deepEqual(await measured({ rateLimits: [LIMITS[2]], changed: ["cost"], context: CONTEXT }), []);
});

test("a file that cannot be written does not stop the session", async () => {
  const failing = async () => { throw new Error("full"); };
  assert.equal((await measured({ rateLimits: LIMITS, changed: ["rateLimits"], context: CONTEXT }, undefined, failing)).length, 1);
});

test("the limits are written also when the model is not told", async () => {
  const silent = async () => { throw new Error("denied"); };
  const [[, document]] = await measured({ rateLimits: LIMITS, changed: ["cost"], context: CONTEXT }, undefined, undefined, silent);
  assert.deepEqual([document.context, document.seven_day.percentUsed], [null, 43.5]);
});
