/** Why there is no percentage, and what is wrong with this AI if something is. */
import { element } from "../dom.js";
import { icon } from "../icons.js";

/** In words, for the page and for a screen reader; null when the bars say it all. */
export function statusText(row, text) {
  if (row.problem) return text.problems[row.problem];
  return row.main || (row.local && row.status === "no_limit") ? null : text.status[row.status];
}

export function statusBlock(document, row, { text }) {
  const words = statusText(row, text);
  if (words === null) return null;
  if (!row.problem) return element(document, "p", { class: "tt-message" }, words);
  // A choice left to the user is not something wrong.
  const sign = row.problem === "choose" ? [] : [icon(document, "ends")];
  return element(document, "p", { class: "tt-message tt-problem" }, ...sign, element(document, "span", {}, words));
}
