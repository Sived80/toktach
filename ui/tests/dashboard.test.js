import assert from "node:assert/strict";
import { test } from "node:test";
import { createDashboard, createMemorySource, createWidget } from "../src/index.js";
import { TEXTS } from "../src/text.js";
import { FakeDocument, FakeTimers } from "./fakes.js";

const NOW = Date.UTC(2026, 11, 27, 12) / 1000;
const provider = { id: "one", name: "One", state: "ready", readAt: NOW, limits: [{ usedPercent: 44, windowMinutes: 300, resetsAt: NOW + 9000 }] };
const days = ["2026-12-25", "2026-12-26", "2026-12-27"];
const series = (id, model, cost) => ({ provider: id, model, input: [1, 1, 1], output: [1, 1, 1], cached: [1, 1, 1], cost, unpriced: [0, 0, 0] });
const usage = { version: 1, currency: "USD", pricesOn: "2026-12-27", days, series: [series("one", "big", [10, 20, 30]), series("two", "<b>small</b>", [1, 2, 3])] };

function setup({ record = usage, onExport, sealsReports, onRead, byHand, about = {} } = {}) {
  const document = new FakeDocument();
  const root = document.createElement("div");
  const timers = new FakeTimers();
  timers.now = NOW * 1000;
  const source = createMemorySource({ version: 1, providers: [provider] });
  const usageSource = createMemorySource(record);
  const errors = [];
  const saved = [];
  const edited = [];
  const linked = [];
  let closed = 0;
  const options = { root, source, usageSource, document, timers, now: () => timers.now, text: TEXTS.en, onError: (error) => errors.push(error.message), about: { version: "1.2.3", components: [{ name: "part", version: "2", license: "MIT" }], ...about }, onSettings: (next) => saved.push(next), onEditing: (view) => edited.push(view), onLink: (...wish) => linked.push(wish), onExport, sealsReports, onRead, byHand };
  const dashboard = createDashboard({ ...options, onClose: () => (closed += 1) });
  const [box] = root.children;
  const key = (value) => box.all((node) => node.getAttribute("data-key") === value)[0];
  const readout = () => box.byClass("tt-readout")[0].text;
  const tip = () => box.byClass("tt-tip")[0];
  const choose = (option, value) => {
    key(`set:${option}`).value = value;
    key(`set:${option}`).dispatchEvent(new Event("change"));
  };
  const press = (node, name) => node.dispatchEvent(Object.assign(new Event("keydown", { cancelable: true }), { key: name }));
  return { document, timers, source, usageSource, errors, saved, edited, linked, dashboard, box, key, readout, tip, choose, press, closed: () => closed };
}

test("it shows every quota with its bar, the total and every model", () => {
  const { box, readout } = setup();
  assert.match(box.byClass("tt-quota")[0].text, /One44%Window 5hResets in 2h 30mResets at .*Updated now$/);
  assert.equal(box.byClass("tt-gauge")[0].getAttribute("aria-valuenow"), "44");
  assert.match(readout(), /^\$66\.00December 25.*27, 2026, estimated at the public prices of December 27, 2026, not a bill/);
  assert.deepEqual(box.byClass("tt-table")[0].all((node) => node.getAttribute("scope") === "row").map((node) => node.text), ["big", "<b>small</b>"]);
});

test("the dashboard says what is wrong, beside good bars and alone", () => {
  const { box, source } = setup();
  const broken = { id: "two", name: "Two", state: "unavailable", readAt: null, limits: [], problem: "broken_program" };
  source.set({ version: 1, providers: [broken, { ...provider, problem: "refused" }] });
  const [first, second] = box.byClass("tt-quota").map((node) => node.text);
  assert.match(first, /^One44%.*Too many requests/);
  assert.match(second, /^TwoThe installed program does not start/);
});

