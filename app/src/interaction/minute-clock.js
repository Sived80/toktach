/** One wake-up at the start of each minute, which is as often as the text on screen can change. */
const MINUTE = 60_000;

export function createMinuteClock({ timers, now, onTick }) {
  let waiting = null;

  function schedule() {
    waiting = timers.set(() => {
      schedule();
      onTick();
    }, MINUTE - (now() % MINUTE));
  }

  function stop() {
    if (waiting !== null) timers.clear(waiting);
    waiting = null;
  }

  return {
    start() {
      stop();
      schedule();
    },
    stop,
  };
}
