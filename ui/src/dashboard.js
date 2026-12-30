/** The dashboard: every quota, use day by day and every model, on one page. */
import { redrawKeepingFocus } from "./interaction/focus.js";
import { browserTimers, isDismissal, listen } from "./interaction/browser.js";
import { createMinuteClock } from "./interaction/minute-clock.js";
import { createMotion } from "./interaction/motion.js";
import { dayOf, formatAmount, formatCount, formatDay, formatDays, formatExchange, formatMoney } from "./model/format.js";
import { readSettings } from "./model/settings.js";
import { readSnapshot } from "./model/snapshot.js";
import { inEuros, readUsage } from "./model/usage.js";
import { USAGE_OPTIONS, buildUsage } from "./model/usage-state.js";
import { buildRows, inUse } from "./model/view-state.js";
import { createBars } from "./view/bars.js";
import { markChoices } from "./view/choices.js";
import { usageChart } from "./view/dashboard/chart.js";
import { dashboardFrame } from "./view/dashboard/frame.js";
import { modelTable } from "./view/dashboard/models.js";
import { quotaList } from "./view/dashboard/quotas.js";
import { element } from "./view/dom.js";

/**
 * @param root where the dashboard is added; it fills it
 * @param source the snapshots of the widget, see source.js
 * @param usageSource the records of use, in the same form of source
 * @param text one language of text.js
 * @param settings the settings of the widget, which are chosen here
 * @param onSettings called with all the settings when the user changes one; the host keeps them and gives them to the widget
 * @param onEditing called with "bar" or "panel" while the settings of the bar and of the panel are open, so that the host can show that view over the dashboard; null when they close
 * @param onLink called with the id of an AI and "connect", "disconnect", "later", "ask" or "stop", when the user chooses where its limits come from; the next snapshot says how it went
 * @param onExport writes the record of events in a file for its reader, "developer", closed so that only they can open it, or "me"; gives, or promises, { place, name }, with place "downloads" or "home", or { fault }, "seal" or "write"; without it there is no button
 * @param sealsReports whether the host can close a file for the developer; without it the user can export only for themselves
 * @param byHand the line that links an AI asked by choice when the user writes it in its settings; without it the dialog does not speak of it
 * @param updateSource what is known of a newer version, in the same form of source: { state, version, notes, got, total, fault }, with state "idle", "checking", "current", "available", "downloading", "installing" or "failed" and fault "network", "signature" or "install"; without it, or with null, updates are not mentioned
 * @param onUpdate called with "check", "install" or "cancel" when the user chooses it; updateSource says how it goes
 * @param startupSource whether the app opens with the computer, in the same form of source: "off", "on" or "blocked", when the user turned it off in the system; without it, or with null, there is no such choice
 * @param onStartup called with true or false when the user chooses it; startupSource says how it went
 * @param about what the host knows of the app: { version, copyright, license, components }, see view/dashboard/about.js
 * @param onRead opens a text of the information dialog, "license" or "others", those of the components, and fails, or promises to fail, when it cannot; without it there are no such buttons
 * @param onClose called when the user closes it; without it there is no button
 * @param onError called with the error when something received cannot be read
 */
