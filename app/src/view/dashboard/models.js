/** Every model of the period, the largest first. This is also the table behind the chart. */
import { element } from "../dom.js";
import { colorKey } from "../bars.js";

const COUNTS = ["input", "output", "cached"];

export function modelTable(document, state, { text, money, count, bar }) {
  const words = text.dashboard;
  const cell = (tag, attributes, ...children) => element(document, tag, attributes, ...children);
  /** What has no price makes the cost a lower limit; how many responses is in the tooltip. */
  const costOf = ({ cost, unpriced }) => {
    if (unpriced === 0) return cell("td", {}, money(cost));
    const title = words.unpriced(unpriced);
    if (cost.value === null) return cell("td", { title, class: "tt-quiet" }, words.noPrice);
    return cell("td", { title }, money({ ...cost, partial: true }));
  };
  const nameOf = (row) => row.model ?? words.others(row.count);
  const head = ["model", "cost", ...COUNTS].map((name) => cell("th", { scope: "col", class: COUNTS.includes(name) ? "tt-quiet tt-count" : "tt-quiet" }, words.columns[name]));
  const most = Math.max(0, ...state.models.map((row) => row.amount.value ?? 0));
  const shareOf = (row) => (most > 0 ? ((row.amount.value ?? 0) / most) * 100 : 0);
  const rows = state.models.map((row) =>
    cell(
      "tr",
      {},
      cell(
        "th",
        { scope: "row", title: nameOf(row) },
        cell("span", { class: "tt-model" }, colorKey(document, row.place), cell("span", { class: "tt-name" }, nameOf(row))),
        bar(document, { key: `${row.place} ${row.model}`, place: row.place, percent: shareOf(row) }),
      ),
      costOf(row),
      ...COUNTS.map((name) => cell("td", { class: "tt-count" }, count(row[name]))),
    ),
  );
  return cell("table", { class: "tt-table" }, cell("thead", {}, cell("tr", {}, ...head)), cell("tbody", {}, ...rows));
}
