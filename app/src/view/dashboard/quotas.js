/** The providers one below the other, each with a bar for each of its limits. */
import { factsBlock } from "../blocks/facts.js";
import { limitsBlock } from "../blocks/limits.js";
import { localBlock } from "../blocks/local.js";
import { statusBlock } from "../blocks/status.js";
import { colorKey } from "../bars.js";
import { element } from "../dom.js";
import { ageSign } from "../provider.js";
import { linkAction } from "./link.js";

/** What is wrong and, beside it, what the user can do. */
function problem(document, row, context) {
  const [status, action] = [statusBlock(document, row, context), linkAction(document, row, context)];
  if (status && action) status.append(action);
  return status;
}

/** The parts stand side by side or below each other, as the style sheet says for each width. */
function quota(document, row, context) {
  const { text } = context;
  const blocks = [limitsBlock, localBlock, problem].map((block) => block(document, row, { ...context, showEnds: true })).filter(Boolean);
  const [age, facts] = [ageSign(document, row, text), factsBlock(document, row, context)];
  return element(
    document,
    "div",
    { class: "tt-quota", "data-stale": row.stale },
    element(document, "h3", { class: "tt-name" }, colorKey(document, row.place, row.second), row.name),
    element(document, "div", { class: "tt-gauges" }, ...blocks),
    ...[age, facts].filter(Boolean),
  );
}

export const quotaList = (document, rows, context) => rows.map((row) => quota(document, row, context));
