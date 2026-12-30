/** The drawing behind the chart: one layer for each provider, on top of the ones before. */
import { areaPath, linePath, pieces, resample, runs } from "../../model/curve.js";
import { accentOf, shape } from "../dom.js";

const SIZE = 1000;
let drawings = 0;

/** For each provider, where its layer starts and ends each day, as a share of the scale. */
export function stackOf({ days, parts, top }) {
  const heights = days.map(() => 0);
  return parts.map(({ place }, index) => ({
    place,
    bounds: days.map((day, at) => {
      if (day.total.value === null || top === null) return null;
      const low = heights[at];
      heights[at] += (day.parts[index].amount.value ?? 0) / top;
      return [low, heights[at]];
    }),
  }));
}

const flat = (bounds, edge) => bounds.map((bound) => (bound === null ? 0 : bound[edge]));

/** A shape between two stacks; a provider that was not there grows from the ground. */
export function between(before, after, part) {
  return after.map(({ place, bounds }) => {
    const old = before.find((layer) => layer.place === place)?.bounds ?? [];
    const [low, high] = [0, 1].map((edge) => resample(flat(old, edge), bounds.length));
    const mix = (from, to) => from + (to - from) * part;
    return { place, bounds: bounds.map((bound, at) => bound && [mix(low[at], bound[0]), mix(high[at], bound[1])]) };
  });
}

function layer(document, id, place) {
  const stop = (offset, opacity) => shape(document, "stop", { offset, "stop-opacity": opacity });
  const fade = shape(document, "linearGradient", { id, gradientUnits: "userSpaceOnUse", x1: 0, y1: 0, x2: 0, y2: SIZE }, stop(0, 0.6), stop(1, 0.1));
  const area = shape(document, "path", { class: "tt-area", fill: `url(#${id})` });
  const edge = shape(document, "path", { class: "tt-edge" });
  const soFar = shape(document, "path", { class: "tt-edge tt-sofar" });
  return { node: shape(document, "g", { class: "tt-layer", "data-accent": accentOf(place) }, fade, area, edge, soFar), place, area, edge, soFar };
}

/** `open` says that the last day is not over: the line to it is dotted. */
export function drawing(document, stack, open) {
  const id = ++drawings;
  const layers = stack.map(({ place }) => layer(document, `tt-fade-${id}-${place}`, place));
  const node = shape(document, "svg", { class: "tt-areas", viewBox: `0 0 ${SIZE} ${SIZE}`, preserveAspectRatio: "none", "aria-hidden": "true" }, ...layers.map((one) => one.node));

  function show(shown) {
    shown.forEach(({ bounds }, index) => {
      const last = bounds.length - 1;
      const at = (day) => (last === 0 ? SIZE / 2 : (day / last) * SIZE);
      const known = runs(bounds);
      const line = (run, edge) => run.map(([day, bound]) => [at(day), SIZE * (1 - bound[edge])]);
      const { area, edge, soFar } = layers[index];
      area.setAttribute("d", known.map((run) => areaPath(line(run, 1), line(run, 0))).join(""));
      const ending = open && known.length > 0 && known.at(-1).length > 1 && known.at(-1).at(-1)[0] === last;
      const lines = known.map((run) => line(run, 1));
      const done = ending ? lines.map((points, place) => (place === lines.length - 1 ? wholePart(points) : linePath(points))) : lines.map(linePath);
      edge.setAttribute("d", done.join(""));
      soFar.setAttribute("d", ending ? lastPart(lines.at(-1)) : "");
    });
  }
  return { node, layers, show };
}

/** Both come from the same curve, so they meet without a corner. */
const start = ([x, y]) => `M${x.toFixed(2)} ${y.toFixed(2)}`;
const wholePart = (points) => start(points[0]) + pieces(points).slice(0, -1).join("");
const lastPart = (points) => start(points.at(-2)) + pieces(points).at(-1);
