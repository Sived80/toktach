import assert from "node:assert/strict";
import { test } from "node:test";
import { createDashboard, createMemorySource } from "../src/index.js";
import { TEXTS } from "../src/text.js";
import { FakeDocument, FakeTimers } from "./fakes.js";

const MEGABYTE = 1024 * 1024;
const offer = { state: "available", version: "2.0.0", notes: ["<b>Faster</b>", "Smaller"] };

function setup(first) {
  const document = new FakeDocument();
  const root = document.createElement("div");
  const [updateSource, wishes, saved] = [createMemorySource(first), [], []];
  const empty = createMemorySource({ version: 1, providers: [] });
  const dashboard = createDashboard({ root, document, timers: new FakeTimers(), source: empty, usageSource: createMemorySource(), updateSource, text: TEXTS.en, about: { version: "1.2.3" }, onError: () => {}, onSettings: (next) => saved.push(next), onUpdate: (wish) => wishes.push(wish) });
  const [box] = root.children;
  const key = (value) => box.all((node) => node.getAttribute("data-key") === value)[0];
  const dialog = () => box.byClass("tt-about").at(-1);
  return { updateSource, wishes, saved, dashboard, box, key, dialog, group: () => box.byClass("tt-updates")[0] };
}

test("a host without updates shows neither the sign nor the group", () => {
  for (const nothing of [undefined, null]) {
    const { box, key, group } = setup(nothing);
    assert.deepEqual([key("update:sign"), group().hidden], [undefined, true]);
    assert.match(box.byClass("tt-brand")[0].text, /^TokTach1\.2\.3$/);
  }
});

test("the information speaks of the daily check only in an app that has it", () => {
  const { box, updateSource } = setup(null);
  const [line] = box.byClass("tt-credits")[0].all((node) => /^Once a day/.test(node.text));
  assert.equal(line.hidden, true);
  updateSource.set({ state: "idle" });
  assert.equal(line.hidden, false);
});

test("the line says only what is known, and asks", () => {
  const { updateSource, wishes, key, group, saved } = setup({ state: "idle" });
  assert.match(group().text, /^UpdatesNot checked yetCheckCheck every day$/);
  key("update:check").press();
  updateSource.set({ state: "checking" });
  assert.equal(key("update:check"), undefined);
  updateSource.set({ state: "current" });
  assert.match(group().text, /TokTach is up to dateCheck/);
  updateSource.set({ state: "failed", fault: "network" });
  assert.match(group().text, /could not be checkedCheck/i);
  assert.equal(key("update:sign"), undefined);
  assert.deepEqual(wishes, ["check"]);
  const daily = key("set:updates");
  daily.checked = false;
  daily.dispatchEvent(new Event("change"));
  assert.equal(saved.at(-1).updates, "off");
});

test("a newer version has a sign, and nothing is downloaded before the second press", () => {
  const { updateSource, wishes, key, dialog } = setup({ state: "current" });
  updateSource.set(offer);
  assert.equal(key("update:sign").getAttribute("aria-label"), "Version 2.0.0 is available");
  for (const way of ["update:sign", "update:open"]) {
    key(way).press();
    assert.equal(dialog().open, true);
    assert.match(dialog().text, /^TokTach 2\.0\.0.*<b>Faster<\/b>Smaller.*checks its signature/);
    key("update:later").press();
    assert.deepEqual([dialog().open, wishes], [false, []]);
  }
  key("update:sign").press();
  key("update:install").press();
  assert.deepEqual(wishes, ["install"]);
});

test("a download is followed and can be cancelled, an installation cannot", () => {
  const { updateSource, wishes, key, dialog } = setup(offer);
  key("update:sign").press();
  updateSource.set({ ...offer, state: "downloading", got: 3 * MEGABYTE, total: 12 * MEGABYTE });
  assert.match(dialog().text, /3 of 12 MB/);
  const [bar] = dialog().byClass("tt-progress");
  assert.deepEqual([bar.getAttribute("value"), bar.getAttribute("max")], [String(3 * MEGABYTE), String(12 * MEGABYTE)]);
  updateSource.set({ ...offer, state: "downloading", got: 3 * MEGABYTE, total: null });
  assert.match(dialog().text, /3 MB/);
  key("update:cancel").press();
  assert.deepEqual([wishes, dialog().open], [["cancel"], false]);

  key("update:sign").press();
  const escape = () => {
    const event = new Event("cancel", { cancelable: true });
    dialog().dispatchEvent(event);
    return event.defaultPrevented;
  };
  updateSource.set({ ...offer, state: "downloading", got: 0, total: null });
  assert.equal(escape(), false);
  assert.deepEqual(wishes, ["cancel", "cancel"]);
  updateSource.set({ ...offer, state: "installing" });
  assert.equal(escape(), true);
  assert.equal(key("update:cancel"), undefined);
});

test("a failure says why, keeps the present version and can be tried again", () => {
  const { updateSource, wishes, key, dialog } = setup(offer);
  key("update:open").press();
  const seen = ["signature", "network", "install"].map((fault) => {
    updateSource.set({ ...offer, state: "failed", fault });
    return dialog().text;
  });
  assert.equal(new Set(seen).size, 3);
  assert.match(seen[0], /signature of TokTach/);
  key("update:install").press();
  assert.deepEqual(wishes, ["install"]);
  updateSource.set({ state: "checking", version: "2.0.0", notes: [] });
  assert.equal(dialog().open, true, "a look of every day does not close it");
  updateSource.set({ state: "current" });
  assert.equal(dialog().open, false);
});
