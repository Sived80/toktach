/** Every icon, on a grid of 16 by 16, drawn with one thin line. */
import { button, element, shape } from "./dom.js";

const path = (d) => ["path", { d }];
const circle = (cx, cy, r) => ["circle", { cx, cy, r }];

const ICONS = {
  gear: [circle(8, 8, 2.2), ["circle", { class: "tt-teeth", cx: 8, cy: 8, r: 5.4, pathLength: 80 }], circle(8, 8, 4.4)],
  columns: [path("M3.5 13V8.5M8 13V3M12.5 13V6")],
  close: [path("M4 4l8 8M12 4l-8 8")],
  back: [path("M10 3.5L5.5 8l4.5 4.5")],
  forward: [path("M6 3.5L10.5 8L6 12.5")],
  hours: [path("M4 2.5h8M4 13.5h8M5 2.5c0 3 3 3.5 3 5.5s-3 2.5-3 5.5M11 2.5c0 3-3 3.5-3 5.5s3 2.5 3 5.5")],
  days: [path("M2.5 4h11v9.5h-11zM2.5 7h11M5.5 2v3.5M10.5 2v3.5")],
  reset: [path("M13 8a5 5 0 1 1-1.5-3.5M13 2.2v3h-3")],
  updated: [path("M8 2v7.5M5 6.7l3 3 3-3M2.5 10.5v3h11v-3")],
  clock: [circle(8, 8, 5.7), path("M8 4.8V8l2.2 1.4")],
  context: [path("M2.5 3h11v7.5H8.5L5.5 13.5v-3h-3z")],
  ends: [path("M8 2.5l6 10.5H2zM8 6.5v3M8 11.2v.3")],
  gpu: [path("M2 4.5h12v7H2zM4 11.5v2"), circle(6, 8, 1.6), circle(10.5, 8, 1.6)],
  model: [path("M4.5 4.5h7v7h-7zM6.5 2v2.5M9.5 2v2.5M6.5 11.5V14M9.5 11.5V14M2 6.5h2.5M2 9.5h2.5M11.5 6.5H14M11.5 9.5H14")],
  effort: [path("M2.5 12a5.5 5.5 0 1 1 11 0M8 12l2.6-3.6")],
  plan: [circle(8, 5.3, 2.6), path("M3 13.7c.4-3 2.4-4.2 5-4.2s4.6 1.2 5 4.2")],
  credits: [circle(8, 8, 5.7), circle(8, 8, 2.4)],
  responseSeconds: [circle(8, 9, 4.7), path("M8 9V6.5M6.3 2h3.4")],
  compactions: [path("M8 1.5V6M6 4l2 2 2-2M8 14.5V10M6 12l2-2 2 2M3 8h10")],
  version: [path("M2.5 8V2.5H8l5.5 5.5L8 13.5z"), circle(5.5, 5.5, 0.6)],
  models: [path("M8 2l6 3-6 3-6-3zM2 8l6 3 6-3M2 11l6 3 6-3")],
  memory: [path("M2.5 4.5h11v6h-11zM5 10.5V13M8 10.5V13M11 10.5V13")],
};

export function icon(document, name) {
  const shapes = ICONS[name].map(([tag, attributes]) => shape(document, tag, attributes));
  return shape(document, "svg", { class: "tt-icon", viewBox: "0 0 16 16", "aria-hidden": "true" }, ...shapes);
}

/** A small button that is only a drawing: `label` is its name. */
export const tool = (document, { name, label, ...attributes }) =>
  button(document, { class: "tt-tool", "aria-label": label, title: label, ...attributes }, icon(document, name));

/** An icon with its value. The name is in the tooltip, and in the page for a screen reader. */
export const sign = (document, { name, icon: drawing, value, className }) =>
  element(document, "span", { class: `tt-sign ${className ?? ""}`.trim(), title: name }, icon(document, drawing), element(document, "span", { class: "tt-hidden" }, `${name} `), element(document, "span", { class: "tt-text" }, value));