test("the dashboard keeps the row of an awaited limit beside what is wrong", () => {
  const { box, source } = setup();
  source.set({ version: 1, providers: [{ ...provider, limits: [{ ...provider.limits[0], resetsAt: NOW - 60 }], problem: "refused" }] });
  assert.match(box.byClass("tt-quota")[0].text, /^One\u2013Window 5hwaiting for dataToo many requests/);
});

test("a card says the day under the pointer, and the total stays", () => {
  const { box, key, readout, tip } = setup();
  assert.equal(tip().hidden, true);
  box.byClass("tt-day")[1].dispatchEvent(new Event("pointerenter"));
  assert.match(tip().text, /^Saturday, December 26, estimated\$22\.00two\$2\.00One\$20\.00/);
  assert.deepEqual([tip().hidden, tip().style.values["--tt-at"]], [false, "50%"]);
  assert.match(readout(), /^\$66\.00/);
  key("chart").dispatchEvent(new Event("pointerleave"));
  assert.equal(tip().hidden, true);
});

test("the arrow keys choose a day, starting from the last, and stop at the ends", () => {
  const { key, tip, press } = setup();
  const seen = ["ArrowLeft", "ArrowLeft", "ArrowLeft", "ArrowLeft", "ArrowRight"].map((name) => {
    press(key("chart"), name);
    return tip().byClass("tt-value")[0].text;
  });
  assert.deepEqual(seen, ["$33.00", "$22.00", "$11.00", "$11.00", "$22.00"]);
});

test("another measure changes the numbers and keeps the control and its focus", () => {
  const { document, key, readout, choose } = setup();
  const control = key("set:measure");
  control.focus();
  choose("measure", "tokens");
  assert.match(readout(), /^18December 25/);
  assert.doesNotMatch(readout(), /estimated/);
  assert.equal(key("set:measure"), control);
  assert.equal(document.activeElement, control);
});

test("a provider has one colour in its bars, in the chart and in the table", () => {
  const { box } = setup();
  const accents = (name) => box.byClass(name).map((node) => node.getAttribute("data-accent"));
  assert.deepEqual(accents("tt-layer"), ["1", "2"]);
  assert.equal(box.byClass("tt-gauge")[0].byClass("tt-track")[0].getAttribute("data-accent"), "1");
  assert.deepEqual(box.byClass("tt-table")[0].byClass("tt-key").map((node) => node.getAttribute("data-accent")), ["1", "2"]);
});

test("a bar moves from its last length, and stands still when nothing changed", () => {
  const { source, timers, box } = setup();
  const lengths = () => ["--tt-was", "--tt-used"].map((name) => box.byClass("tt-quota")[0].byClass("tt-fill")[0].style.values[name]);
  assert.deepEqual(lengths(), ["0%", "44%"]);
  timers.advance(60_000);
  assert.deepEqual(lengths(), ["44%", "44%"]);
  source.set({ version: 1, providers: [{ ...provider, limits: [{ ...provider.limits[0], usedPercent: 50 }] }] });
  assert.deepEqual(lengths(), ["44%", "50%"]);
});

test("pointing at a provider dims the others in the chart", () => {
  const { box } = setup();
  const [one] = box.byClass("tt-readout")[0].byClass("tt-part");
  const dim = () => box.byClass("tt-layer").map((layer) => layer.getAttribute("data-dim"));
  one.dispatchEvent(new Event("pointerenter"));
  assert.deepEqual(dim(), ["false", "true"]);
  one.dispatchEvent(new Event("pointerleave"));
  assert.deepEqual(dim(), ["false", "false"]);
});

test("without a record, or with one it cannot read, it says so and keeps the quotas", () => {
  const waiting = setup({ record: null });
  assert.deepEqual(waiting.errors, ["unknown usage form"]);
  assert.match(waiting.box.byClass("tt-usage")[0].text, /not readable/);
  assert.match(waiting.box.text, /44%/);
  waiting.usageSource.set(usage);
  assert.match(waiting.readout(), /\$66/);
  waiting.usageSource.set({ ...usage, series: [] });
  assert.match(waiting.box.byClass("tt-usage")[0].text, /Nothing used/);
});

