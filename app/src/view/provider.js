/** The page of one provider. */
import { formatDuration } from "../model/format.js";
import { factsBlock } from "./blocks/facts.js";
import { limitsBlock } from "./blocks/limits.js";
import { localBlock } from "./blocks/local.js";
import { statusBlock } from "./blocks/status.js";
import { framePage } from "./frame.js";
import { sign } from "./icons.js";

/**
 * The parts of the page, from top to bottom. Each one looks at the row and returns null when the
 * data has nothing for it. To show something new, add a block here.
 */
const BLOCKS = [limitsBlock, localBlock, panelStatus, panelFacts];

/** The panel has the room of three bars: what is wrong beside them is told in the dashboard. */
function panelStatus(document, row, context) {
  return row.main ? null : statusBlock(document, row, context);
}

/** Beside the bars there is no room for facts, and credits are as good as money: both are in the dashboard. */
function panelFacts(document, row, context) {
  if (row.limits.length > 0 || row.local?.loaded.length > 0) return null;
  return factsBlock(document, { ...row, facts: row.facts.filter(([name]) => name !== "credits") }, context);
}

/** How old the data are, beside the name. Nothing when they were never read. */
export function ageSign(document, { ageMinutes }, text) {
  if (ageMinutes === null) return null;
  const value = ageMinutes === 0 ? text.now : formatDuration(ageMinutes, text.units);
  return sign(document, { name: text.signs.updated, icon: "updated", value, className: "tt-age" });
}

export function providerPage(document, row, context) {
  const blocks = BLOCKS.map((block) => block(document, row, context)).filter(Boolean);
  const node = framePage(document, { title: row.name, note: ageSign(document, row, context.text) }, context, blocks);
  node.setAttribute("data-stale", row.stale);
  return node;
}
