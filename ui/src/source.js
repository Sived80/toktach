/**
 * Where snapshots come from. The widget asks for one thing only:
 *   subscribe(listener) calls the listener with the current snapshot, if there is one, and with
 *   every later one, and returns a function that stops it.
 * Whoever hosts the widget writes its own source; this one holds the snapshot in memory.
 */
export function createMemorySource(initial) {
  const listeners = new Set();
  let current = initial;
  return {
    subscribe(listener) {
      listeners.add(listener);
      if (current !== undefined) listener(current);
      return () => listeners.delete(listener);
    },
    set(snapshot) {
      current = snapshot;
      listeners.forEach((listener) => listener(snapshot));
    },
  };
}