test("today is not a whole day, and says so", () => {
  const { box, key, tip, press } = setup();
  assert.match(box.byClass("tt-day")[2].text, /today/);
  press(key("chart"), "End");
  assert.match(tip().text, /Sunday, December 27, so far, estimated/);
  assert.notEqual(box.byClass("tt-sofar")[0].getAttribute("d"), "");
  assert.equal(key("chart").getAttribute("aria-valuenow"), "3");
  assert.match(key("chart").getAttribute("aria-valuetext"), /so far.*\$33\.00, One \$30\.00, two \$3\.00/);
});

test("new data keeps the chosen day and the focus", () => {
  const { document, source, usageSource, key, tip, press } = setup();
  const chart = key("chart");
  chart.focus();
  press(chart, "Home");
  source.set({ version: 1, providers: [{ ...provider, readAt: NOW - 5 }] });
  assert.equal(key("chart"), chart, "a new percentage does not touch the chart");
  usageSource.set({ ...usage, series: [series("one", "big", [11, 20, 30])] });
  assert.match(tip().text, /^Friday.*\$11\.00/);
  assert.equal(document.activeElement, key("chart"));
});

test("an unreadable snapshot removes the quotas, not the names and colours of the chart", () => {
  const { source, box, readout } = setup();
  source.set({ version: 0 });
  assert.equal(box.byClass("tt-quotas")[0].text, "Data not readable");
  assert.match(readout(), /One\$60/);
});

test("the button and Escape close it, but not while a dropdown is open", () => {
  const { document, key, closed } = setup();
  const escape = (target) => document.dispatchEvent(Object.defineProperty(Object.assign(new Event("keydown"), { key: "Escape" }), "target", { value: target }));
  key("close").press();
  document.openDropdown = key("set:period");
  escape(key("set:period"));
  assert.equal(closed(), 1);
  document.openDropdown = null;
  escape(document);
  assert.equal(closed(), 2);
  const used = Object.assign(new Event("keydown", { cancelable: true }), { key: "Escape" });
  used.preventDefault();
  document.dispatchEvent(used);
  assert.equal(closed(), 2, "another view used it");
});

test("time moves the quotas, not the chart; destroyed, it leaves nothing behind", () => {
  const { timers, box, key, dashboard, document } = setup();
  const chart = key("chart");
  timers.advance(60_000);
  assert.match(box.byClass("tt-quota")[0].text, /Resets in 2h 29m.*Updated 1m/);
  assert.equal(key("chart"), chart);
  document.hidden = true;
  document.dispatchEvent(new Event("visibilitychange"));
  assert.equal(timers.waiting, 0);
  dashboard.destroy();
  assert.deepEqual([timers.waiting, box.removed], [0, true]);
});

test("the panel has the button of the dashboard only if its host can open it", () => {
  const open = (onDashboard) => {
    const document = new FakeDocument();
    const root = document.createElement("div");
    const timers = new FakeTimers();
    createWidget({ root, source: createMemorySource({ version: 1, providers: [provider] }), document, timers, now: () => NOW * 1000, text: TEXTS.en, onDashboard });
    const key = (value) => root.children[0].all((node) => node.getAttribute("data-key") === value)[0];
    key("item:one").press();
    panel = root.children[0].byClass("tt-panel")[0];
    return key("dashboard");
  };
  let panel;
  let opened = 0;
  open(() => (opened += 1)).press();
  assert.deepEqual([opened, panel.hidden], [1, true]);
  assert.equal(open(undefined), undefined);
});

