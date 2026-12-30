import assert from "node:assert/strict";
import { test } from "node:test";
import { createMemorySource, createWidget } from "../src/index.js";
import { TEXTS } from "../src/text.js";
import { FakeDocument, FakeTimers } from "./fakes.js";

const NOW = 1_800_000_000;
const limit = (usedPercent, minutes, windowMinutes = 300) => ({ usedPercent, windowMinutes, resetsAt: NOW + minutes * 60 });
const ONE = { id: "one", name: "One", state: "ready", readAt: NOW, limits: [limit(44, 150), limit(20, 5040, 10080)] };
const TWO = { id: "two", name: "<b>Two</b>", state: "no_limit", readAt: NOW, limits: [], facts: { version: "1.2" } };
const THREE = { id: "three", name: "Three", state: "unavailable", readAt: null, limits: [], problem: "broken_program" };
const FOUR = { id: "four", name: "Four", state: "ready", readAt: NOW, limits: [limit(31, 60)] };
const snapshotOf = (...providers) => ({ version: 1, providers });

function setup({ snapshot = snapshotOf(ONE, TWO, THREE, FOUR), settings } = {}) {
  const document = new FakeDocument();
  const root = document.createElement("div");
  const timers = new FakeTimers();
  timers.now = NOW * 1000;
  const source = createMemorySource(snapshot);
  const errors = [];
  const widget = createWidget({
    root,
    source,
    settings,
    document,
    timers,
    now: () => timers.now,
    text: TEXTS.en,
    onDashboard: () => {},
    onError: (error) => errors.push(error.message),
  });
  const [box] = root.children;
  const [notch] = box.byClass("tt-notch");
  const [panel] = box.byClass("tt-panel");
  const key = (value) => box.all((node) => node.getAttribute("data-key") === value)[0];
  const name = () => panel.byClass("tt-name").map((node) => node.text).join();
  const bars = () => notch.byClass("tt-fill").map((fill) => fill.style.values["--tt-used"]);
  const label = () => key("item:one").getAttribute("aria-label");
  const send = (node, type) => node.dispatchEvent(new Event(type));
  const hover = (id) => {
    send(box, "pointerenter");
    send(key(`item:${id}`), "pointerenter");
    timers.advance(200);
  };
  const leave = () => {
    send(box, "pointerleave");
    timers.advance(300);
  };
  const focus = (node) => {
    node.focus();
    box.dispatchEvent(Object.defineProperty(new Event("focusin"), "target", { value: node }));
  };
  const escape = (target = document) => {
    const event = Object.assign(new Event("keydown"), { key: "Escape" });
    document.dispatchEvent(Object.defineProperty(event, "target", { value: target }));
  };
  return { document, timers, source, widget, errors, box, notch, panel, key, name, bars, label, send, hover, leave, focus, escape };
}

test("docked, every provider has its colour, and a number and a bar only if it has a limit", () => {
  const { notch, panel, key, bars } = setup();
  assert.equal(notch.text, "44%31%");
  assert.equal(notch.byClass("tt-key").length, 3, "the one that does not work is only in the dashboard");
  assert.deepEqual(bars(), ["44%", "31%"]);
  assert.equal(panel.hidden, true);
  assert.equal(key("item:one").getAttribute("aria-label"), "One 44%, resets in 2h 30m");
  assert.equal(key("item:two").getAttribute("aria-label"), "<b>Two</b>, No limit");
});

test("a window nobody has begun shows zero, and says nothing of a reset", () => {
  const idle = { usedPercent: 0, windowMinutes: 300, resetsAt: null };
  const { notch, panel, key, hover } = setup({ snapshot: snapshotOf({ id: "one", name: "One", state: "ready", readAt: NOW, limits: [idle] }) });
  assert.equal(notch.text, "0%");
  assert.equal(key("item:one").getAttribute("aria-label"), "One 0%");
  hover("one");
  assert.deepEqual([panel.byClass("tt-left").length, panel.byClass("tt-instant").length], [0, 0]);
  assert.equal(panel.byClass("tt-gauge")[0].getAttribute("aria-valuetext"), "0%");
});

test("a reset that nobody says is a dash, told in words to who asks", () => {
  const silent = { usedPercent: 34, windowMinutes: 300, resetsAt: null };
  const { panel, hover } = setup({ snapshot: snapshotOf({ id: "one", name: "One", state: "ready", readAt: NOW, limits: [silent] }) });
  hover("one");
  const [left] = panel.byClass("tt-left");
  assert.match(left.text, /—$/);
  assert.equal(left.getAttribute("title"), "The app of One does not say when it starts again");
  assert.equal(panel.byClass("tt-gauge")[0].getAttribute("aria-valuetext"), "34%, The app of One does not say when it starts again");
});

