import assert from "node:assert/strict";
import { test } from "node:test";
import { OPTIONS, isSwitch, readSettings } from "../src/model/settings.js";
import { TEXTS } from "../src/text.js";
import { PAGES } from "../src/view/dashboard/settings.js";

const DEFAULTS = Object.fromEntries(Object.entries(OPTIONS).map(([name, values]) => [name, values[0]]));

test("without choices the defaults apply", () => {
  assert.deepEqual(readSettings(undefined), DEFAULTS);
  assert.deepEqual(readSettings({}), DEFAULTS);
  assert.deepEqual([DEFAULTS.side, DEFAULTS.limit, DEFAULTS.warning, DEFAULTS.names], ["top", "tightest", "80", "off"]);
});

test("a known choice is kept, an unknown one falls back alone", () => {
  assert.deepEqual(readSettings({ limit: "longest", side: "middle", other: 1 }), { ...DEFAULTS, limit: "longest" });
  assert.deepEqual(readSettings({ limit: "toString" }), DEFAULTS);
});

test("every choice has a name in every language", () => {
  for (const { settings } of Object.values(TEXTS)) {
    for (const [name, values] of Object.entries(OPTIONS)) {
      assert.ok(settings[name].label, name);
      if (isSwitch(name)) continue;
      assert.deepEqual(Object.keys(settings[name].options).sort(), [...values].sort(), name);
    }
  }
});

test("every choice has a place in the column", () => {
  assert.deepEqual(Object.values(PAGES).flatMap(Object.values).flat().sort(), Object.keys(OPTIONS).sort());
});
