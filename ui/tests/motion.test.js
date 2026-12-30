import assert from "node:assert/strict";
import { test } from "node:test";
import { createMotion } from "../src/interaction/motion.js";
import { areaPath, linePath, resample, runs } from "../src/model/curve.js";
import { between, stackOf } from "../src/view/dashboard/areas.js";

function fakeView({ reduced = false } = {}) {
  const waiting = new Map();
  let id = 0;
  return {
    document: { hidden: false },
    performance: { now: () => 0 },
    matchMedia: () => ({ matches: reduced }),
    requestAnimationFrame: (run) => (waiting.set(++id, run), id),
    cancelAnimationFrame: (key) => waiting.delete(key),
    frame(time) {
      const runs = [...waiting.values()];
      waiting.clear();
      runs.forEach((run) => run(time));
    },
    waiting,
  };
}

test("a change goes from 0 to 1 and then stops asking for frames", () => {
  const view = fakeView();
  const seen = [];
  createMotion(view).run((part) => seen.push(part));
  [100, 300, 600].forEach(view.frame);
  assert.deepEqual([seen[0], seen.at(-1), view.waiting.size], [0, 1, 0]);
  assert.ok(seen.every((part, index) => index === 0 || part > seen[index - 1]));
});

test("a new change replaces the one before, and stop leaves nothing", () => {
  const view = fakeView();
  const motion = createMotion(view);
  let old = 0;
  motion.run(() => (old += 1));
  motion.run(() => {});
  view.frame(100);
  assert.equal(old, 1);
  motion.stop();
  assert.equal(view.waiting.size, 0);
});

test("with less motion, or without frames, the change is immediate", () => {
  for (const view of [fakeView({ reduced: true }), undefined]) {
    const seen = [];
    createMotion(view).run((part) => seen.push(part));
    assert.deepEqual(seen, [1]);
  }
});

test("the curve stays between the two days it joins", () => {
  const points = [[0, 0], [100, 100], [200, 100], [300, 20], [400, 90]];
  const numbers = linePath(points).match(/-?[\d.]+/g).map(Number);
  const heights = numbers.filter((_, index) => index % 2 === 1);
  // Three heights for each piece, after the first point.
  points.slice(1).forEach(([, to], index) => {
    const [low, high] = [Math.min(to, points[index][1]), Math.max(to, points[index][1])];
    heights.slice(1 + index * 3, 4 + index * 3).forEach((height) => assert.ok(height >= low && height <= high, `${height}`));
  });
});

test("one day alone still has a path, and nothing has none", () => {
  assert.equal(linePath([[5, 5]]), "M5 5");
  assert.equal(areaPath([[5, 5]], [[5, 9]]), "M5 5L5 9Z");
  assert.equal(areaPath([], []), "");
});

test("a missing day leaves a hole", () => {
  assert.deepEqual(runs([1, 2, null, 4]), [[[0, 1], [1, 2]], [[3, 4]]]);
  assert.deepEqual(runs([null]), []);
});

test("a period turns into another one by its shape", () => {
  assert.deepEqual(resample([0, 10], 3), [0, 5, 10]);
  assert.deepEqual(resample([0, 5, 10], 2), [0, 10]);
  assert.deepEqual([resample([], 2), resample([3, 4], 1)], [[0, 0], [4]]);
});

test("layers stand on each other, and move from where they were", () => {
  const day = (...values) => ({ total: { value: values.some((value) => value === null) ? null : 1 }, parts: values.map((value) => ({ amount: { value } })) });
  const stack = stackOf({ top: 10, parts: [{ place: 0 }, { place: 3 }], days: [day(2, 3), day(null, null)] });
  assert.deepEqual(stack, [{ place: 0, bounds: [[0, 0.2], null] }, { place: 3, bounds: [[0.2, 0.5], null] }]);
  assert.deepEqual(between([], stack, 0)[1].bounds, [[0, 0], null]);
  assert.deepEqual(between(stack, stack, 0.5)[0].bounds, [[0, 0.2], null]);
  assert.deepEqual(between([], stack, 1), stack);
});