test("under the pointer only that provider opens, with all its limits", () => {
  const { panel, key, name, hover } = setup();
  hover("one");
  assert.equal(panel.hidden, false);
  assert.equal(name(), "One");
  const meters = panel.all((node) => node.getAttribute("role") === "meter");
  assert.deepEqual(meters.map((meter) => meter.getAttribute("aria-valuenow")), ["44", "20"]);
  assert.deepEqual(["one", "four"].map((id) => key(`item:${id}`).getAttribute("aria-expanded")), ["true", "false"]);
  hover("four");
  assert.equal(name(), "Four");
  assert.deepEqual(["one", "four"].map((id) => key(`item:${id}`).getAttribute("aria-expanded")), ["false", "true"]);
});

test("the panel holds only the blocks its data can fill", () => {
  const { panel, hover } = setup();
  const blocks = (id) => {
    hover(id);
    return ["tt-limits", "tt-message", "tt-facts"].filter((block) => panel.byClass(block).length > 0);
  };
  assert.deepEqual(blocks("one"), ["tt-limits"]);
  assert.deepEqual(blocks("two"), ["tt-message", "tt-facts"]);
  assert.match(panel.text, /Version 1\.2/);
});

test("an awaited limit has its row and an empty bar, never a number", () => {
  const { panel, notch, bars, label, hover } = setup({ snapshot: snapshotOf({ ...ONE, limits: [limit(44, -1), limit(20, 5040, 10080)] }), settings: { limit: "shortest" } });
  assert.deepEqual([notch.text, bars(), label()], ["\u2013", [], "One, 5h window: waiting for data"]);
  hover("one");
  const [awaited, known] = panel.byClass("tt-gauge");
  assert.match(awaited.text, /^\u2013Window 5hwaiting for data$/);
  assert.deepEqual([awaited.getAttribute("role"), awaited.byClass("tt-track").length, awaited.byClass("tt-fill").length], ["group", 1, 0]);
  assert.equal(known.getAttribute("aria-valuenow"), "20");
});

test("docked, an AI of this computer says how many of its models are in memory", () => {
  const here = (...loaded) => snapshotOf({ ...TWO, runsHere: true, local: { installed: 3, memoryGigabytes: null, loaded } });
  const { notch, source, key } = setup({ snapshot: here() });
  const lit = () => notch.byClass("tt-pip").map((pip) => pip.getAttribute("data-lit"));
  const level = () => notch.byClass("tt-measure")[0].getAttribute("data-level");
  assert.deepEqual([notch.text, lit(), level()], ["0/3", ["false", "false", "false"], "idle"]);
  source.set(here({ name: "small", gigabytes: 5.1, gpuPercent: 100, unloadsAt: null }));
  assert.deepEqual([notch.text, lit(), level()], ["1/3", ["true", "false", "false"], "ok"]);
  assert.equal(key("item:two").getAttribute("aria-label"), "<b>Two</b>, 1 of 3 models in memory");
  source.set(snapshotOf({ ...TWO, runsHere: true, local: { installed: 9, memoryGigabytes: null, loaded: [] } }));
  assert.deepEqual([lit(), notch.byClass("tt-track").length], [[], 1], "too many to count: one bar");
});

test("what is wrong is told in the dashboard, not beside the bars of the panel", () => {
  const { panel, notch, hover } = setup({ snapshot: snapshotOf({ ...ONE, problem: "refused" }, THREE) });
  assert.equal(notch.children.length, 1);
  hover("one");
  assert.equal(panel.byClass("tt-limits").length, 1);
  assert.equal(panel.byClass("tt-problem").length, 0);
});

test("every problem has its words in every language", () => {
  const [first, ...others] = Object.values(TEXTS).map(({ problems }) => Object.keys(problems));
  for (const names of others) assert.deepEqual(names, first);
});

test("only a change of page moves, not a redraw", () => {
  const { panel, timers, hover, leave } = setup();
  const enters = () => panel.byClass("tt-page")[0].getAttribute("data-enter");
  hover("one");
  assert.equal(enters(), "false");
  hover("four");
  assert.equal(enters(), "true");
  timers.advance(60_000);
  assert.equal(enters(), "false");
  leave();
  hover("one");
  assert.equal(enters(), "false", "the panel itself appears");
});

test("new settings from the host apply at once and keep the panel open", () => {
  const { widget, box, notch, panel, bars, hover } = setup();
  hover("one");
  widget.update({ limit: "longest", side: "left" });
  assert.deepEqual([notch.text, bars(), box.getAttribute("data-side")], ["20%31%", ["20%", "31%"], "left"]);
  assert.equal(panel.hidden, false);
});

