/**
 * Use day by day. The line above says the whole period; a cursor with its card follows the pointer
 * or the arrow keys and says one day.
 */
import { formatDay } from "../../model/format.js";
import { accentOf, element } from "../dom.js";
import { between, drawing, stackOf } from "./areas.js";
import { colorKey } from "../bars.js";

/** Few enough names of days to stay readable at any length. */
const MAX_NAMES = 8;
/** From the chosen day and the last one to the next. */
const KEYS = {
  ArrowLeft: (index) => index - 1,
  ArrowRight: (index) => index + 1,
  ArrowDown: (index) => index - 1,
  ArrowUp: (index) => index + 1,
  Home: () => 0,
  End: (_index, last) => last,
};

const quiet = (document, ...children) => element(document, "span", { class: "tt-quiet" }, ...children);

function partOf(document, part, show) {
  return element(document, "span", { class: "tt-part" }, colorKey(document, part.place), quiet(document, part.name), element(document, "span", { class: "tt-value" }, show(part.amount)));
}

const unpricedOf = (document, span, text) => (span.unpriced > 0 ? [quiet(document, text.dashboard.unpriced(span.unpriced))] : []);

/** The same in words, for a screen reader. */
function spoken(span, title, { text, show }) {
  const parts = span.parts.map((part) => `${part.name} ${show(part.amount)}`);
  return [title, show(span.total), ...parts, ...(span.unpriced > 0 ? [text.dashboard.unpriced(span.unpriced)] : [])].join(", ");
}

/** The whole period. Pointing at a provider leaves only its layer in full colour. */
function readout(document, state, { text, show, periodTitle }, layers) {
  const total = element(document, "strong", { class: "tt-total" });
  const parts = state.parts.map((part) => {
    const node = partOf(document, part, show);
    const light = (only) => layers.forEach((layer) => layer.node.setAttribute("data-dim", only && layer.place !== part.place));
    node.addEventListener("pointerenter", () => light(true));
    node.addEventListener("pointerleave", () => light(false));
    return node;
  });
  const node = element(
    document,
    "div",
    { class: "tt-readout" },
    element(document, "div", { class: "tt-sum" }, total, quiet(document, periodTitle)),
    element(document, "div", { class: "tt-parts" }, ...parts, ...unpricedOf(document, state, text)),
  );
  return { node, total };
}

function scale(document, top, showShort) {
  if (top === null) return [];
  return [
    element(document, "span", { class: "tt-quiet tt-scale" }, showShort(top)),
    element(document, "span", { class: "tt-quiet tt-scale tt-half" }, showShort(top / 2)),
  ];
}

const place = (node, name, share) => node.style.setProperty(name, `${share * 100}%`);

/** The line, the dots on it and the card of one day. */
function cursor(document, stack) {
  const dots = stack.map((layer) => element(document, "span", { class: "tt-point", "data-accent": accentOf(layer.place) }));
  const line = element(document, "span", { class: "tt-cursor" }, ...dots);
  const card = element(document, "div", { class: "tt-tip" });
  line.hidden = card.hidden = true;
  return {
    nodes: [line, card],
    hide: () => (line.hidden = card.hidden = true),
    show(at, day, title, { text, show }) {
      const share = (at.last === 0 ? 0.5 : at.index / at.last);
      for (const node of [line, card]) place(node, "--tt-at", share);
      card.setAttribute("data-before", share > 0.5);
      dots.forEach((dot, index) => {
        const bound = stack[index].bounds[at.index];
        dot.hidden = !bound || !(day.parts[index].amount.value > 0);
        place(dot, "--tt-high", bound ? bound[1] : 0);
      });
      card.replaceChildren(
        quiet(document, title),
        element(document, "strong", { class: "tt-value" }, show(day.total)),
        ...[...day.parts].reverse().map((part) => partOf(document, part, show)),
        ...unpricedOf(document, day, text),
      );
      line.hidden = card.hidden = false;
    },
  };
}

/**
 * `chosen` is the day chosen before a redraw, if any; `onChosen` hears every change. `drawn` keeps
 * what is on screen, so that the next drawing starts from there.
 */
export function usageChart(document, state, context) {
  const { text, show, showShort, titleOf, periodTitle, today, chosen, onChosen, drawn, motion } = context;
  const words = text.dashboard;
  const last = state.days.length - 1;
  const every = Math.ceil(state.days.length / MAX_NAMES);
  const open = state.days[last].day === today;
  const stack = stackOf(state);
  const art = drawing(document, stack, open);
  const sum = readout(document, state, context, art.layers);
  const point = cursor(document, stack);
  const pulse = element(document, "span", { class: "tt-pulse" });
  pulse.hidden = !open || !stack.at(-1)?.bounds[last];
  let index = -1;

  const days = state.days.map((day, at) => {
    const short = day.day === today ? words.today : formatDay(day.day, text.locale);
    const order = (last - at) / every;
    // Where there is little room only every other name stays.
    const node = element(document, "div", { class: "tt-day", "data-minor": order % 2 !== 0 }, quiet(document, Number.isInteger(order) ? short : ""));
    node.addEventListener("pointerenter", () => choose(at));
    return node;
  });
  const plot = element(
    document,
    "div",
    { class: "tt-plot", role: "slider", tabindex: 0, "data-key": "chart", "aria-label": words.chart, "aria-valuemin": 1, "aria-valuemax": last + 1 },
    ...scale(document, state.top, showShort),
    art.node,
    pulse,
    ...point.nodes,
    element(document, "div", { class: "tt-days" }, ...days),
  );

  function mark(next) {
    index = next;
    const day = state.days[index];
    const title = day ? titleOf(day.day) : periodTitle;
    if (day) point.show({ index, last }, day, title, context);
    else point.hide();
    plot.setAttribute("aria-valuenow", (day ? index : last) + 1);
    plot.setAttribute("aria-valuetext", spoken(day ?? state, title, context));
  }
  function choose(next) {
    mark(next);
    onChosen(state.days[next]?.day ?? null);
  }

  plot.addEventListener("pointerleave", () => choose(-1));
  plot.addEventListener("blur", () => choose(-1));
  plot.addEventListener("keydown", (event) => {
    const move = KEYS[event.key];
    if (!move) return;
    event.preventDefault();
    choose(index < 0 && event.key !== "Home" ? last : Math.min(last, Math.max(0, move(index, last))));
  });
  mark(state.days.findIndex(({ day }) => day === chosen));

  const from = { ...drawn };
  motion.run((part) => {
    drawn.stack = between(from.stack, stack, part);
    art.show(drawn.stack);
    place(pulse, "--tt-high", drawn.stack.at(-1)?.bounds[last]?.[1] ?? 0);
    const { value, partial } = state.total;
    drawn.total = value === null || part === 1 ? value : from.total + (value - from.total) * part;
    sum.total.replaceChildren(show({ value: drawn.total, partial }));
  });
  return [sum.node, plot];
}
