/** One change over time, frame by frame. Without frames, or for who wants less motion here or in the system, it is immediate. */
const LENGTH = 600;
const slowDown = (part) => 1 - (1 - part) ** 3;

export function createMotion(view, isOff = () => false) {
  let waiting = null;
  const still = () => isOff() || !view?.requestAnimationFrame || view.document.hidden || view.matchMedia("(prefers-reduced-motion: reduce)").matches;

  function stop() {
    if (waiting !== null) view.cancelAnimationFrame(waiting);
    waiting = null;
  }

  return {
    /** Calls `step` with the part done, from 0 to 1. A new change replaces the one before. */
    run(step) {
      stop();
      if (still()) {
        step(1);
        return;
      }
      const start = view.performance.now();
      const frame = (time) => {
        const part = Math.min(1, Math.max(0, (time - start) / LENGTH));
        waiting = part < 1 ? view.requestAnimationFrame(frame) : null;
        step(slowDown(part));
      };
      step(0);
      waiting = view.requestAnimationFrame(frame);
    },
    stop,
  };
}