test("the head of the panel has the provider, the way to the dashboard and the app", () => {
  const { panel, key, hover } = setup();
  hover("one");
  const [subject, middle, app] = panel.byClass("tt-top")[0].children;
  assert.match(subject.text, /^OneUpdated /);
  assert.deepEqual([middle.children, app.text, app.byClass("tt-logo").length], [[key("dashboard")], "TokTach", 1]);
});

test("it starts from the settings of the host and ignores a side that does not exist", () => {
  const { box, notch } = setup({ settings: { limit: "longest", side: "right" } });
  assert.deepEqual([box.getAttribute("data-side"), notch.text], ["right", "20%31%"]);
  assert.equal(setup({ settings: { side: "middle" } }).box.getAttribute("data-side"), "top");
});

test("a press opens at once", () => {
  const { name, key } = setup();
  key("item:four").press();
  assert.equal(name(), "Four");
});

test("the keyboard opens, moves inside and keeps its place", () => {
  const { document, timers, key, name, focus, escape } = setup();
  const focused = () => document.activeElement?.getAttribute("data-key");
  focus(key("item:one"));
  assert.equal(name(), "One");
  timers.advance(60_000);
  assert.equal(focused(), "item:one");
  focus(key("dashboard"));
  timers.advance(60_000);
  assert.equal(focused(), "dashboard");
  escape();
  assert.equal(focused(), "item:one");
});

test("a press with the mouse does not hold the panel open", () => {
  const { panel, key, hover, leave, focus } = setup();
  hover("one");
  key("item:one").focusVisible = false;
  focus(key("item:one"));
  leave();
  assert.equal(panel.hidden, true);
});

test("when the open provider disappears, the panel closes", () => {
  const { source, panel, key, focus, hover, leave } = setup();
  focus(key("item:four"));
  source.set(snapshotOf(ONE));
  assert.equal(panel.hidden, true);
  hover("one");
  leave();
  assert.equal(panel.hidden, true, "a focus that is gone does not hold it open");
});

test("no money and no token counts are ever shown", () => {
  const extra = { tokens: 149000, cost: 2.02 };
  const { box, hover } = setup({ snapshot: { ...snapshotOf({ ...ONE, ...extra, facts: extra }), ...extra } });
  hover("one");
  assert.doesNotMatch(box.text, /[$€]|149|2\.02|token/i);
});

test("escape closes the panel", () => {
  const { panel, hover, escape } = setup();
  hover("one");
  escape();
  assert.equal(panel.hidden, true);
});

test("a new snapshot and the passing of time both redraw it", () => {
  const { source, notch, timers, label } = setup();
  timers.advance(75 * 60_000);
  assert.match(label(), /resets in 1h 15m/);
  timers.advance(5040 * 60_000);
  assert.equal(notch.text, "\u2013\u2013");
  source.set(snapshotOf({ ...ONE, limits: [limit(81, 9000)] }));
  assert.equal(notch.text, "81%");
});

test("a snapshot that cannot be read is reported and replaces the old numbers", () => {
  const { source, notch, errors, panel, hover } = setup();
  source.set({ version: 9 });
  assert.equal(notch.text, "Data not readable");
  assert.equal(errors.length, 1);
  hover("");
  assert.match(panel.text, /Data not readable/);
});

test("without providers it says so", () => {
  assert.equal(setup({ snapshot: snapshotOf() }).notch.text, "Nothing to show");
});

test("hidden, it does not wake up; destroyed, it leaves nothing behind", () => {
  const { document, widget, timers, label, box, source, send } = setup();
  document.hidden = true;
  send(document, "visibilitychange");
  assert.equal(timers.waiting, 0);
  timers.now += 75 * 60_000;
  document.hidden = false;
  send(document, "visibilitychange");
  assert.match(label(), /resets in 1h 15m/);
  widget.destroy();
  assert.deepEqual([timers.waiting, box.removed], [0, true]);
  source.set(snapshotOf(ONE));
  send(document, "visibilitychange");
  assert.equal(timers.waiting, 0);
});

test("the panel always says how old its data is", () => {
  const { panel, hover } = setup({ snapshot: snapshotOf({ ...ONE, readAt: NOW - 140 * 60 }) });
  hover("one");
  assert.match(panel.text, /Updated 2h 20m/);
  const fresh = setup();
  fresh.hover("two");
  assert.match(fresh.panel.text, /now/);
});

test("the panel has a bar for each limit in the colour the provider has when docked", () => {
  const { notch, panel, hover } = setup();
  hover("one");
  assert.deepEqual(panel.byClass("tt-percent").map((node) => node.text), ["44%", "20%"]);
  assert.deepEqual(panel.byClass("tt-fill").map((node) => node.style.values["--tt-used"]), ["44%", "20%"]);
  const [colour] = notch.byClass("tt-key").map((mark) => mark.getAttribute("data-accent"));
  assert.deepEqual(panel.byClass("tt-track").map((track) => track.getAttribute("data-accent")), [colour, colour]);
});

