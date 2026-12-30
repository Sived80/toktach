import assert from "node:assert/strict";
import { test } from "node:test";
import { readSettings } from "../src/model/settings.js";
import { readSnapshot } from "../src/model/snapshot.js";
import { buildRows } from "../src/model/view-state.js";
import { TEXTS } from "../src/text.js";

const NOW = 1_000_000;
const limit = (usedPercent, minutesLeft, windowMinutes = 300) => ({ usedPercent, windowMinutes, resetsAt: NOW + minutesLeft * 60 });
const ready = (id, ...limits) => ({ id, name: id.toUpperCase(), state: "ready", readAt: NOW - 60, limits });
const rows = (...providers) => buildRows(readSnapshot({ version: 1, providers }), NOW, readSettings({}), TEXTS.en.accounts);
const main = (...limits) => rows(ready("a", ...limits))[0].main;

test("the main limit is the one closest to its end", () => {
  const { percent, minutesLeft, windowMinutes, level } = main(limit(15, 9000, 10080), limit(94, 60));
  assert.deepEqual([percent, minutesLeft, windowMinutes, level], [94, 60, 300, "warning"]);
});

test("every limit is kept, the shortest window first", () => {
  const [row] = rows(ready("a", limit(94, 9000, 10080), limit(15, 60)));
  assert.deepEqual(row.limits.map((one) => one.windowMinutes), [300, 10080]);
});

test("a limit that has reset keeps its place, without its old number", () => {
  const [some, none] = rows(ready("a", limit(94, 0), limit(15, 10, 10080)), ready("b", limit(94, -5)));
  assert.deepEqual(some.limits.map((one) => [one.windowMinutes, one.percent, one.level]), [[300, null, "awaited"], [10080, 15, "ok"]]);
  assert.deepEqual([some.status, some.main.percent], ["limit", 15], "the fullest is one that is known");
  assert.deepEqual([none.status, none.main.percent, none.docked.length], ["awaited", null, 1]);
});

test("a window nobody has begun is zero, without a reset or a pace", () => {
  const [row] = rows(ready("a", { usedPercent: 0, windowMinutes: 300, resetsAt: null }));
  const { percent, level, resetsAt, minutesLeft, elapsed, pace } = row.main;
  assert.deepEqual([row.status, percent, level, resetsAt, minutesLeft, elapsed, pace], ["limit", 0, "ok", null, null, null, null]);
});

test("the window the user chose stays the one shown, also while its number is awaited", () => {
  const rowOf = (choice) => buildRows({ providers: [ready("a", limit(94, 0), limit(15, 10, 10080))] }, NOW, readSettings({ limit: choice }), {})[0];
  assert.deepEqual(["shortest", "longest", "all"].map((choice) => rowOf(choice).docked.map((one) => one.percent)), [[null], [15], [null, 15]]);
});

test("an AI with a problem and only awaited limits does not work", () => {
  assert.deepEqual(rows({ ...ready("a", limit(94, 0)), problem: "refused" }, ready("b", limit(94, 0))).map((row) => [row.id, row.works]), [["b", true], ["a", false]]);
});

test("levels change exactly at 80 and 95", () => {
  const levels = [0, 79.9, 80, 94.9, 95, 100].map((used) => main(limit(used, 5)).level);
  assert.deepEqual(levels, ["ok", "ok", "warning", "warning", "critical", "critical"]);
});

test("no limit and not available are states, never a zero", () => {
  const found = rows(
    { id: "a", name: "A", state: "no_limit", readAt: NOW, limits: [] },
    { id: "b", name: "B", state: "unavailable", readAt: null, limits: [], problem: "no_answer" },
  );
  assert.deepEqual(found.map((row) => [row.status, row.main]), [["no_limit", null], ["unavailable", null]]);
});

test("an AI with nothing to show and nothing wrong is left out, and the others keep their colour", () => {
  const silent = { id: "a", name: "A", state: "unavailable", readAt: null, limits: [] };
  const talking = { ...silent, id: "b", context: { usedPercent: 10, model: null, effort: null } };
  const found = rows(silent, talking, ready("c", limit(5, 50)));
  assert.deepEqual(found.map((row) => [row.id, row.place]), [["b", 1], ["c", 2]]);
});

test("the online AIs that work come first, then those with a problem, then those of this computer", () => {
  const off = (id, more) => ({ id, name: id, state: "unavailable", readAt: null, limits: [], problem: "not_running", ...more });
  const late = { ...ready("late", limit(5, 50)), problem: "too_long" };
  const found = rows(off("local", { runsHere: true }), off("broken"), late, ready("good", limit(5, 50)));
  assert.deepEqual(found.map((row) => [row.id, row.place]), [["late", 2], ["good", 3], ["broken", 1], ["local", 0]]);
});

