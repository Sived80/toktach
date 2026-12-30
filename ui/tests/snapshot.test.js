import assert from "node:assert/strict";
import { test } from "node:test";
import { readSnapshot } from "../src/model/snapshot.js";

const limit = { usedPercent: 40, windowMinutes: 300, resetsAt: 2000 };
const provider = { id: "a", name: "A", runsHere: false, state: "ready", readAt: 1000, limits: [limit], context: null, facts: {}, local: null, problem: null, link: null, family: "a", account: null };
const read = (...providers) => readSnapshot({ version: 1, providers }).providers;

test("a good snapshot is read as it is, without unknown keys", () => {
  assert.deepEqual(read({ ...provider, secret: "x" }), [provider]);
});

test("another version or shape is refused, never guessed", () => {
  for (const raw of [null, 5, [], {}, { version: 2, providers: [] }, { version: 1, providers: {} }]) {
    assert.throws(() => readSnapshot(raw), /snapshot/, JSON.stringify(raw));
  }
});

test("a broken provider is unavailable and does not hide the others", () => {
  const broken = { id: "b", name: "B", state: "wonderful" };
  assert.deepEqual(read(broken, provider)[0], { id: "b", name: "B", runsHere: false, state: "unavailable", readAt: null, limits: [], context: null, facts: {}, local: null, problem: "no_data", link: null, family: "b", account: null });
  assert.equal(read(broken, provider)[1].state, "ready");
});

test("a problem not known here says only that there are no data", () => {
  const problems = ["not_running", "something new", 7, undefined].map((problem) => read({ ...provider, problem })[0].problem);
  assert.deepEqual(problems, ["not_running", "no_data", null, null]);
});

test("a provider without a name or an id cannot be shown", () => {
  assert.deepEqual(read({ ...provider, id: "" }, { ...provider, name: 7 }, null), []);
});

test("a limit with a value that makes no sense is dropped", () => {
  for (const bad of [{ usedPercent: "40" }, { usedPercent: -1 }, { usedPercent: NaN }, { windowMinutes: 0 }, { resetsAt: undefined }]) {
    assert.deepEqual(read({ ...provider, limits: [{ ...limit, ...bad }] })[0].limits, [], JSON.stringify(bad));
  }
  assert.equal(read({ ...provider, limits: [{ ...limit, usedPercent: 130 }] })[0].limits[0].usedPercent, 100);
});

test("only known facts that make sense are kept", () => {
  const facts = { version: "1.2", compactions: 0, credits: -1, tokens: 5, cost: "2" };
  assert.deepEqual(read({ ...provider, facts })[0].facts, { version: "1.2", compactions: 0 });
  assert.deepEqual(read({ ...provider, facts: { version: 7, compactions: 1.5 } })[0].facts, {});
  assert.equal(read({ ...provider, facts: { version: "x".repeat(99) } })[0].facts.version.length, 40);
});

test("a context needs a percentage; its model and effort are optional", () => {
  const contextOf = (context) => read({ ...provider, context })[0].context;
  assert.deepEqual(contextOf({ usedPercent: 38, model: "m", effort: "high", path: "x" }), { usedPercent: 38, model: "m", effort: "high" });
  assert.deepEqual(contextOf({ usedPercent: 130, model: 5 }), { usedPercent: 100, model: null, effort: null });
  assert.deepEqual([contextOf({ model: "m" }), contextOf("x"), contextOf({ usedPercent: -1 })], [null, null, null]);
});

test("the models of this computer are kept when they make sense", () => {
  const good = { name: "m", gigabytes: 4.6, gpuPercent: 100, unloadsAt: 2000 };
  const localOf = (local) => read({ ...provider, local })[0].local;
  assert.deepEqual(localOf({ installed: 5, loaded: [good, { name: "" }, { name: "n", gigabytes: -1, gpuPercent: 140 }] }), {
    installed: 5,
    memoryGigabytes: null,
    loaded: [good, { name: "n", gigabytes: null, gpuPercent: 100, unloadsAt: null }],
  });
  assert.deepEqual([16, 0, -1].map((memoryGigabytes) => localOf({ installed: 1, loaded: [], memoryGigabytes }).memoryGigabytes), [16, null, null]);
  assert.equal(localOf({ installed: "5", loaded: [] }), null);
  assert.equal(localOf({ installed: 0, loaded: [good] }).installed, 1, "what is loaded is installed");
});

test("a limit can be without a reset only when that is said", () => {
  const limitsOf = (some) => readSnapshot({ version: 1, providers: [{ id: "a", name: "A", state: "ready", readAt: 1, limits: [{ ...limit, ...some }] }] }).providers[0].limits;
  assert.deepEqual(limitsOf({ usedPercent: 0, resetsAt: null }), [{ usedPercent: 0, windowMinutes: 300, resetsAt: null }]);
  assert.deepEqual(limitsOf({ resetsAt: null }), [{ usedPercent: limit.usedPercent, windowMinutes: 300, resetsAt: null }]);
  assert.deepEqual(limitsOf({ usedPercent: 0, resetsAt: undefined }), []);
});

test("another way to the limits is kept only in a form known here", () => {
  const linkOf = (link) => read({ ...provider, link })[0].link;
  assert.deepEqual(linkOf({ state: "off", way: "setting", path: "x" }), { state: "off", way: "setting" });
  assert.deepEqual(linkOf({ state: "on", way: "choice" }), { state: "on", way: "choice" });
  assert.deepEqual(linkOf({ state: "on", way: "app" }), { state: "on", way: "app" });
  assert.deepEqual([linkOf({ state: "maybe", way: "setting" }), linkOf({ state: "on" }), linkOf("on")], [null, null, null]);
});

test("two accounts of an AI are told apart, and an account not known here is none", () => {
  const found = read(provider, { ...provider, id: "a-app", family: "a", account: "app" }, { ...provider, account: "work" });
  assert.deepEqual(found.map(({ family, account }) => [family, account]), [["a", null], ["a", "app"], ["a", null]]);
});
