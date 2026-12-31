/** Puts the parts together: source to rows, rows to bar and panel, pointer and keys to open. */
import { browserTimers, isDismissal, listen } from "./interaction/browser.js";
import { createDisclosure } from "./interaction/disclosure.js";
import { redrawKeepingFocus } from "./interaction/focus.js";
import { createMinuteClock } from "./interaction/minute-clock.js";
import { readSettings } from "./model/settings.js";
import { readSnapshot } from "./model/snapshot.js";
import { buildRows, inUse } from "./model/view-state.js";
import { createBars } from "./view/bars.js";
import { markChoices } from "./view/choices.js";
import { element } from "./view/dom.js";
import { messagePage } from "./view/frame.js";
import { notchItem, notchMessage } from "./view/notch.js";
import { providerPage } from "./view/provider.js";

/** The item shown when there is no provider. A provider's id is never empty. */
const NOBODY = "";

let widgets = 0;

function buildFrame(document, text) {
  const card = element(document, "div", { class: "tt-card", id: `tt-card-${++widgets}` });
  const panel = element(document, "div", { class: "tt-panel" }, card);
  const notch = element(document, "div", { class: "tt-notch", role: "group", "aria-label": text.title });
  panel.hidden = true;
  return { box: element(document, "div", { class: "tt-root tt-widget" }, notch, panel), notch, panel, card };
}

/**
 * @param root where the widget is added
 * @param source see source.js
 * @param text one language of text.js
 * @param settings the choices of the user, as last given by the dashboard; see also `update`
 * @param onDashboard called when the user asks for the dashboard; without it there is no button
 * @param onError called with the error when a snapshot cannot be read
 */
export function createWidget({
  root,
  source,
  text,
  settings: initialSettings,
  onDashboard,
  onError = (error) => console.error(error),
  document = root.ownerDocument,
  timers = browserTimers,
  now = Date.now,
}) {
  const { box, notch, panel, card } = buildFrame(document, text);
  let settings = readSettings(initialSettings);
  let snapshot = { providers: [] };
  let message = text.empty;
  /** What is said when no AI is shown. */
  let nobody = message;
  let open = null;
  let shownPage = null;
  let drawing = false;
  let held = false;
  const [barInNotch, bar] = [createBars(), createBars()];

  const disclosure = createDisclosure({ timers, onChange: showItem });
  const items = { enter, leave: disclosure.itemLeave, press };

  const byPress = () => settings.opening === "press";
  /** Once the panel is open, the other providers follow the pointer in any case. */
  function enter(id) {
    if (!byPress() || open !== null) disclosure.itemEnter(id);
  }
  function press(id) {
    if (byPress() && open === id) disclosure.dismiss();
    else disclosure.show(id);
  }

  function rowsAt(seconds) {
    // What does not work is told only in the dashboard.
    const rows = buildRows(snapshot, seconds, { ...settings, context: settings.panelContext }, text.accounts).filter(({ works }) => works);
    const wanted = settings.unlimited === "on" ? rows : rows.filter(({ status }) => status !== "no_limit");
    const shown = inUse(wanted, settings);
    nobody = shown.length < wanted.length ? text.resting : message;
    return shown;
  }

  function markOpen() {
    for (const node of notch.children) {
      node.setAttribute("aria-expanded", node.getAttribute("data-item") === open);
      node.setAttribute("aria-controls", card.getAttribute("id"));
    }
  }

  function fillNotch(rows) {
    const nodes = rows.map((row) => notchItem(document, row, { text, items, bar: barInNotch, named: settings.names === "on" }));
    notch.replaceChildren(...(nodes.length > 0 ? nodes : [notchMessage(document, NOBODY, nobody, items)]));
    markOpen();
  }

  function fillCard(rows, seconds) {
    if (open === null) return;
    const row = rows.find(({ id }) => id === open);
    const context = { text, now: seconds, bar, onDashboard: openDashboard };
    const node = row ? providerPage(document, row, context) : messagePage(document, nobody, context);
    node.setAttribute("data-enter", shownPage !== null && shownPage !== open);
    shownPage = open;
    card.replaceChildren(node);
  }

  function draw() {
    const seconds = Math.floor(now() / 1000);
    const rows = rowsAt(seconds);
    // Moving the focus back is not the user arriving or leaving.
    drawing = true;
    const kept = redrawKeepingFocus(document, box, () => {
      markChoices(box, settings);
      fillNotch(rows);
      fillCard(rows, seconds);
    });
    drawing = false;
    if (!kept) disclosure.focusOut();
    const exists = rows.length === 0 ? open === NOBODY : rows.some(({ id }) => id === open);
    if (open !== null && !exists) disclosure.dismiss();
  }

  /** The bar is not redrawn here: that would replace the item under a press. */
  function showItem(id) {
    const closed = open;
    open = id;
    panel.hidden = id === null;
    markOpen();
    if (id !== null) {
      const seconds = Math.floor(now() / 1000);
      fillCard(rowsAt(seconds), seconds);
      return;
    }
    shownPage = null;
    if (panel.contains(document.activeElement)) focusItem(closed);
  }

  const showFirst = () => disclosure.show(notch.children[0].getAttribute("data-item"));

  function focusItem(id) {
    drawing = true;
    [...notch.children].find((node) => node.getAttribute("data-item") === id)?.focus({ preventScroll: true });
    drawing = false;
  }

  function receive(raw) {
    try {
      snapshot = readSnapshot(raw);
      message = text.empty;
    } catch (error) {
      // Old numbers must not stay on screen as if they were still being read.
      snapshot = { providers: [] };
      message = text.unreadable;
      onError(error);
    }
    draw();
  }

  const clock = createMinuteClock({ timers, now, onTick: () => draw() });

  /** Only the keyboard holds the panel open: a press with the mouse also moves the focus. */
  function focusIn({ target }) {
    if (drawing || !target.matches(":focus-visible")) return;
    const id = target.getAttribute("data-item") ?? undefined;
    if (!byPress() || open !== null) disclosure.focusIn(id);
  }

  function closeOnEscape(event) {
    if (open === null || held || !isDismissal(event)) return;
    event.preventDefault();
    disclosure.dismiss();
  }

  /** The panel leaves the place to the dashboard, and the focus goes back to its item. */
  const openDashboard = onDashboard && (() => {
    if (held) return;
    disclosure.dismiss();
    onDashboard();
  });

  function followVisibility() {
    if (document.hidden) {
      clock.stop();
      return;
    }
    draw();
    clock.start();
  }

  root.append(box);
  const stopListening = listen([
    [box, "pointerenter", disclosure.pointerEnter],
    [box, "pointerleave", disclosure.pointerLeave],
    [box, "focusin", focusIn],
    [box, "focusout", () => drawing || disclosure.focusOut()],
    [document, "keydown", closeOnEscape],
    [document, "visibilitychange", followVisibility],
  ]);
  followVisibility();
  const unsubscribe = source.subscribe(receive);

  return {
    /** The user changed the settings, in the dashboard. */
    update(next) {
      settings = readSettings(next);
      draw();
      if (held && open === null) showFirst();
    },
    /** Keeps the panel open without the pointer, so that a change of its settings can be seen. */
    hold(on) {
      held = on;
      disclosure.hold(on);
      if (!on) disclosure.dismiss();
      else if (open === null) showFirst();
    },
    destroy() {
      unsubscribe();
      stopListening();
      disclosure.destroy();
      clock.stop();
      box.remove();
    },
  };
}
