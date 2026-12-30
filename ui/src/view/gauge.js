/** A number over its bar: the one form of every row, for a quota, the context or an AI of this computer. */
import { element } from "./dom.js";

/**
 * On the left what is measured, on the right the rest: `left` and `right` are signs. Each one has
 * a place of its own width, so nothing moves when a number changes. `track` is the bar.
 */
export function gauge(document, { attributes, figure, left, right, track }) {
  return element(
    document,
    "div",
    { class: "tt-gauge", ...attributes },
    element(document, "div", { class: "tt-figures" }, element(document, "span", { class: "tt-percent" }, figure), left, element(document, "span", { class: "tt-signs" }, ...right)),
    track,
  );
}
