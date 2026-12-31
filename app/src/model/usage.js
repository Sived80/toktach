/**
 * What the dashboard knows about use over time: a plain record, version 1, described in
 * ui/README.md. Every list of a series follows the list of days; null means not known.
 */

const USAGE_VERSION = 1;
export const AMOUNTS = Object.freeze(["input", "output", "cached", "cost"]);
const MAX_DAYS = 92;
const MAX_SERIES = 64;
const MAX_TEXT = 64;
const DAY_MS = 86_400_000;
const DAY = /^\d{4}-\d{2}-\d{2}$/;

const isText = (value) => typeof value === "string" && value.trim() !== "";
const amount = (value) => (Number.isFinite(value) && value >= 0 ? value : null);
const isDay = (value) => DAY.test(value) && Number.isFinite(Date.parse(value));
/** Without gaps, so that the last seven values are the last seven days. */
const isCalendar = (days) =>
  days.length <= MAX_DAYS && days.every((day, index) => isDay(day) && (index === 0 || Date.parse(day) - Date.parse(days[index - 1]) === DAY_MS));

function refuse() {
  throw new TypeError("unknown usage form");
}

/** Leaving out a series would make every total too low without a word, so the record is refused. */
function readSeries(raw, days) {
  const { provider, model } = raw ?? {};
  const lists = [...AMOUNTS, "unpriced"].map((name) => [name, raw?.[name]]);
  const fits = lists.every(([, list]) => Array.isArray(list) && list.length === days.length);
  if (!isText(provider) || !isText(model) || !fits) refuse();
  return { provider, model: model.slice(0, MAX_TEXT), ...Object.fromEntries(lists.map(([name, list]) => [name, list.map(amount)])) };
}

/** What a euro is worth in dollars and on which day; without both the costs stay in dollars. */
function readEuro(raw) {
  const { dollars, on } = raw ?? {};
  return amount(dollars) && isDay(on) ? { dollars, on } : null;
}

/** The same record with its costs in euros, or as it is when the exchange is not known. */
export function inEuros(usage) {
  const { euro, series } = usage;
  if (!euro) return usage;
  const change = (cost) => (cost === null ? null : cost / euro.dollars);
  return { ...usage, currency: "EUR", series: series.map((one) => ({ ...one, cost: one.cost.map(change) })) };
}

export function readUsage(raw) {
  const { version, currency, pricesOn, euro, days, series } = raw ?? {};
  const known = version === USAGE_VERSION && currency === "USD" && isDay(pricesOn);
  if (!known || !Array.isArray(days) || !isCalendar(days) || !Array.isArray(series) || series.length > MAX_SERIES) refuse();
  return { currency, pricesOn, euro: readEuro(euro), days, series: series.map((one) => readSeries(one, days)) };
}
