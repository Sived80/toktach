/** What the views use of the browser around the page. */
export const browserTimers = {
  set: (run, delay) => setTimeout(run, delay),
  clear: (id) => clearTimeout(id),
};

/** Listeners that can all be removed together. */
export function listen(pairs) {
  const stop = new AbortController();
  for (const [target, type, run] of pairs) target.addEventListener(type, run, { signal: stop.signal });
  return () => stop.abort();
}

/** Escape, unless another view used it already or it closes an open dropdown, which the browser does. */
export const isDismissal = (event) => event.key === "Escape" && !event.defaultPrevented && !event.target.closest?.("select:open");