test("a limit that ends before its reset says so on its own bar, not beside the name", () => {
  const { source, box } = setup();
  const limit = (usedPercent, windowMinutes) => ({ usedPercent, windowMinutes, resetsAt: NOW + 9000 });
  const warnings = () => box.byClass("tt-gauge").map((gauge) => gauge.byClass("tt-ends").map((node) => node.byClass("tt-text")[0].text));
  source.set({ version: 1, providers: [{ ...provider, limits: [limit(90, 300), limit(10, 600)] }] });
  assert.equal(warnings().length, 2);
  assert.match(warnings()[0][0], /^runs out in \d+m$/);
  assert.deepEqual(warnings()[1], []);
  source.set({ version: 1, providers: [{ ...provider, limits: [limit(100, 300)] }] });
  assert.deepEqual(warnings(), [[]], "it has run out already");
});

test("a model without a price says so, and one with some is at least its cost", () => {
  const { usageSource, box } = setup();
  const costs = () => box.byClass("tt-table")[0].all((node) => node.tag === "td" && node.getAttribute("class") !== "tt-count").map((node) => node.text);
  usageSource.set({ ...usage, series: [{ ...series("one", "some", [10, 20, null]), unpriced: [0, 0, 4] }, { ...series("one", "none", [null, null, null]), unpriced: [1, 1, 1] }] });
  assert.deepEqual(costs(), ["\u2265 $30.00", "no price"]);
});

test("a quota has its facts, each with its name for a screen reader", () => {
  const { source, box } = setup();
  source.set({ version: 1, providers: [{ ...provider, facts: { plan: "plus", credits: 1200, responseSeconds: 1.84 } }] });
  assert.equal(box.byClass("tt-facts")[0].text, "Plan PlusCredits 1.2KTime to the first word 1.8s");
});

test("the head has the app with its version", () => {
  assert.equal(setup().box.byClass("tt-brand")[0].text, "TokTach1.2.3");
});

test("the settings are a column, and a choice applies at once and is given to the host", () => {
  const { box, key, saved, document, closed } = setup();
  const [column] = box.byClass("tt-settings");
  assert.equal(column.hidden, true);
  key("settings").press();
  assert.deepEqual([column.hidden, key("settings").getAttribute("aria-pressed")], [false, "true"]);
  key("set:warning:70").dispatchEvent(new Event("change"));
  key("set:side:left").dispatchEvent(new Event("change"));
  assert.deepEqual([saved.length, saved.at(-1).warning, saved.at(-1).side], [2, "70", "left"]);
  assert.equal(box.getAttribute("data-warning"), "70");
  key("set:side:left").focus();
  const escape = () => document.dispatchEvent(Object.defineProperty(Object.assign(new Event("keydown", { cancelable: true }), { key: "Escape" }), "target", { value: document }));
  escape();
  assert.deepEqual([column.hidden, document.activeElement, closed()], [true, key("settings"), 0]);
  escape();
  assert.equal(closed(), 1);
});

test("the cross closes the settings, and a reset draws the first choices again", () => {
  const { box, key, saved, document } = setup();
  const [column] = box.byClass("tt-settings");
  key("settings").press();
  Object.assign(key("set:motion"), { checked: false }).dispatchEvent(new Event("change"));
  assert.deepEqual([saved.at(-1).motion, box.getAttribute("data-motion")], ["off", "off"]);
  key("settings:reset").press();
  assert.deepEqual([saved.at(-1).motion, key("set:motion").getAttribute("checked")], ["on", ""]);
  key("settings:close").focus();
  key("settings:close").press();
  assert.deepEqual([column.hidden, document.activeElement], [true, key("settings")]);
});

test("the information has the version, the license and the components, and Escape closes only it", () => {
  const { box, key, document, closed } = setup();
  const [dialog] = box.byClass("tt-about");
  key("settings").press();
  key("about").press();
  assert.equal(dialog.open, true);
  assert.match(dialog.text, /TokTachVersion 1\.2\.3.*Not chosen yet.*no telemetry.*part 2MIT/);
  document.dispatchEvent(Object.defineProperty(Object.assign(new Event("keydown", { cancelable: true }), { key: "Escape" }), "target", { value: document }));
  assert.deepEqual([box.byClass("tt-settings")[0].hidden, closed()], [false, 0]);
  key("about:close").press();
  assert.equal(dialog.open, false);
});

