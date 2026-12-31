/** Choices that only change the look: the style sheets read them from the root of each view. */
const attribute = (name) => `data-${name.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`)}`;

export function markChoices(box, settings) {
  for (const [name, value] of Object.entries(settings)) box.setAttribute(attribute(name), value);
}
