/** The choice to open with the computer. The system knows how it stands, so the host says it. */
import { element } from "../dom.js";

const STATES = new Set(["off", "on", "blocked"]);

/** `follow` shows a state; one that is not known hides the choice. */
export function startupGroup(document, { text, onStartup }) {
  const words = text.startup;
  const input = element(document, "input", { type: "checkbox", role: "switch", "data-key": "startup" });
  input.addEventListener("change", () => onStartup(input.checked));
  const label = element(document, "label", { class: "tt-switch" }, element(document, "span", { class: "tt-quiet" }, words.label), input);
  const note = element(document, "p", { class: "tt-note", role: "status" }, words.blocked);
  const group = element(document, "div", { class: "tt-group tt-startup" }, element(document, "h3", {}, words.group), label, note);

  function follow(state) {
    group.hidden = !STATES.has(state);
    input.checked = state === "on";
    note.hidden = state !== "blocked";
  }
  follow(null);
  return { group, follow };
}
