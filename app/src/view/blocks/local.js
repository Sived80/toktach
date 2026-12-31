/**
 * An AI that runs on this computer has no quota, but the same rows as the others: how many of its
 * models are in memory, how much of each one runs on the graphics card, and the memory they take.
 */
import { formatDuration, formatGigabytes, formatPercent } from "../../model/format.js";
import { accentOf, element } from "../dom.js";
import { gauge } from "../gauge.js";
import { sign } from "../icons.js";

/** With the models beside each other there is room for as many as the columns of the quotas. */
const SHOWN = 2;
/** More pieces than this would be too thin to count, and one bar is drawn instead. */
const MAX_PIPS = 40;

/** How many models are in memory, as text and as pieces to count: the same in the bar and in the panel. */
export const loadedFigure = ({ installed, loaded }) => `${loaded.length}/${installed}`;

export function loadedTrack(document, { id, place, local }, bar, most = MAX_PIPS) {
  const { installed, loaded } = local;
  if (installed > most) return bar(document, { key: `${id} local`, place, percent: (loaded.length / installed) * 100 });
  const pieces = Array.from({ length: installed }, (_, index) => element(document, "span", { class: "tt-pip", "data-lit": index < loaded.length }));
  return element(document, "span", { class: "tt-pips", "data-accent": accentOf(place) }, ...pieces);
}

/** A row is a drawing with one description, which is also its tooltip. */
const described = (name, words) => ({ role: "img", "aria-label": `${name}, ${words}`, title: words });

/** Without the memory of the computer there is no bar for what is in use, and its number goes here. */
function pool(document, row, used, { text, bar }) {
  const { name, local } = row;
  const { installed, loaded, memoryGigabytes } = local;
  const words = text.local.count(loaded.length, installed);
  return gauge(document, {
    attributes: described(name, words),
    figure: loadedFigure(local),
    left: sign(document, { name: words, icon: "models", value: text.local.models, className: "tt-window" }),
    right: used > 0 && memoryGigabytes === null ? [sign(document, { name: text.local.used, icon: "memory", value: formatGigabytes(used, text.locale) })] : [],
    track: loadedTrack(document, row, bar),
  });
}

function model(document, { id, place }, { name, gigabytes, gpuPercent, minutesLeft }, { text, bar }) {
  const { local } = text;
  const onCard = gpuPercent === null ? null : `${local.gpu}: ${formatPercent(gpuPercent)}`;
  const size = gigabytes === null ? null : formatGigabytes(gigabytes, text.locale);
  const left = minutesLeft === null ? null : formatDuration(minutesLeft, text.units);
  return gauge(document, {
    attributes: described(name, [onCard, size, left && `${local.unloads} ${left}`].filter(Boolean).join(", ") || local.models),
    figure: formatPercent(gpuPercent),
    left: sign(document, { name: local.gpu, icon: "gpu", value: "GPU", className: "tt-window" }),
    right: [
      sign(document, { name: text.signs.model, icon: "model", value: name, className: "tt-model-name" }),
      ...(left ? [sign(document, { name: local.unloads, icon: "reset", value: left, className: "tt-unloads" })] : []),
    ],
    track: bar(document, { key: `${id} ${name}`, place, percent: gpuPercent ?? 0 }),
  });
}

function memory(document, { id, name, place, local }, used, { text, bar }) {
  const [inUse, total] = [used, local.memoryGigabytes].map((value) => formatGigabytes(value, text.locale));
  return gauge(document, {
    attributes: { ...described(name, `${text.local.used}: ${inUse} ${text.local.of(total)}`), class: "tt-gauge tt-memory" },
    figure: inUse,
    left: sign(document, { name: text.local.used, icon: "memory", value: text.local.memory, className: "tt-window" }),
    right: [element(document, "span", { class: "tt-sign" }, text.local.of(total))],
    track: bar(document, { key: `${id} memory`, place, percent: Math.min(100, (used / local.memoryGigabytes) * 100) }),
  });
}

export function localBlock(document, row, context) {
  if (!row.local) return null;
  const { loaded, memoryGigabytes } = row.local;
  const used = loaded.reduce((sum, { gigabytes }) => sum + gigabytes, 0);
  const models = loaded.slice(0, SHOWN).map((one) => model(document, row, one, context));
  const nothing = element(document, "p", { class: "tt-message" }, context.text.local.nothing);
  return element(
    document,
    "div",
    { class: "tt-limits tt-local" },
    pool(document, row, used, context),
    ...(models.length > 0 ? models : [nothing]),
    ...(used > 0 && memoryGigabytes !== null ? [memory(document, row, used, context)] : []),
  );
}