test("the pace is only for who asks", () => {
  const { panel, hover } = setup();
  hover("one");
  assert.doesNotMatch(panel.text, /pace|out in/);
  const [first] = panel.byClass("tt-gauge");
  assert.equal(first.getAttribute("title"), "At this pace it lasts until the reset");
  assert.match(first.getAttribute("aria-valuetext"), /it lasts until the reset/);
});

test("the context of the last conversation is a bar of its own, also without limits", () => {
  const context = { usedPercent: 81, model: "some-model", effort: "high" };
  const { source, panel, hover } = setup({ snapshot: snapshotOf({ ...ONE, context }) });
  hover("one");
  const last = () => panel.byClass("tt-gauge").at(-1);
  assert.match(last().getAttribute("aria-label"), /Context of the last conversation/);
  assert.equal(last().byClass("tt-window")[0].byClass("tt-text")[0].text, "Context");
  assert.deepEqual([last().getAttribute("aria-valuetext"), last().getAttribute("data-level")], ["81%, some-model, high", "warning"]);
  source.set(snapshotOf({ ...ONE, state: "no_limit", limits: [], context }));
  assert.equal(panel.byClass("tt-gauge").length, 1);
  assert.match(panel.text, /No limit/);
});

test("the panel leaves facts out beside the bars, and credits always", () => {
  const facts = { plan: "Plus", credits: 120 };
  const { source, panel, hover } = setup({ snapshot: snapshotOf({ ...ONE, facts }) });
  hover("one");
  assert.equal(panel.byClass("tt-facts").length, 0);
  source.set(snapshotOf({ ...ONE, state: "no_limit", limits: [], facts }));
  assert.deepEqual(panel.byClass("tt-facts")[0].byClass("tt-text").map((node) => node.text), ["Plus"]);
});

test("the bar can show every quota, the names, and only the AIs with a quota", () => {
  const { notch, label, widget } = setup();
  widget.update({ limit: "all" });
  assert.equal(notch.byClass("tt-item")[0].text, "44%20%");
  assert.match(label(), /^One 44%, resets in .*; 20%, resets in /);
  widget.update({ names: "on", unlimited: "off" });
  assert.equal(notch.byClass("tt-item")[0].text, "One44%");
  assert.ok(notch.byClass("tt-item").length < 4);
});

test("opening on a click ignores the pointer until the panel is open, and a second click closes it", () => {
  const { panel, key, name, hover, focus } = setup({ settings: { opening: "press" } });
  hover("one");
  focus(key("item:one"));
  assert.equal(panel.hidden, true);
  key("item:one").press();
  assert.equal(panel.hidden, false);
  hover("four");
  assert.equal(name(), "Four");
  key("item:four").press();
  assert.equal(panel.hidden, true);
});

test("a mark on every bar of a limit, docked too, says how much of the window is gone; the context has none", () => {
  const context = { usedPercent: 38, model: null, effort: null };
  const { notch, panel, hover } = setup({ snapshot: snapshotOf({ ...ONE, context }) });
  hover("one");
  const marks = (node) => node.byClass("tt-even").length;
  assert.deepEqual([marks(notch), marks(panel)], [1, ONE.limits.length]);
  assert.equal(panel.byClass("tt-gauge").length, ONE.limits.length + 1);
});

test("the host can hold the panel open while its settings change", () => {
  const { widget, panel, name, hover, leave, timers, escape } = setup();
  widget.hold(true);
  assert.deepEqual([panel.hidden, name()], [false, "One"]);
  hover("four");
  leave();
  timers.advance(1000);
  escape();
  assert.deepEqual([panel.hidden, name()], [false, "Four"]);
  widget.update({ panelSize: "large", side: "left" });
  assert.equal(panel.hidden, false);
  widget.hold(false);
  assert.equal(panel.hidden, true);
});

test("the AIs at rest can be hidden, and the bar says when no other is left", () => {
  const { source, notch, key, widget } = setup();
  const old = { ...FOUR, readAt: NOW - 3600 };
  source.set(snapshotOf(ONE, old));
  assert.ok(key("item:four"));
  widget.update({ resting: "off" });
  assert.deepEqual([key("item:four"), notch.byClass("tt-item").length], [undefined, 1]);
  source.set(snapshotOf(old));
  assert.match(notch.text, /No AI in use now/);
  source.set(snapshotOf());
  assert.match(notch.text, /Nothing to show/);
});
