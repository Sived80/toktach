/** The preview: the real widget and dashboard, invented data and a pretend desktop. */
import { createDashboard, createMemorySource, createWidget, textFor } from "../src/index.js";
import { ABOUT } from "./about.js";
import { buildSamples } from "./samples.js";
import { followUpdate, updateSource } from "./update.js";
import { buildUsageSample } from "./usage.js";

const stage = document.querySelector("#stage");
const page = document.querySelector("#page");
const form = document.querySelector("#controls");
const samples = buildSamples(Math.floor(Date.now() / 1000));
const source = createMemorySource(samples.mixed);
const usageSource = createMemorySource(buildUsageSample(Date.now()));
/** The pretend system lets it be turned on. */
const startupSource = createMemorySource("off");
const text = textFor(navigator.language);
let shown = samples.mixed;
let settings = {};
let dashboard = null;
let back = null;

/** The dashboard covers the rest, so the keyboard must not reach what is behind it. */
function cover(covered) {
  page.hidden = !covered;
  stage.inert = covered;
  form.inert = covered;
}

function closeDashboard() {
  dashboard?.destroy();
  dashboard = null;
  cover(false);
  back?.focus();
}

function openDashboard() {
  if (dashboard) return;
  back = document.activeElement;
  cover(true);
  dashboard = createDashboard({ root: page, source, usageSource, text, settings, onSettings: keep, onEditing: showWidget, onLink: link, sealsReports: true, byHand: '"env": { "CLAUDE_CODE_PLUGIN_DIRS": "~/AppData/Local/TokTach/claude-extension" }', onExport: (reader) => ({ place: "downloads", name: `toktach-${reader === "me" ? "log" : "report"}-20270115-101112.txt` }), onRead: () => {}, updateSource, onUpdate: followUpdate, startupSource, onStartup: (wanted) => startupSource.set(wanted ? "on" : "off"), about: ABOUT, onClose: closeDashboard });
  page.focus();
}

/** The pretend program does at once what the user wants. */
function link(id, wish) {
  const after = {
    connect: ({ way }) => ({ link: { state: "waiting", way: way === "setting" ? way : "extension" } }),
    disconnect: ({ way }) => ({ link: way === "extension" ? { state: "on", way: "choice" } : null }),
    ask: () => ({ problem: null, link: { state: "on", way: "choice" } }),
    stop: () => ({ problem: "choose", link: { state: "off", way: "choice" } }),
    later: () => ({ link: null }),
  }[wish];
  const follow = (one) => (one.id === id ? { ...one, ...after(one.link) } : one);
  shown = { ...shown, providers: shown.providers.map(follow) };
  source.set(shown);
}

const widget = createWidget({ root: stage, source, text, onDashboard: openDashboard });

/** While its settings are open, the real widget stands over the dashboard. */
function showWidget(view) {
  stage.classList.toggle("editing", view !== null);
  stage.inert = view === null && !page.hidden;
  widget.hold(view === "panel");
}

/** The host keeps the settings and gives them to the widget. */
function keep(next) {
  settings = next;
  widget.update(next);
}

form.addEventListener("change", () => {
  const choice = new FormData(form);
  shown = samples[choice.get("sample")];
  source.set(shown);
  stage.dataset.desktop = choice.get("desktop");
});
