/** The settings: a column of the dashboard, with every choice in sight. */
import { isSwitch } from "../../model/settings.js";
import { button, element } from "../dom.js";
import { icon, tool } from "../icons.js";
import { linkLines } from "./link.js";
import { startupGroup } from "./startup.js";
import { updateLine } from "./update.js";

/** The two pages of the column and their groups. A new option of model/settings.js is shown once its name is here. */
export const PAGES = {
  main: {
    dashboard: ["models", "facts", "dashboardContext", "currency"],
    every: ["resting", "warning", "reset", "motion"],
    updates: ["updates"],
  },
  views: {
    bar: ["side", "layer", "size", "limit", "figures", "names", "unlimited"],
    panel: ["opening", "panelSize", "panelContext"],
  },
};
/** Choices that need a whole line each. */
const STACKED = new Set(["layer", "limit"]);

let choices = 0;

/** The browser's own controls, drawn in this style: keys and screen readers come with them. */
function radios(document, option, { label, options }, chosen, onSetting) {
  const name = `tt-choice-${++choices}`;
  const parts = Object.entries(options).map(([value, words]) => {
    const input = element(document, "input", { type: "radio", name, value, checked: value === chosen ? "" : null, "data-key": `set:${option}:${value}` });
    input.addEventListener("change", () => onSetting(option, value));
    return element(document, "label", {}, input, element(document, "span", {}, words));
  });
  const segments = element(document, "div", { class: STACKED.has(option) ? "tt-segments tt-stacked" : "tt-segments" }, ...parts);
  return element(document, "fieldset", { class: "tt-choice" }, element(document, "legend", { class: "tt-quiet" }, label), segments);
}

function toggle(document, option, { label }, chosen, onSetting) {
  const input = element(document, "input", { type: "checkbox", role: "switch", checked: chosen === "on" ? "" : null, "data-key": `set:${option}` });
  input.addEventListener("change", () => onSetting(option, input.checked ? "on" : "off"));
  return element(document, "label", { class: "tt-switch" }, element(document, "span", { class: "tt-quiet" }, label), input);
}

function groupsOf(document, groups, { text, settings, onSetting }) {
  const control = (name) => (isSwitch(name) ? toggle : radios)(document, name, text.settings[name], settings[name], onSetting);
  return Object.entries(groups).map(([group, names]) => element(document, "div", { class: "tt-group" }, element(document, "h3", {}, text.settingGroups[group]), ...names.map(control)));
}

function exportGroup(document, { text, onReport }) {
  const words = text.journal;
  const open = button(document, { key: "export", class: "tt-link", onPress: onReport }, words.export);
  const line = element(document, "div", { class: "tt-switch" }, element(document, "span", { class: "tt-quiet" }, words.label), open);
  return element(document, "div", { class: "tt-group" }, element(document, "h3", {}, words.group), line);
}

/**
 * The bar and the panel have a page of their own, because they are shown while it is open.
 * @param onPage called with the page that is shown, "main" or "views"
 * @param onGroup called with the group of the views under the pointer or with the focus, "bar" or "panel"
 * @returns fill draws the controls again; tie lists the linked AIs; tell says what is known of a newer version; start says whether the app opens with the computer; turn shows a page; go does it and takes the focus there
 */
export function settingsColumn(document, { text, onSetting, onReset, onAbout, onHide, onPage, onGroup, onReport, onUpdate, onUpdateOpen, onStartup }) {
  const words = text.viewSettings;
  const title = element(document, "h2", { class: "tt-name" });
  const back = tool(document, { name: "back", key: "settings:back", label: words.back, onPress: () => go("main") });
  const close = tool(document, { name: "close", key: "settings:close", label: text.dashboard.close, onPress: onHide });
  const entry = button(
    document,
    { key: "settings:views", class: "tt-entry", onPress: () => go("views") },
    element(document, "span", {}, words.title),
    element(document, "span", { class: "tt-quiet" }, words.hint),
    icon(document, "forward"),
  );
  const links = element(document, "div", { class: "tt-group" });
  const startup = startupGroup(document, { text, onStartup });
  const last = onReport ? [exportGroup(document, { text, onReport })] : [];
  const version = element(document, "div", {});
  const updates = element(document, "div", { class: "tt-group tt-updates" });
  updates.hidden = true;
  const [main, views] = [0, 1].map(() => element(document, "div", { class: "tt-groups" }));

  function fill(settings) {
    const context = { text, settings, onSetting };
    const { updates: own, ...usual } = PAGES.main;
    const daily = own.map((name) => toggle(document, name, text.settings[name], settings[name], onSetting));
    updates.replaceChildren(element(document, "h3", {}, text.settingGroups.updates), version, ...daily);
    main.replaceChildren(entry, ...groupsOf(document, usual, context), links, startup.group, ...last, updates);
    const groups = groupsOf(document, PAGES.views, context);
    Object.keys(PAGES.views).forEach((name, index) => {
      for (const type of ["pointerenter", "focusin"]) groups[index].addEventListener(type, () => onGroup(name));
    });
    views.replaceChildren(...groups);
  }

  function tie(rows, context) {
    const lines = linkLines(document, rows, context);
    links.hidden = lines.length === 0;
    links.replaceChildren(...lines);
  }

  function tell(status) {
    updates.hidden = !status;
    version.replaceChildren(...(status ? [updateLine(document, status, { text, onUpdate, onOpen: onUpdateOpen })] : []));
  }

  function turn(page) {
    const isMain = page === "main";
    [main.hidden, back.hidden, views.hidden] = [!isMain, isMain, isMain];
    title.replaceChildren(isMain ? text.menu : words.title);
    onPage(page);
  }

  function go(page) {
    turn(page);
    (page === "main" ? entry : back).focus();
  }

  const column = element(
    document,
    "aside",
    { class: "tt-section tt-settings", "aria-label": text.menu },
    element(document, "header", { class: "tt-head" }, back, title, close),
    main,
    views,
    element(
      document,
      "footer",
      {},
      button(document, { key: "settings:reset", class: "tt-link", onPress: onReset }, text.resetSettings),
      button(document, { key: "about", class: "tt-link", onPress: onAbout }, text.about.title),
    ),
  );
  column.hidden = true;
  return { column, fill, tie, tell, start: startup.follow, turn, go };
}
