/** The part that is always on screen: the colour of each provider, with its number over a small bar if it has one. */
import { formatDuration, formatPercent } from "../model/format.js";
import { awaitedText } from "./blocks/limits.js";
import { loadedFigure, loadedTrack } from "./blocks/local.js";
import { statusText } from "./blocks/status.js";
import { colorKey } from "./bars.js";
import { button, element } from "./dom.js";

function labelOf(row, text) {
  if (row.local) return `${row.name}, ${text.local.count(row.local.loaded.length, row.local.installed)}`;
  if (row.docked.length === 0) return `${row.name}, ${statusText(row, text) ?? text.status[row.status]}`;
  const resets = (minutesLeft) => (minutesLeft === null ? "" : `, ${text.resetsIn(formatDuration(minutesLeft, text.units))}`);
  const known = ({ percent, minutesLeft }) => `${formatPercent(percent)}${resets(minutesLeft)}`;
  const parts = row.docked.map((limit) => (limit.percent === null ? awaitedText(limit, text) : known(limit)));
  return `${row.name}${row.docked[0].percent === null ? "," : ""} ${parts.join("; ")}`;
}

/** `items` says what to do when the pointer enters or leaves an item, and when it is pressed. */
function item(document, id, items, attributes, ...children) {
  const node = button(
    document,
    { key: `item:${id}`, onPress: () => items.press(id), class: "tt-item", "data-item": id, ...attributes },
    ...children,
  );
  node.addEventListener("pointerenter", () => items.enter(id));
  node.addEventListener("pointerleave", () => items.leave());
  return node;
}

/** A small bar has room for fewer pieces than the one of the panel. */
const MAX_PIPS = 8;

/** The same number and bar of the panel, in small. */
const measure = (document, level, figure, track) =>
  element(document, "span", { class: "tt-measure", "data-level": level }, element(document, "span", { class: "tt-percent" }, figure), track);

/** The limits to show or, for an AI of this computer, its models in memory. `bar` comes from bars.js. */
function measuresOf(document, row, bar) {
  if (row.local) return [measure(document, row.local.loaded.length > 0 ? "ok" : "idle", loadedFigure(row.local), loadedTrack(document, row, bar, MAX_PIPS))];
  return row.docked.map(({ percent, level, elapsed }, index) =>
    measure(document, level, formatPercent(percent), bar(document, { key: `${row.id} ${index}`, place: row.place, percent, elapsed })),
  );
}

export function notchItem(document, row, { text, items, bar, named }) {
  const attributes = { "data-stale": row.stale, "aria-label": labelOf(row, text) };
  const name = named ? [element(document, "span", { class: "tt-label" }, row.name)] : [];
  return item(document, row.id, items, attributes, colorKey(document, row.place, row.second), ...name, ...measuresOf(document, row, bar));
}

export function notchMessage(document, id, message, items) {
  return item(document, id, items, {}, element(document, "span", { class: "tt-message" }, message));
}
