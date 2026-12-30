/** Bars that move from their last length to the new one, also when the page around them is redrawn. */
import { accentOf, element } from "./dom.js";

/** What stands for several providers has no colour of its own. */
const colorOf = (place) => (place === null ? "none" : accentOf(place));

function evenMark(document, elapsed) {
  const mark = element(document, "span", { class: "tt-even" });
  mark.style.setProperty("--tt-elapsed", `${elapsed}%`);
  return mark;
}

export function createBars() {
  const lengths = new Map();
  /**
   * `key` names the bar from one drawing to the next; `percent` goes from 0 to 100, or is null when
   * it is not known: then only the track is there. `elapsed`, if
   * given, puts a thin mark there: a bar that has passed it is going faster than time.
   */
  return (document, { key, place, percent, elapsed = null }) => {
    const track = (...marks) => element(document, "span", { class: "tt-track", "data-accent": colorOf(place) }, ...marks);
    if (percent === null) {
      lengths.delete(key);
      return track();
    }
    const fill = element(document, "span", { class: "tt-fill" });
    fill.style.setProperty("--tt-was", `${lengths.get(key) ?? 0}%`);
    fill.style.setProperty("--tt-used", `${percent}%`);
    lengths.set(key, percent);
    return track(fill, ...(elapsed === null ? [] : [evenMark(document, elapsed)]));
  };
}

/** The colour of a provider beside its name; hollow for the second account of the same one. */
export const colorKey = (document, place, second = false) => element(document, "span", { class: "tt-key", "data-second": second, "data-accent": colorOf(place), "aria-hidden": "true" });
