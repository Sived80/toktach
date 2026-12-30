import assert from "node:assert/strict";
import { test } from "node:test";
import { createDashboard, createMemorySource } from "../src/index.js";
import { TEXTS } from "../src/text.js";
import { FakeDocument, FakeTimers } from "./fakes.js";

function setup(first) {
  const document = new FakeDocument();
  const root = document.createElement("div");
  const [startupSource, wishes, saved] = [createMemorySource(first), [], []];
  const empty = createMemorySource({ version: 1, providers: [] });
  createDashboard({ root, document, timers: new FakeTimers(), source: empty, usageSource: createMemorySource(), startupSource, text: TEXTS.en, onError: () => {}, onSettings: (next) => saved.push(next), onStartup: (wanted) => wishes.push(wanted) });
  const [box] = root.children;
  const key = (value) => box.all((node) => node.getAttribute("data-key") === value)[0];
  const [group] = box.byClass("tt-startup");
  return { startupSource, wishes, saved, key, group, note: group.byClass("tt-note")[0], input: key("startup") };
}

test("a host that cannot open with the computer shows no choice", () => {
  for (const nothing of [undefined, null, "something new"]) assert.equal(setup(nothing).group.hidden, true);
});

test("the switch shows what the system says, and asks the host", () => {
  const { startupSource, wishes, saved, group, note, input } = setup("off");
  assert.match(group.text, /^StartupOpen when the PC starts/);
  assert.deepEqual([group.hidden, input.checked, note.hidden], [false, false, true]);
  for (const wanted of [true, false]) {
    input.checked = wanted;
    input.dispatchEvent(new Event("change"));
    startupSource.set(wanted ? "on" : "off");
    assert.equal(input.checked, wanted);
  }
  assert.deepEqual([wishes, saved], [[true, false], []]);
});

test("a switch turned off by the system says where to turn it on", () => {
  const { startupSource, note, input } = setup("on");
  startupSource.set("blocked");
  assert.deepEqual([input.checked, note.hidden], [false, false]);
  assert.match(note.text, /Task Manager/);
  startupSource.set("on");
  assert.deepEqual([input.checked, note.hidden], [true, true]);
});

test("the default settings leave it as it is", () => {
  const { wishes, key, input } = setup("on");
  key("settings:reset").press();
  assert.deepEqual([wishes, input.checked, key("startup")], [[], true, input]);
});