test("the information says whose the app is and under which terms, without any warranty", () => {
  const dialog = (about) => setup({ about }).box.byClass("tt-about")[0].text;
  assert.match(dialog({ copyright: "Copyright \u00a9 2026 Someone", license: "GPL-3.0-only" }), /LicenseCopyright \u00a9 2026 SomeoneFree software under the GNU General Public License, version 3.*without any warranty.*Components of others \u00b7 1part/);
  assert.match(dialog({ license: "Another" }), /LicenseAnotherIndependent project.*not affiliated.*Your data/);
});

test("the texts of the licenses are opened by the host, and a button says when it could not", async () => {
  const asked = [];
  const { key } = setup({ about: { license: "GPL-3.0-only" }, onRead: async (which) => {
    asked.push(which);
    if (which === "others") throw new Error("not there");
  } });
  key("read:license").press();
  key("read:others").press();
  await new Promise(setImmediate);
  assert.deepEqual(asked, ["license", "others"]);
  assert.deepEqual([key("read:license").text, key("read:others").text], ["Read the license", "Could not open"]);
  assert.equal(setup({ about: { license: "GPL-3.0-only" } }).key("read:license"), undefined);
});

test("the costs change currency at once, and say at which exchange", () => {
  const { choose, box, key, readout, saved, usageSource } = setup({ record: { ...usage, euro: { dollars: 1.1, on: "2026-12-28" } } });
  assert.match(readout(), /^\$66\.00/);
  key("set:currency:eur").dispatchEvent(new Event("change"));
  assert.equal(saved.at(-1).currency, "eur");
  assert.match(readout(), /^\u20ac60\.00.*public prices of December 27, 2026, at the ECB exchange rate of December 28 \(\u20ac1\u00a0=\u00a0\$1\.1000\), not a bill/);
  assert.match(box.byClass("tt-table")[0].text, /\u20ac54\.55/);
  choose("measure", "tokens");
  assert.doesNotMatch(readout(), /ECB/);
  choose("measure", "cost");
  usageSource.set({ ...usage, euro: { dollars: 1.1, on: "2027-01-02" } });
  assert.match(readout(), /exchange rate of January 2, 2027/);
  usageSource.set(usage);
  assert.match(readout(), /^\$66\.00.*2026, not a bill/);
});

test("the context can be left out of the dashboard alone", () => {
  const { source, box, key } = setup();
  source.set({ version: 1, providers: [{ ...provider, context: { usedPercent: 38 } }] });
  const gauges = () => box.byClass("tt-gauge").length;
  assert.equal(gauges(), 2);
  Object.assign(key("set:dashboardContext"), { checked: false }).dispatchEvent(new Event("change"));
  assert.equal(gauges(), 1);
});

test("an AI of this computer shows its models, not a missing quota", () => {
  const { source, box } = setup();
  const model = (name, gigabytes) => ({ name, gigabytes, gpuPercent: 75, unloadsAt: NOW + 240 });
  const show = (loaded, memoryGigabytes) => source.set({ version: 1, providers: [{ ...provider, state: "no_limit", limits: [], local: { installed: 5, loaded, memoryGigabytes } }] });
  const rows = () => box.byClass("tt-quotas")[0].byClass("tt-gauge").map((node) => node.text);
  show([model("small", 2), model("large", 8.5), model("tiny", 1)], 16);
  const lit = box.byClass("tt-pip").map((node) => node.getAttribute("data-lit"));
  assert.deepEqual([lit.length, lit.filter((one) => one === "true").length], [5, 3]);
  const [pool, large, small, memory, ...rest] = rows();
  assert.match(pool, /^3\/5/);
  assert.match(large, /^75%.*GPU.*large.*4m$/);
  assert.match(small, /^75%.*small/);
  assert.match(memory, /^11\.5 GB.*Memory.*of 16 GB$/);
  assert.equal(rest.length, 0);
  assert.equal(box.byClass("tt-gauge")[3].byClass("tt-fill")[0].style.values["--tt-used"], "71.875%");
  assert.doesNotMatch(box.byClass("tt-quotas")[0].text, /No limit/);
  show([model("large", 8.5)]);
  assert.deepEqual([rows().length, /8\.5 GB$/.test(rows()[0])], [2, true], "without a total there is no bar for the memory");
  show([{ name: "bare" }]);
  assert.match(rows()[1], /^–.*bare$/);
  show([], 16);
  assert.match(box.byClass("tt-quotas")[0].text, /No model in memory/);
});