export function createDashboard({
  root,
  source,
  usageSource,
  text,
  settings: initialSettings,
  onSettings = () => {},
  onEditing = () => {},
  onLink = () => {},
  onExport,
  sealsReports = false,
  byHand,
  updateSource,
  onUpdate = () => {},
  startupSource,
  onStartup = () => {},
  about = {},
  onRead,
  onClose,
  onError = (error) => console.error(error),
  document = root.ownerDocument,
  timers = browserTimers,
  now = Date.now,
}) {
  const words = text.dashboard;
  let choices = readSettings({}, USAGE_OPTIONS);
  let settings = readSettings(initialSettings);
  let editing = null;
  let snapshot = { providers: [] };
  let quotaMessage = text.empty;
  /** The last providers that could be read: the chart keeps their names and colours. */
  let known = [];
  let usage = null;
  let usageMessage = words.waiting;
  let chosenDay = null;
  let drawnDay = null;
  let drawing = false;
  /** What the chart shows now, so that a change moves from there. */
  let drawn = { stack: [], total: 0 };
  const motion = createMotion(document.defaultView, () => settings.motion === "off");
  const [drawLimit, drawModel] = [createBars(), createBars()];
  const { box, quotas, usage: chart, models, menu, gear, dialogs, link, tellUpdate } = dashboardFrame(document, {
    text,
    about,
    choices,
    onChoose: choose,
    onSetting: change,
    onReset: reset,
    onPage: (page) => edit(page === "views" ? "bar" : null),
    onGroup: edit,
    onHide: hideSettings,
    onLink,
    onExport,
    sealsReports,
    byHand,
    onRead,
    onUpdate,
    onStartup,
    onGear: () => showSettings(menu.column.hidden),
    onClose,
  });

  const message = (words) => element(document, "p", { class: "tt-message" }, words);

  function drawQuotas() {
    const seconds = Math.floor(now() / 1000);
    const rows = buildRows(snapshot, seconds, { ...settings, context: settings.dashboardContext }, text.accounts);
    const context = { text, now: seconds, bar: drawLimit, onLinkOpen: link.open };
    const shown = inUse(rows, settings);
    const nodes = quotaList(document, shown, context);
    const nobody = shown.length < rows.length ? text.resting : quotaMessage;
    redrawKeepingFocus(document, box, () => {
      quotas.replaceChildren(...(nodes.length > 0 ? nodes : [message(nobody)]));
      menu.tie(rows, context);
    });
  }

  /** The days of the prices and of the exchange; the year of the second only when it is another. */
  function estimateOf({ currency, pricesOn, euro }) {
    const { locale } = text;
    const day = { day: "numeric", month: "long" };
    const whole = { ...day, year: "numeric" };
    const sameYear = euro?.on.slice(0, 4) === pricesOn.slice(0, 4);
    const exchange = currency === "EUR" ? words.exchange(formatDay(euro.on, locale, sameYear ? day : whole), formatExchange(euro.dollars, locale)) : "";
    return words.estimate(formatDay(pricesOn, locale, whole), exchange);
  }

  /** How the numbers and the days of this measure are written. */
  function usageContext(state, record) {
    const { locale } = text;
    const money = (value, form) => formatMoney(value, record.currency, locale, form);
    const count = (value) => formatCount(value, locale);
    const isCost = choices.measure === "cost";
    const long = { weekday: "long", day: "numeric", month: "long" };
    const period = formatDays(state.days[0].day, state.days.at(-1).day, locale);
    const amountOf = (write) => (amount) => formatAmount(amount, write);
    const titleOf = (day) => [formatDay(day, locale, long), day === drawnDay && words.soFar, isCost && words.estimated].filter(Boolean).join(", ");
    return {
      text,
      money: amountOf(money),
      count: amountOf(count),
      show: amountOf(isCost ? money : count),
      showShort: isCost ? (value) => money(value, { short: true }) : count,
      titleOf,
      periodTitle: isCost ? `${period}, ${estimateOf(record)}` : period,
      today: drawnDay,
      drawn,
      motion,
      bar: drawModel,
      chosen: chosenDay,
      onChosen: (day) => {
        // A redraw takes the focus away for a moment: that is not the user leaving.
        if (!drawing) chosenDay = day;
      },
    };
  }

  function usageNodes() {
    const record = usage && settings.currency === "eur" ? inEuros(usage) : usage;
    const state = record && buildUsage(record, known, choices);
    if (!state || state.models.length === 0) {
      motion.stop();
      drawn = { stack: [], total: 0 };
      return { chart: [message(state ? words.nothing : usageMessage)], models: [] };
    }
    const context = usageContext(state, record);
    return { chart: usageChart(document, state, context), models: [modelTable(document, state, context)] };
  }

  function drawUsage() {
    drawnDay = dayOf(now());
    drawing = true;
    redrawKeepingFocus(document, box, () => {
      const nodes = usageNodes();
      chart.replaceChildren(...nodes.chart);
      models.replaceChildren(...nodes.models);
    });
    drawing = false;
  }

  /** The chart changes with time only when a new day begins. */
  function drawTime() {
    drawQuotas();
    if (dayOf(now()) !== drawnDay) drawUsage();
  }

  function choose(name, value) {
    choices = readSettings({ ...choices, [name]: value }, USAGE_OPTIONS);
    drawUsage();
  }

  function applySettings(next) {
    const { currency } = settings;
    settings = readSettings(next);
    markChoices(box, settings);
    drawQuotas();
    if (settings.currency !== currency) drawUsage();
  }

  function change(name, value) {
    applySettings({ ...settings, [name]: value });
    onSettings(settings);
  }

  function reset() {
    applySettings({});
    menu.fill(settings);
    onSettings(settings);
  }

  function edit(view) {
    if (view === editing) return;
    editing = view;
    box.setAttribute("data-editing", view !== null);
    onEditing(view);
  }

  function showSettings(shown) {
    menu.turn("main");
    menu.column.hidden = !shown;
    gear.setAttribute("aria-pressed", shown);
  }

  /** The focus must not stay on a control that is going away. */
  function hideSettings() {
    if (menu.column.contains(document.activeElement)) gear.focus();
    showSettings(false);
  }

  /** What cannot be read leaves nothing old on screen. */
  function reading(read, keep, forget) {
    return (raw) => {
      try {
        keep(read(raw));
      } catch (error) {
        forget();
        onError(error);
      }
    };
  }

  const identityOf = (providers) => JSON.stringify(providers.map(({ id, name }) => [id, name]));
  const readProviders = reading(
    readSnapshot,
    (next) => {
      snapshot = next;
      quotaMessage = text.empty;
    },
    () => {
      snapshot = { providers: [] };
      quotaMessage = text.unreadable;
    },
  );
  function receive(raw) {
    readProviders(raw);
    drawQuotas();
    // A new percentage changes nothing in the chart.
    if (quotaMessage === text.unreadable || identityOf(snapshot.providers) === identityOf(known)) return;
    known = snapshot.providers;
    drawUsage();
  }

  const readRecord = reading(
    readUsage,
    (next) => (usage = next),
    () => {
      usage = null;
      usageMessage = text.unreadable;
    },
  );
  function receiveUsage(raw) {
    readRecord(raw);
    drawUsage();
  }

  const clock = createMinuteClock({ timers, now, onTick: drawTime });
  function followVisibility() {
    if (document.hidden) {
      clock.stop();
      return;
    }
    drawTime();
    clock.start();
  }

  function closeOnEscape(event) {
    // The browser closes a dialog by itself.
    if (dialogs.some(({ open }) => open) || !isDismissal(event) || (menu.column.hidden && !onClose)) return;
    event.preventDefault();
    if (menu.column.hidden) onClose();
    else if (editing) menu.go("main");
    else hideSettings();
  }

  markChoices(box, settings);
  menu.fill(settings);
  showSettings(false);
  root.append(box);
  const stopListening = listen([
    [document, "keydown", closeOnEscape],
    [document, "visibilitychange", followVisibility],
  ]);
  followVisibility();
  const unsubscribe = [source.subscribe(receive), usageSource.subscribe(receiveUsage), ...(updateSource ? [updateSource.subscribe((status) => redrawKeepingFocus(document, box, () => tellUpdate(status)))] : []), ...(startupSource ? [startupSource.subscribe(menu.start)] : [])];

  return {
    destroy() {
      edit(null);
      unsubscribe.forEach((stop) => stop());
      stopListening();
      clock.stop();
      motion.stop();
      box.remove();
    },
  };
}
