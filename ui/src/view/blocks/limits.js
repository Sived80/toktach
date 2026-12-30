/** A bar for each limit, with its number, when it resets and its window: the same in the panel and in the dashboard. */
import { formatDuration, formatInstant, formatPercent } from "../../model/format.js";
import { element } from "../dom.js";
import { gauge } from "../gauge.js";
import { sign } from "../icons.js";

/** The estimate in words: a tooltip, and part of what a screen reader says. */
function paceText(pace, text) {
  if (!pace) return null;
  return pace.lasts ? text.paceLasts : text.paceEnds(formatDuration(pace.endsInMinutes, text.units));
}

/** What a screen reader says of a limit, however it is drawn. */
function meterAttributes(row, limit, text) {
  const length = formatDuration(limit.windowMinutes, text.units);
  const left = limit.minutesLeft === null ? null : text.resetsIn(formatDuration(limit.minutesLeft, text.units));
  const resets = limit.unsaid ? text.unsaid(row.brand) : left;
  return {
    role: "meter",
    "data-level": limit.level,
    "aria-label": `${row.name}, ${text.window(length)}`,
    "aria-valuemin": 0,
    "aria-valuemax": 100,
    "aria-valuenow": Math.floor(limit.percent),
    "aria-valuetext": [formatPercent(limit.percent), resets, paceText(limit.pace, text)].filter(Boolean).join(", "),
  };
}

/** Only for a limit that would end before its reset, on its own bar. The words go where there is no room. */
function endsSign(document, { pace, percent }, text) {
  if (!pace || pace.lasts || percent >= 100) return [];
  const [words, left] = [element(document, "span", { class: "tt-words" }, text.endsIn), formatDuration(pace.endsInMinutes, text.units)];
  const value = element(document, "span", {}, words, left);
  return [sign(document, { name: text.signs.ends, icon: "ends", value, className: "tt-ends" })];
}

/** Its window has reset and nobody has said the new number yet. */
export const awaitedText = (limit, text) => `${text.window(formatDuration(limit.windowMinutes, text.units))}: ${text.awaited}`;

const DAY_MINUTES = 1440;
function limitGauge(document, row, limit, { text, now, bar, showEnds }) {
  const duration = (minutes) => formatDuration(minutes, text.units);
  const { signs } = text;
  const common = {
    figure: formatPercent(limit.percent),
    track: bar(document, { key: `${row.id} ${limit.windowMinutes}`, place: row.place, percent: limit.percent, elapsed: limit.elapsed }),
    left: sign(document, { name: signs.window, icon: limit.windowMinutes < DAY_MINUTES ? "hours" : "days", value: duration(limit.windowMinutes), className: "tt-window" }),
  };
  if (limit.percent === null) {
    const attributes = { role: "group", "data-level": limit.level, "aria-label": `${row.name}, ${awaitedText(limit, text)}` };
    return gauge(document, { ...common, attributes, right: [element(document, "span", { class: "tt-quiet" }, text.awaited)] });
  }
  const unsaid = () => [sign(document, { name: text.unsaid(row.brand), icon: "reset", value: "—", className: "tt-left" })];
  const resetSigns = () => [
    sign(document, { name: signs.reset, icon: "reset", value: duration(limit.minutesLeft), className: "tt-left" }),
    sign(document, { name: signs.instant, icon: "clock", value: formatInstant(limit.resetsAt, now, text.locale), className: "tt-instant" }),
  ];
  const parts = {
    ...common,
    attributes: { title: paceText(limit.pace, text), ...meterAttributes(row, limit, text) },
    right: [
      ...(showEnds ? endsSign(document, limit, text) : []),
      ...(limit.unsaid ? unsaid() : []),
      ...(limit.resetsAt === null ? [] : resetSigns()),
    ],
  };
  return gauge(document, parts);
}

function contextGauge(document, row, { text, bar }) {
  const { percent, level, model, effort } = row.context;
  const { signs } = text;
  const parts = {
    attributes: {
      role: "meter",
      "data-level": level,
      "aria-label": `${row.name}, ${signs.context}`,
      "aria-valuemin": 0,
      "aria-valuemax": 100,
      "aria-valuenow": Math.floor(percent),
      "aria-valuetext": [formatPercent(percent), model, effort].filter(Boolean).join(", "),
    },
    figure: formatPercent(percent),
    track: bar(document, { key: `${row.id} context`, place: row.place, percent }),
    left: sign(document, { name: signs.context, icon: "context", value: text.context, className: "tt-window" }),
    right: [
      ...(model ? [sign(document, { name: signs.model, icon: "model", value: model, className: "tt-model-name" })] : []),
      ...(effort ? [sign(document, { name: signs.effort, icon: "effort", value: effort, className: "tt-effort" })] : []),
    ],
  };
  return gauge(document, parts);
}

/** The limits, from the shortest window, and then the context of the last conversation. */
export function limitsBlock(document, row, context) {
  const gauges = row.limits.map((limit) => limitGauge(document, row, limit, context));
  if (row.context) gauges.push(contextGauge(document, row, context));
  return gauges.length === 0 ? null : element(document, "div", { class: "tt-limits" }, ...gauges);
}
