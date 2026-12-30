/** Small element builders. Text is always added as text, never as markup. */

const SVG = "http://www.w3.org/2000/svg";

function fill(node, attributes, children) {
  for (const [name, value] of Object.entries(attributes)) {
    if (value !== null && value !== undefined) node.setAttribute(name, value);
  }
  node.append(...children);
  return node;
}

export const element = (document, tag, attributes = {}, ...children) =>
  fill(document.createElement(tag), attributes, children);

export const quiet = (document, name, ...children) => element(document, "span", { class: `tt-quiet ${name}` }, ...children);

export const shape = (document, tag, attributes, ...children) =>
  fill(document.createElementNS(SVG, tag), attributes, children);

/** `key` names the control, so that the keyboard focus can find it again after a redraw. */
export function button(document, { key, onPress, ...attributes }, ...children) {
  const node = element(document, "button", { type: "button", "data-key": key, ...attributes }, ...children);
  node.addEventListener("click", onPress);
  return node;
}

/** The browser's own dropdown: keyboard, focus and screen readers come with it. */
export function dropdown(document, { key, label, choices, chosen, onChoose }) {
  const options = choices.map(([value, name]) =>
    element(document, "option", { value, selected: value === chosen ? "" : null }, name),
  );
  const node = element(document, "select", { class: "tt-select", "data-key": key, "aria-label": label }, ...options);
  node.addEventListener("change", () => onChoose(node.value));
  return node;
}

/** The colour of a provider follows its place. */
const ACCENTS = 6;
export const accentOf = (place) => (place % ACCENTS) + 1;
