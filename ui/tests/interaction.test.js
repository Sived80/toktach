import assert from "node:assert/strict";
import { test } from "node:test";
import { createDisclosure } from "../src/interaction/disclosure.js";
import { createMinuteClock } from "../src/interaction/minute-clock.js";
import { FakeTimers } from "./fakes.js";

function disclosure() {
  const timers = new FakeTimers();
  const changes = [];
  const control = createDisclosure({ timers, switchDelay: 80, closeDelay: 250, onChange: (id) => changes.push(id) });
  const enter = (id) => {
    control.pointerEnter();
    control.itemEnter(id);
  };
  const leave = () => {
    control.itemLeave();
    control.pointerLeave();
  };
  return { timers, changes, control, enter, leave };
}

test("it opens after a short pause and not when the pointer only crosses it", () => {
  const { timers, changes, enter, leave } = disclosure();
  enter("a");
  timers.advance(79);
  leave();
  timers.advance(1000);
  assert.deepEqual(changes, []);
  enter("a");
  timers.advance(80);
  assert.deepEqual(changes, ["a"]);
});

test("another item takes its place, unless the pointer only crosses it on the way to the panel", () => {
  const { timers, changes, control, enter } = disclosure();
  enter("a");
  timers.advance(80);
  control.itemLeave();
  control.itemEnter("b");
  timers.advance(40);
  control.itemLeave();
  timers.advance(1000);
  assert.deepEqual(changes, ["a"]);
  control.itemEnter("b");
  timers.advance(80);
  assert.deepEqual(changes, ["a", "b"]);
});

test("the pointer has time to come back", () => {
  const { timers, changes, control, enter, leave } = disclosure();
  enter("a");
  timers.advance(80);
  leave();
  timers.advance(249);
  control.pointerEnter();
  timers.advance(1000);
  assert.deepEqual(changes, ["a"]);
  leave();
  timers.advance(250);
  assert.deepEqual(changes, ["a", null]);
});

test("keyboard focus opens it at once and keeps it open without the pointer", () => {
  const { timers, changes, control, enter, leave } = disclosure();
  control.focusIn("a");
  control.focusIn();
  assert.deepEqual(changes, ["a"]);
  enter("a");
  leave();
  timers.advance(1000);
  assert.deepEqual(changes, ["a"]);
  control.focusOut();
  timers.advance(250);
  assert.deepEqual(changes, ["a", null]);
});

test("a dismissed panel stays closed until the pointer comes back", () => {
  const { timers, changes, control, enter, leave } = disclosure();
  enter("a");
  timers.advance(80);
  control.dismiss();
  timers.advance(1000);
  assert.deepEqual(changes, ["a", null]);
  leave();
  enter("a");
  timers.advance(80);
  assert.deepEqual(changes, ["a", null, "a"]);
});

test("a press opens it without waiting", () => {
  const { timers, changes, control, enter } = disclosure();
  enter("a");
  control.show("a");
  timers.advance(1000);
  assert.deepEqual(changes, ["a"]);
});

test("nothing is left waiting after it is destroyed", () => {
  const { timers, changes, control, enter } = disclosure();
  enter("a");
  control.destroy();
  timers.advance(1000);
  assert.deepEqual([changes, timers.waiting], [[], 0]);
});

test("the clock ticks on the minute, once a minute, and stops", () => {
  const timers = new FakeTimers();
  timers.now = 45_000;
  const ticks = [];
  const clock = createMinuteClock({ timers, now: () => timers.now, onTick: () => ticks.push(timers.now) });
  clock.start();
  clock.start();
  timers.advance(120_000);
  assert.deepEqual(ticks, [60_000, 120_000]);
  clock.stop();
  timers.advance(600_000);
  assert.deepEqual([ticks.length, timers.waiting], [2, 0]);
});
