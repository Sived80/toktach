import assert from "node:assert/strict";
import { test } from "node:test";
import { formatAmount, formatCount, formatDay, formatMoney } from "../src/model/format.js";
import { inEuros, readUsage } from "../src/model/usage.js";
import { buildUsage, roundTop } from "../src/model/usage-state.js";

const days = Array.from({ length: 10 }, (_, index) => `2026-12-${10 + index}`);
const flat = (value) => days.map(() => value);
const series = (provider, model, part = {}) => ({ provider, model, input: flat(1), output: flat(2), cached: flat(3), cost: flat(4), unpriced: flat(0), ...part });
const record = (...list) => ({ version: 1, currency: "USD", pricesOn: "2026-12-27", days, series: list });
const build = (list, choices = {}, rows = []) => buildUsage(readUsage(record(...list)), rows, { measure: "cost", period: "7", ...choices });

test("a good record is read as it is, without unknown keys", () => {
  const good = record(series("a", "m"));
  assert.deepEqual(readUsage({ ...good, secret: 1, series: [{ ...good.series[0], path: "x" }] }), { currency: "USD", pricesOn: "2026-12-27", euro: null, days, series: good.series });
});

test("the costs in euros are those in dollars at the exchange of the record, and only them", () => {
  const euro = { dollars: 1.25, on: "2026-12-28" };
  const read = readUsage({ ...record(series("a", "m", { cost: [null, 10, ...flat(5).slice(2)] })), euro });
  const [before, after] = [read, inEuros(read)];
  assert.deepEqual([after.currency, after.euro, after.series[0].cost.slice(0, 3)], ["EUR", euro, [null, 8, 4]]);
  assert.deepEqual([after.series[0].input, before.currency, before.series[0].cost[1]], [before.series[0].input, "USD", 10]);
});

test("without an exchange that can be trusted the costs stay in dollars", () => {
  for (const euro of [undefined, null, {}, { dollars: 0, on: "2026-12-28" }, { dollars: "1", on: "2026-12-28" }, { dollars: 1.1, on: "now" }]) {
    const read = readUsage({ ...record(series("a", "m")), euro });
    assert.deepEqual([read.euro, inEuros(read)], [null, read]);
  }
});

test("another version or shape is refused, never guessed", () => {
  const good = record();
  const bad = [null, {}, { ...good, version: 2 }, { ...good, currency: "EUR" }, { ...good, pricesOn: "now" }, { ...good, days: [...days].reverse() }];
  for (const raw of [...bad, { ...good, days: ["2026-13-01"] }, { ...good, days: [days[0], days[0]] }, { ...good, days: [days[0], days[2]] }, { ...good, series: null }]) {
    assert.throws(() => readUsage(raw), /usage/, JSON.stringify(raw));
  }
});

test("a record with a series it cannot place, or with too many, is refused whole", () => {
  const many = Array.from({ length: 65 }, (_, index) => series("a", `m${index}`));
  for (const list of [[series("a", "m", { cost: [1] })], [series("", "m")], [series("a", 5)], many]) {
    assert.throws(() => readUsage(record(...list)), /usage/);
  }
});

test("a bad number is not known", () => {
  const odd = [-1, "4", NaN, null, ...flat(1).slice(4)];
  assert.deepEqual(readUsage(record(series("a", "m", { cost: odd }))).series[0].cost.slice(0, 5), [null, null, null, null, 1]);
});

test("only the chosen period is added up", () => {
  const list = [series("a", "m"), series("b", "n")];
  assert.deepEqual([build(list).total.value, build(list).days.length, build(list).days[0].day], [56, 7, days[3]]);
  assert.deepEqual([build(list, { period: "30" }).total.value, build(list, { period: "30" }).days.length], [80, 10]);
  assert.equal(build(list, { measure: "tokens" }).total.value, 84);
});

test("what is not known is never a zero, and is still listed", () => {
  const nothing = { input: flat(null), output: flat(null), cached: flat(null), cost: flat(null), unpriced: flat(2) };
  const state = build([series("a", "m", nothing)]);
  assert.deepEqual([state.total.value, state.days[0].total.value, state.models[0].cost.value, state.unpriced, state.top], [null, null, null, 14, null]);
  const mixed = build([series("a", "m", nothing), series("a", "n")]);
  assert.deepEqual([mixed.total, mixed.unpriced, mixed.models.length], [{ value: 28, partial: false }, 14, 2]);
});

test("a sum with something missing says so, unless the missing price is counted", () => {
  const missing = build([series("a", "m", { cost: flat(null) }), series("a", "n")]);
  assert.deepEqual(missing.total, { value: 28, partial: true });
  const tokens = build([series("a", "m", { output: flat(null) })], { measure: "tokens" });
  assert.deepEqual(tokens.total, { value: 28, partial: true });
  assert.deepEqual([tokens.models[0].input.partial, tokens.models[0].output], [false, { value: null, partial: true }]);
});

test("responses without a price are said only beside a cost", () => {
  const list = [series("a", "m", { unpriced: flat(1) })];
  assert.deepEqual([build(list).unpriced, build(list, { measure: "tokens" }).unpriced], [7, 0]);
});

test("a provider keeps its place, and so its colour, whatever is shown", () => {
  const rows = [{ id: "x", name: "X", family: "x" }, { id: "x-app", name: "X", family: "x" }, { id: "b", name: "Bee", family: "b" }];
  const { parts } = build([series("a", "m"), series("b", "n")], {}, rows);
  assert.deepEqual(parts.map(({ name, place }) => [name, place]), [["Bee", 1], ["a", 2]]);
});

test("the largest model comes first, one without a price last, and an unused one is left out", () => {
  const list = [series("a", "none", { cost: flat(null) }), series("a", "small", { cost: flat(1) }), series("a", "large")];
  const unused = series("a", "unused", { input: flat(0), output: flat(0), cached: flat(0), cost: flat(0) });
  assert.deepEqual(build([...list, unused]).models.map((one) => one.model), ["large", "small", "none"]);
});

test("the top of the scale is round and never below the highest day", () => {
  assert.deepEqual([0, 1, 7, 50, 58, 81, 1200].map(roundTop), [null, 1, 8, 60, 60, 100, 2000]);
});

test("money, counts and days are short, and a missing number is a dash", () => {
  assert.deepEqual([formatMoney(82.361, "USD", "en"), formatMoney(50, "USD", "en", { short: true }), formatMoney(1.5, "USD", "en", { short: true }), formatMoney(null, "USD", "en")], ["$82.36", "$50", "$1.50", "\u2013"]);
  assert.deepEqual([formatCount(4_210_000, "en"), formatCount(null, "en")], ["4.2M", "\u2013"]);
  assert.deepEqual([formatMoney(0.004, "USD", "en"), formatMoney(0, "USD", "en")], ["<$0.01", "$0.00"]);
  assert.deepEqual([formatAmount({ value: 5, partial: true }, String), formatAmount({ value: 5, partial: false }, String)], ["\u2265 5", "5"]);
  assert.equal(formatDay("2026-12-07", "en"), "Dec 7");
});

test("beyond eight rows the smallest models share the last one, and nothing is lost", () => {
  const list = Array.from({ length: 10 }, (_, index) => series(index % 2 ? "a" : "b", `m${index}`, { cost: flat(index + 1) }));
  const { models, total } = build(list);
  assert.deepEqual([models.length, models[0].model, models[7].model, models[7].count, models[7].place], [8, "m9", null, 3, null]);
  assert.equal(models.reduce((sum, one) => sum + one.cost.value, 0), total.value);
  assert.equal(build(list.slice(0, 8)).models.at(-1).model, "m0");
});