test("the pace says when the quota ends, or that it lasts", () => {
  assert.deepEqual(main(limit(80, 150)).pace, { lasts: false, endsInMinutes: 37 });
  assert.deepEqual(main(limit(50, 150)).pace, { lasts: true });
  assert.deepEqual(main(limit(0, 150)).pace, { lasts: true });
  assert.deepEqual(main(limit(100, 150)).pace, { lasts: false, endsInMinutes: 0 });
});

test("no pace at the start of a window or from an old value", () => {
  assert.equal(main(limit(9, 271)).pace, null);
  assert.notEqual(main(limit(9, 270)).pace, null);
  assert.equal(rows({ ...ready("a", limit(80, 150)), readAt: NOW - 3600 })[0].main.pace, null);
});

test("a value read more than half an hour ago is marked as old", () => {
  const at = (minutes) => rows({ ...ready("a", limit(5, 50)), readAt: NOW - minutes * 60 })[0];
  assert.deepEqual([at(30).stale, at(31).stale, at(31).ageMinutes], [false, true, 31]);
  assert.equal(at(-5).ageMinutes, 0);
});

test("the main limit can be the shortest or the longest instead", () => {
  const provider = ready("a", limit(50, 9000, 10080), limit(94, 60), limit(10, 600, 1440));
  const windowOf = (choice) => buildRows({ providers: [provider] }, NOW, readSettings({ limit: choice }), {})[0].main.windowMinutes;
  assert.deepEqual(["tightest", "shortest", "longest"].map(windowOf), [300, 300, 10080]);
});

test("the user chooses where the warning starts and whether the context is shown", () => {
  const provider = { ...ready("a", limit(75, 150)), context: { usedPercent: 72, model: null, effort: null } };
  const rowOf = (settings) => buildRows({ providers: [provider] }, NOW, readSettings(settings), {})[0];
  assert.deepEqual([rowOf({}).main.level, rowOf({ warning: "70" }).main.level, rowOf({ warning: "70" }).context.level], ["ok", "warning", "warning"]);
  assert.equal(buildRows({ providers: [provider] }, NOW, { ...readSettings({}), context: "off" }, {})[0].context, null);
});

test("all the limits can be docked, and the fullest still stands for the provider", () => {
  const [row] = buildRows({ providers: [ready("a", limit(20, 9000, 10080), limit(44, 150))] }, NOW, readSettings({ limit: "all" }), {});
  assert.deepEqual([row.docked.map((one) => one.percent), row.main.percent], [[44, 20], 44]);
});

test("the share of the window already gone, but not beside an old value", () => {
  assert.equal(main(limit(44, 150)).elapsed, 50);
  assert.equal(main(limit(44, 300)).elapsed, 0);
  assert.equal(rows({ ...ready("a", limit(44, 150)), readAt: NOW - 3600 })[0].main.elapsed, null);
});

test("two accounts of an AI have one colour, their own names and only the second a hollow mark", () => {
  const terminal = { ...ready("a", limit(12, 50)), family: "a", account: "terminal" };
  const app = { ...ready("a", limit(71, 90)), id: "a-app", family: "a", account: "app" };
  const found = rows(terminal, app, ready("b", limit(5, 50)));
  assert.deepEqual(found.map(({ id, name, brand, place, second }) => [id, name, brand, place, second]), [
    ["a", "A terminal", "A", 0, false],
    ["a-app", "A app", "A", 0, true],
    ["b", "B", "B", 1, false],
  ]);
});

test("a number whose reset nobody says keeps its warning and has no pace", () => {
  const [row] = rows(ready("a", { usedPercent: 84, windowMinutes: 300, resetsAt: null }));
  const { percent, level, unsaid, minutesLeft, elapsed, pace } = row.main;
  assert.deepEqual([percent, level, unsaid, minutesLeft, elapsed, pace], [84, "warning", true, null, null, null]);
});

test("an AI is at rest when its numbers are old, or when no model is in memory", () => {
  const model = { name: "m", gigabytes: 4, onGpuPercent: 100, unloadsAt: null };
  const here = (id, loaded) => ({ id, name: id, state: "no_limit", readAt: NOW - 9000, runsHere: true, limits: [], local: { installed: 2, loaded } });
  const old = { ...ready("old", limit(10, 60)), readAt: NOW - 31 * 60 };
  const known = rows(ready("new", limit(10, 60)), old, { ...old, id: "broken", problem: "refused" }, here("empty", []), here("busy", [model]));
  assert.deepEqual(Object.fromEntries(known.map((row) => [row.id, row.resting])), { new: false, old: true, broken: false, empty: true, busy: false });
});