test("the bar and the panel have a section of their own, and only there the host shows them", () => {
  const { box, key, edited, dashboard, document, closed } = setup();
  const [main, views] = box.byClass("tt-groups");
  const state = () => [main.hidden, views.hidden, key("settings:back").hidden, box.getAttribute("data-editing")];
  const escape = () => document.dispatchEvent(Object.defineProperty(Object.assign(new Event("keydown", { cancelable: true }), { key: "Escape" }), "target", { value: document }));
  key("settings").press();
  for (const group of main.byClass("tt-group")) group.dispatchEvent(new Event("pointerenter"));
  assert.deepEqual([state().slice(0, 3), edited], [[false, true, true], []]);
  key("settings:views").press();
  assert.deepEqual([state(), edited, document.activeElement], [[true, false, false, "true"], ["bar"], key("settings:back")]);
  const [bar, panel] = views.byClass("tt-group");
  for (const group of [bar, panel, panel]) group.dispatchEvent(new Event("pointerenter"));
  bar.dispatchEvent(new Event("focusin"));
  assert.deepEqual(edited, ["bar", "panel", "bar"], "nothing is said twice");
  key("settings:back").press();
  assert.deepEqual([state(), edited.at(-1), document.activeElement], [[false, true, true, "false"], null, key("settings:views")]);
  key("settings:views").press();
  key("settings:reset").press();
  assert.equal(views.hidden, false);
  escape();
  assert.deepEqual([views.hidden, box.byClass("tt-settings")[0].hidden, closed()], [true, false, 0]);
  key("settings:views").press();
  key("settings:close").press();
  assert.equal(edited.at(-1), null);
  key("settings").press();
  assert.equal(views.hidden, true, "it opens on the first page");
  key("settings:views").press();
  dashboard.destroy();
  assert.deepEqual(edited.slice(-2), ["bar", null]);
});

const withLink = (state, problem = "refused", way = "setting") => ({ version: 1, providers: [{ ...provider, problem, link: state && { state, way } }] });

test("a link is offered only beside a problem, and says what it changes first", () => {
  const { box, key, source, linked } = setup();
  assert.equal(key("link:one"), undefined);
  source.set(withLink("off", null));
  assert.equal(key("link:one"), undefined, "nothing is wrong");
  source.set(withLink("off"));
  assert.match(box.byClass("tt-problem")[0].text, /come back by themselvesLink One$/);
  key("link:one").press();
  const [, dialog] = box.byClass("tt-about");
  assert.equal(dialog.open, true);
  assert.match(dialog.text, /^Link One.*One entry is added to the settings.*no account/);
  assert.deepEqual(linked, [], "nothing changes before the second press");
  key("link:later").press();
  key("link:one").press();
  key("link:connect").press();
  assert.deepEqual([linked, dialog.open], [[["one", "later"], ["one", "connect"]], false]);
  source.set(withLink("failed"));
  assert.match(key("link:one").text, /try again/);
});

