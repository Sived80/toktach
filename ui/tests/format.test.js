import assert from "node:assert/strict";
import { test } from "node:test";
import { formatDuration, formatInstant, formatPercent } from "../src/model/format.js";
import { TEXTS, textFor } from "../src/text.js";

test("a percentage never rounds up to full", () => {
  assert.deepEqual([0, 12.5, 99.9, 100].map(formatPercent), ["0%", "12%", "99%", "100%"]);
});

test("a duration keeps its two largest units", () => {
  const units = { day: "d", hour: "h", minute: "m" };
  const durations = [1, 59, 60, 128, 1440, 1500, 10079].map((minutes) => formatDuration(minutes, units));
  assert.deepEqual(durations, ["1m", "59m", "1h", "2h 8m", "1d", "1d 1h", "6d 23h"]);
});

test("every language has the same texts and an unknown one falls back to English", () => {
  const shape = (texts) => Object.keys(texts).sort();
  assert.deepEqual(shape(TEXTS.it), shape(TEXTS.en));
  assert.equal(textFor("it-IT"), TEXTS.it);
  assert.equal(textFor("xx"), TEXTS.en);
  assert.equal(textFor(undefined), TEXTS.en);
});

test("an instant of today is an hour, a later one also has its day", () => {
  const now = Date.UTC(2027, 0, 14, 12) / 1000;
  const show = (hours) => formatInstant(now + hours * 3600, now, "en-GB", "UTC");
  assert.equal(show(2), "14:00");
  assert.match(show(26), /^Fri.*14:00$/);
});
