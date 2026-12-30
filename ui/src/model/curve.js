/** Smooth lines through the days. They never go above or below the two days they join. */

/** The slope at each point, limited so that the curve does not swing (Fritsch and Carlson). */
function slopes(points) {
  const steps = points.slice(1).map(([x, y], index) => (y - points[index][1]) / (x - points[index][0]));
  return points.map((_, index) => {
    const [before, after] = [steps[index - 1], steps[index]];
    if (before === undefined || after === undefined) return before ?? after ?? 0;
    if (before * after <= 0) return 0;
    return (2 * before * after) / (before + after);
  });
}

const write = (...numbers) => numbers.map((number) => Number(number.toFixed(2))).join(" ");

/** One piece of path for each pair of neighbours. */
export function pieces(points) {
  const slope = slopes(points);
  return points.slice(1).map(([x, y], index) => {
    const [fromX, fromY] = points[index];
    const third = (x - fromX) / 3;
    return `C${write(fromX + third, fromY + slope[index] * third, x - third, y - slope[index + 1] * third, x, y)}`;
  });
}

const move = ([x, y]) => `M${write(x, y)}`;
export const linePath = (points) => (points.length === 0 ? "" : move(points[0]) + pieces(points).join(""));

export function areaPath(upper, lower) {
  if (upper.length === 0) return "";
  const back = [...lower].reverse();
  return `${linePath(upper)}L${write(...back[0])}${pieces(back).join("")}Z`;
}

/** The runs of neighbours that are known: a missing day leaves a hole, not a line across it. */
export function runs(list) {
  const found = [[]];
  list.forEach((item, index) => {
    if (item === null) found.push([]);
    else found.at(-1).push([index, item]);
  });
  return found.filter((run) => run.length > 0);
}

/** The same shape with another number of points, to change one period into another. */
export function resample(list, length) {
  if (list.length === 0) return Array.from({ length }, () => 0);
  return Array.from({ length }, (_, index) => {
    const at = length === 1 ? list.length - 1 : (index / (length - 1)) * (list.length - 1);
    const [low, high] = [list[Math.floor(at)], list[Math.ceil(at)]];
    return low + (high - low) * (at % 1);
  });
}
