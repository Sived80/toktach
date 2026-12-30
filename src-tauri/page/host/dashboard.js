/** The dashboard, and over it the real bar while its settings are open. */
import { createDashboard, createMemorySource, createWidget } from "../index.js";
import { ABOUT } from "./about.js";
import { ask, connect, demand, text } from "./data.js";

const stage = document.querySelector("#stage");
const { source, usageSource, updateSource, settings: kept, sealsReports, byHand } = await connect();
let settings = kept;
let widget = null;

/** The bar of the desktop is hidden while this window is in front, so this is the only one seen. */
function showWidget(view) {
  if (view === null) {
    widget?.destroy();
    widget = null;
    return;
  }
  widget ??= createWidget({ root: stage, source, text, settings });
  widget.hold(view === "panel");
}

function keep(next) {
  settings = next;
  widget?.update(next);
  ask("keep", { settings: next });
}

const startupSource = createMemorySource();
/** The user can change it in the system too, so it is asked again when this window comes back. */
const startup = async (wanted) => startupSource.set(await ask("startup", { wanted }));
startup();
window.addEventListener("focus", () => startup());

createDashboard({ root: document.querySelector("#page"), source, usageSource, text, settings, onSettings: keep, onEditing: showWidget, onLink: (ai, wish) => ask("link", { ai, wish }), sealsReports, byHand, onExport: (reader) => demand("export", { reader }), onRead: (which) => demand("read", { which }), updateSource, onUpdate: (wish) => ask("update", { wish }), startupSource, onStartup: startup, about: ABOUT });
document.addEventListener("contextmenu", (event) => event.preventDefault());