test("once linked the row is quiet, and the settings take it back", () => {
  const { box, key, source, linked } = setup();
  assert.equal(key("linked:one"), undefined);
  source.set(withLink("waiting", "no_data", "extension"));
  assert.match(box.byClass("tt-problem")[0].text, /Restart One in the terminal$/);
  source.set(withLink("on", null, "extension"));
  assert.equal(key("link:one"), undefined);
  key("linked:one").press();
  assert.match(box.byClass("tt-about")[1].text, /^One is linked.*Code tab of the app.*The extension is removed/);
  key("link:close").press();
  assert.deepEqual(linked, []);
  key("linked:one").press();
  key("link:disconnect").press();
  assert.deepEqual(linked, [["one", "disconnect"]]);
  source.set(withLink("on", null));
  key("linked:one").press();
  assert.match(box.byClass("tt-about")[1].text, /its own program while you use it in the terminal.*The entry is removed/);
});

test("while an AI is asked by choice the row says nothing, and the settings let the user change it", () => {
  const { box, key, source, linked } = setup();
  source.set(withLink("on", null, "choice"));
  assert.equal(key("link:one"), undefined);
  assert.match(box.byClass("tt-settings")[0].text, /Limits asked of OneChange/);
  key("linked:one").press();
  const [, dialog] = box.byClass("tt-about");
  assert.match(dialog.text, /^Limits of OneThey come from.*Ask now and then, the default.*If you have two accounts, you see both\.CloseDo not ask any moreLink$/);
  key("link:close").press();
  assert.deepEqual(linked, []);
  for (const wish of ["stop", "connect"]) {
    key("linked:one").press();
    key(`link:${wish}`).press();
  }
  assert.deepEqual(linked, [["one", "stop"], ["one", "connect"]]);
  source.set(withLink("on", "refused", "choice"));
  assert.match(box.byClass("tt-problem")[0].text, /come back by themselvesChoose$/);
  source.set(withLink("failed", null, "choice"));
  assert.match(key("linked:one").text, /try again/);
});

test("who has only the app is told where the limits come from, and what the link adds", () => {
  const { box, key, source, linked } = setup();
  source.set(withLink("on", null, "app"));
  assert.equal(key("link:one"), undefined);
  assert.match(box.byClass("tt-settings")[0].text, /Limits from the app of OneChange/);
  key("linked:one").press();
  assert.match(box.byClass("tt-about")[1].text, /^Limits of OneNowThey come from the file.*asks nothing.*LinkWith a small extension.*when they start again.*CloseLink$/);
  key("link:connect").press();
  assert.deepEqual(linked, [["one", "connect"]]);
});

test("an AI that is asked nothing lets the user choose, and that is not something wrong", () => {
  const { box, key, source, linked } = setup();
  source.set(withLink("off", "choose", "choice"));
  const [status] = box.byClass("tt-problem");
  assert.match(status.text, /^Choose how to receive its limitsChoose$/);
  assert.equal(status.byClass("tt-icon").length, 0);
  key("link:one").press();
  assert.match(box.byClass("tt-about")[1].text, /TokTach asks nothing until you choose\..*Not nowAsk now and thenLink$/);
  key("link:later").press();
  key("link:one").press();
  key("link:ask").press();
  assert.deepEqual(linked, [["one", "ask"]]);
});

test("two accounts of an AI have a row each and one place in the chart", () => {
  const { box, source, readout } = setup();
  const before = readout();
  source.set({ version: 1, providers: [{ ...provider, family: "one", account: "terminal" }, { ...provider, id: "one-app", family: "one", account: "app" }] });
  const names = box.byClass("tt-quota").map((row) => row.byClass("tt-name")[0]);
  assert.deepEqual(names.map((name) => name.text), ["One terminal", "One app"]);
  const keys = names.map((name) => name.byClass("tt-key")[0]);
  assert.deepEqual(keys.map((one) => one.getAttribute("data-second")), ["false", "true"]);
  assert.equal(keys[0].getAttribute("data-accent"), keys[1].getAttribute("data-accent"));
  assert.equal(readout(), before);
});

