/** Short facts, each one an icon with its value. */
import { formatCount, formatSeconds } from "../../model/format.js";
import { element } from "../dom.js";
import { sign } from "../icons.js";

/** Some programs write the plan in small letters. */
const formatPlan = (plan) => plan.charAt(0).toUpperCase() + plan.slice(1);
const WRITE = { plan: formatPlan, credits: formatCount, responseSeconds: formatSeconds };

export function factsBlock(document, row, { text }) {
  if (row.facts.length === 0) return null;
  const signs = row.facts.map(([name, value]) => sign(document, { name: text.facts[name], icon: name, value: WRITE[name]?.(value, text.locale) ?? String(value) }));
  return element(document, "div", { class: "tt-facts" }, ...signs);
}
