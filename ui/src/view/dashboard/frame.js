/** The parts of the dashboard that stay: only the contents of the three sections are redrawn. */
import { USAGE_OPTIONS } from "../../model/usage-state.js";
import { APP_NAME, logo } from "../brand.js";
import { dropdown, element } from "../dom.js";
import { tool } from "../icons.js";
import { aboutDialog } from "./about.js";
import { linkDialog } from "./link.js";
import { reportDialog } from "./report.js";
import { settingsColumn } from "./settings.js";
import { updateDialog, versionSign } from "./update.js";

function choice(document, name, { text, choices, onChoose }) {
  const { label, options } = text.dashboard.choices[name];
  return dropdown(document, {
    key: `set:${name}`,
    label,
    choices: USAGE_OPTIONS[name].map((value) => [value, options[value]]),
    chosen: choices[name],
    onChoose: (value) => onChoose(name, value),
  });
}

function section(document, name, title, controls, content) {
  const head = element(document, "header", { class: "tt-head" }, element(document, "h2", { class: "tt-name" }, title), ...controls);
  return element(document, "section", { class: `tt-section tt-on-${name}` }, head, content);
}

/** The logo, the name and, small and raised, the version. */
function brand(document, version) {
  return element(document, "h1", { class: "tt-brand" }, logo(document), element(document, "span", {}, APP_NAME), ...(version ? [version] : []));
}

export function dashboardFrame(document, context) {
  const { text, about, onGear, onClose } = context;
  const words = text.dashboard;
  const quotas = element(document, "div", { class: "tt-quotas" });
  const usage = element(document, "div", { class: "tt-usage" });
  const models = element(document, "div", { class: "tt-models" });
  const controls = Object.keys(USAGE_OPTIONS).map((name) => choice(document, name, context));
  const gear = tool(document, { name: "gear", key: "settings", label: text.menu, onPress: onGear });
  const close = onClose && tool(document, { name: "close", key: "close", label: words.close, onPress: onClose });
  const credits = aboutDialog(document, { text, ...about, onRead: context.onRead });
  const link = linkDialog(document, context);
  const update = updateDialog(document, context);
  const report = reportDialog(document, context);
  const dialogs = [credits.dialog, link.dialog, report.dialog, update.dialog];
  const menu = settingsColumn(document, { ...context, onReport: context.onExport && report.open, onAbout: () => credits.dialog.showModal(), onUpdateOpen: update.open });
  const sign = about.version && versionSign(document, about.version, { text, onOpen: update.open });
  function tellUpdate(status) {
    sign?.follow(status);
    menu.tell(status);
    update.follow(status);
    credits.follow(status);
  }
  const sheet = element(
    document,
    "div",
    { class: "tt-sheet" },
    element(document, "header", { class: "tt-head" }, brand(document, sign?.place), gear, ...(close ? [close] : [])),
    menu.column,
    section(document, "quotas", words.quotas, [], quotas),
    section(document, "usage", words.usage, controls, usage),
    section(document, "models", words.models, [], models),
  );
  return { box: element(document, "main", { class: "tt-root tt-dashboard" }, sheet, ...dialogs), quotas, usage, models, menu, gear, dialogs, link, tellUpdate };
}