const settled = () => new Promise((resolve) => setTimeout(resolve));

test("the record of events is exported for the developer or for the user, and the dialog says how it went", async () => {
  assert.equal(setup().key("export"), undefined, "a host that cannot do it");
  const asked = [];
  const answers = [{ place: "downloads", name: "a.txt" }, Promise.resolve({ place: "home", name: "b.txt" }), { fault: "seal" }, undefined, Promise.reject(new Error("no"))];
  answers[4].catch(() => {});
  const { box, key } = setup({ sealsReports: true, onExport: (reader) => (asked.push(reader), answers.shift()) });
  assert.match(box.byClass("tt-settings")[0].text, /ProblemsRecord of eventsExport/);
  const dialog = box.byClass("tt-about")[2];
  const seen = [];
  for (const reader of ["developer", "me", "developer", "me", "me"]) {
    key("export").press();
    assert.match(dialog.text, /^Export the record.*Never conversations.*For the developer.*Masked and encrypted.*For me.*readable by anyone/);
    key(`report:${reader}`).press();
    await settled();
    seen.push(dialog.text);
    key("report:close").press();
    assert.equal(dialog.open, false);
  }
  assert.deepEqual(asked, ["developer", "me", "developer", "me", "me"]);
  assert.match(seen[0], /^Saved in Downloadsa\.txt.*encrypted/);
  assert.match(seen[1], /^Saved in your folderb\.txt.*readable by anyone/);
  assert.match(seen[2], /^Record not exported.*could not be encrypted, so nothing was saved/);
  assert.match(seen[3], /^Record not exported.*could not be written/);
  assert.equal(seen[4], seen[3]);
});

test("without the key of the developer the record is exported only for the user", async () => {
  const asked = [];
  const { box, key } = setup({ onExport: (reader) => void asked.push(reader) });
  key("export").press();
  const dialog = box.byClass("tt-about")[2];
  assert.doesNotMatch(dialog.text, /eveloper/);
  assert.equal(key("report:developer"), undefined);
  key("report:me").press();
  key("report:close").press();
  await settled();
  assert.deepEqual([asked, dialog.open], [["me"], false]);
  key("export").press();
  assert.match(dialog.text, /^Export the record/, "it begins again");
});

test("the choice of the limits also tells the line to write by hand, when the host knows it", () => {
  const line = '"env": { "NAME": "~/folder" }';
  const open = (byHand) => {
    const { box, key, source } = setup({ byHand });
    source.set(withLink("on", null, "choice"));
    key("settings").press();
    key("linked:one").press();
    return box.byClass("tt-about")[1];
  };
  const told = open(line);
  assert.match(told.text, /LinkA small extension.*Press Link.*by hand.*the result is the same.*settings\.json/);
  assert.equal(told.byClass("tt-code")[0].text, line);
  assert.equal(open(undefined).byClass("tt-code").length, 0);
});

test("the dashboard hides the AIs at rest too, never one with a problem, and their link stays in the settings", () => {
  const { box, source, key, saved } = setup();
  const old = { ...provider, id: "two", name: "Two", readAt: NOW - 3600, link: { state: "on", way: "extension" } };
  const names = () => box.byClass("tt-quota").map((node) => node.text.slice(0, 3));
  source.set({ version: 1, providers: [provider, old] });
  assert.deepEqual(names(), ["One", "Two"]);
  key("set:resting").checked = false;
  key("set:resting").dispatchEvent(new Event("change"));
  assert.equal(saved.at(-1).resting, "off");
  assert.deepEqual(names(), ["One"]);
  assert.ok(key("linked:two"));
  source.set({ version: 1, providers: [provider, { ...old, problem: "refused" }] });
  assert.deepEqual(names(), ["One", "Two"]);
  source.set({ version: 1, providers: [old] });
  assert.match(box.text, /No AI in use now/);
});
