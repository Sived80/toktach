/**
 * The docked bar. Its window always has room for the panel, and the program shows only the part
 * that is drawn, so that the rest of the screen stays free. The page behaves as if it had the
 * whole screen and is anchored to its side: opening the panel moves nothing.
 */
import { createWidget } from "../index.js";
import { QUIT, ask, connect, onSettings, text } from "./data.js";

const stage = document.querySelector("#stage");
const { source, settings } = await connect();
const widget = createWidget({ root: stage, source, text, settings, onDashboard: () => ask("open_dashboard") });
const [bar, panel] = [".tt-notch", ".tt-panel"].map((part) => stage.querySelector(part));

/** How large the panel is when it is open: its styles say it also while it is closed. */
function roomOfPanel() {
  const style = getComputedStyle(panel);
  const length = (name) => Number.parseFloat(style.getPropertyValue(name));
  const [zoom, around] = [Number(style.zoom), 2 * length("--tt-gap")];
  return { width: (length("--tt-card-width") + around) * zoom, height: (length("--tt-card-height") + around) * zoom };
}

function measure() {
  stage.style.width = `${screen.availWidth}px`;
  stage.style.height = `${screen.availHeight}px`;
  const shown = bar.getBoundingClientRect();
  const across = ["left", "right"].includes(stage.dataset.side);
  // The panel hangs from the bar: one side adds up, on the other the longer one counts.
  const withPanel = ({ width, height }) =>
    across ? [shown.width + width, Math.max(shown.height, height)] : [Math.max(shown.width, width), shown.height + height];
  ask("fit", { drawn: withPanel(panel.getBoundingClientRect()), room: withPanel(roomOfPanel()) });
}

function follow(next) {
  stage.dataset.side = next?.side ?? "top";
  widget.update(next);
  measure();
}

/** Nothing is shown until there is something to say. */
const stop = source.subscribe(() => {
  queueMicrotask(() => stop());
  follow(settings);
  const observer = new ResizeObserver(measure);
  [bar, panel].forEach((part) => observer.observe(part));
  onSettings(follow);
});

document.addEventListener("contextmenu", (event) => {
  event.preventDefault();
  ask("bar_menu", { open: text.dashboard.open, quit: QUIT });
});
