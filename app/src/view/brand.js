/** The name and the logo of the app, as in the icon of the program. */
import { shape } from "./dom.js";

export const APP_NAME = "TokTach";

const FACETS = [
  ["244,249.07 244,42.93 65.47,146 65.47,352.14", "#1E3A8A"],
  ["268,249.07 268,42.93 446.53,146 446.53,352.14", "#2563EB"],
  ["256,269.86 77.48,372.93 256,476 434.52,372.93", "#94A3B8"],
];

export const logo = (document) =>
  shape(document, "svg", { class: "tt-logo", viewBox: "56 40 400 440", "aria-hidden": "true" }, ...FACETS.map(([points, fill]) => shape(document, "polygon", { points, fill })));
