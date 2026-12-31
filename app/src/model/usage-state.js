/** From a record of use and the choices to what the dashboard shows. Pure. */
import { AMOUNTS } from "./usage.js";

/** The choices of the dashboard. The first value of each is the default. */
export const USAGE_OPTIONS = Object.freeze({
  measure: ["cost", "tokens"],
  period: ["7", "30"],
});

/**
 * Adds what is known. `value` is null when nothing is; `partial` says that something is missing,
 * so the true amount can only be higher.
 */
function sum(amounts) {
  const known = amounts.filter(({ value }) => value !== null);
  return {
    value: known.length === 0 ? null : known.reduce((total, { value }) => total + value, 0),
    partial: amounts.some(({ value, partial }) => partial || value === null),
  };
}

/** A missing cost is explained when the responses without a price are counted beside it. */
const readAmount = (one, name, index) => {
  const value = one[name][index];
  return { value, partial: value === null && !(name === "cost" && one.unpriced[index] > 0) };
};

/** The amounts of some series from one day to another. */
function totalsOf(series, from, to) {
  const indexes = Array.from({ length: to - from }, (_, index) => from + index);
  const total = (name) => {
    const amounts = series.flatMap((one) => indexes.map((index) => readAmount(one, name, index)));
    return { value: sum(amounts).value, partial: amounts.some(({ partial }) => partial) };
  };
  return {
    ...Object.fromEntries(AMOUNTS.map((name) => [name, total(name)])),
    unpriced: total("unpriced").value ?? 0,
  };
}

const MEASURE = {
  cost: (totals) => totals.cost,
  tokens: (totals) => sum([totals.input, totals.output, totals.cached]),
};

/** The least round number that is not below the value, and whose half is short to write. */
const STEPS = [1, 2, 3, 4, 6, 8, 10];
export function roundTop(value) {
  if (!(value > 0)) return null;
  const ten = 10 ** Math.floor(Math.log10(value));
  return (STEPS.find((step) => step * ten >= value) ?? 10) * ten;
}

/** Every provider keeps its place, and so its colour, whatever is chosen. The use of two accounts of an AI is one. */
function placesOf(series, providers) {
  const others = [...new Set(series.map((one) => one.provider))].filter((id) => !providers.some((one) => one.id === id));
  const heads = providers.filter(({ id, family }) => family === id);
  return [...heads, ...others.map((id) => ({ id, name: id }))].map(({ id, name }, place) => ({ id, name, place }));
}

const wasUsed = (model) => model.unpriced > 0 || AMOUNTS.some((name) => model[name].value !== 0);

/** The page has no scrolling, so the smallest models share the last row. */
const MAX_ROWS = 8;
function fold(models, rowOf) {
  if (models.length <= MAX_ROWS) return models;
  const others = models.slice(MAX_ROWS - 1);
  return [...models.slice(0, MAX_ROWS - 1), rowOf({ place: null, model: null, count: others.length }, others.flatMap((one) => one.series))];
}

/** `providers` are those of the snapshot, for their names and places. */
export function buildUsage(usage, providers, { measure, period }) {
  const end = usage.days.length;
  const start = Math.max(0, end - Number(period));
  const groups = placesOf(usage.series, providers)
    .map((provider) => ({ ...provider, series: usage.series.filter((one) => one.provider === provider.id) }))
    .filter(({ series }) => series.length > 0);
  const span = (from, to) => {
    const totals = totalsOf(usage.series, from, to);
    return {
      total: MEASURE[measure](totals),
      parts: groups.map(({ name, place, series }) => ({ name, place, amount: MEASURE[measure](totalsOf(series, from, to)) })),
      unpriced: measure === "cost" ? totals.unpriced : 0,
    };
  };
  const days = usage.days.slice(start).map((day, index) => ({ day, ...span(start + index, start + index + 1) }));
  const rowOf = (names, series) => {
    const totals = totalsOf(series, start, end);
    return { ...names, series, ...totals, amount: MEASURE[measure](totals) };
  };
  const models = groups
    .flatMap(({ place, series }) => series.map((one) => rowOf({ place, model: one.model }, [one])))
    .filter(wasUsed)
    .sort((a, b) => (b.amount.value ?? -1) - (a.amount.value ?? -1));
  return { ...span(start, end), days, models: fold(models, rowOf), top: roundTop(Math.max(0, ...days.map((day) => day.total.value ?? 0))) };
}
