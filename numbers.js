/** Invented numbers for the desk. They move when the visitor asks something. */
const MINUTE = 60;
const DAY_MS = 86_400_000;
const FIVE_HOURS = 300;
const START = { used: 58, week: 41, context: 34, asked: 0 };

export function createNumbers() {
  let skipped = 0;
  const now = () => Date.now() + skipped;
  const seconds = () => Math.floor(now() / 1000);
  const opened = seconds();
  let state = { ...START, resetsAt: opened + 96 * MINUTE };

  return {
    now,
    get used() { return state.used; },
    get full() { return state.used >= 100; },
    /** How much of the five hours has gone by, from 0 to 100. */
    get elapsed() { return state.resetsAt === null ? 0 : 100 - ((state.resetsAt - seconds()) / (FIVE_HOURS * MINUTE)) * 100; },
    get minutesLeft() { return Math.max(1, Math.ceil(((state.resetsAt ?? seconds()) - seconds()) / MINUTE)); },
    /** A question uses some of the limit, and a long conversation uses more. */
    spend() {
      const asked = state.asked + 1;
      state = {
        used: Math.min(100, state.used + 6 + (asked % 3) * 2),
        week: Math.min(99, state.week + 1),
        context: Math.min(92, state.context + 5),
        asked,
        resetsAt: state.resetsAt ?? seconds() + FIVE_HOURS * MINUTE,
      };
    },
    /** The visitor waits for the reset without waiting. */
    skip() {
      skipped += Math.max(0, (state.resetsAt ?? seconds()) - seconds()) * 1000;
      state = { ...state, used: 0, context: 4, resetsAt: null };
    },
    snapshot() {
      const at = seconds();
      const limit = (usedPercent, windowMinutes, resetsAt) => ({ usedPercent, windowMinutes, resetsAt });
      return {
        version: 1,
        providers: [
          {
            id: "claude", name: "Claude", state: "ready", readAt: at,
            limits: [limit(state.used, FIVE_HOURS, state.resetsAt), limit(state.week, 10_080, opened + 5200 * MINUTE)],
            context: { usedPercent: state.context, model: "claude-opus-5-6", effort: "high" },
            facts: { responseSeconds: 1.8, compactions: 1 },
          },
          {
            id: "openai", name: "OpenAI", state: "ready", readAt: at - MINUTE,
            limits: [limit(27, FIVE_HOURS, at + 131 * MINUTE), limit(35, 10_080, opened + 7300 * MINUTE)],
            context: { usedPercent: 54, model: "gpt-6.1-sol", effort: "medium" },
            facts: { plan: "Plus", responseSeconds: 2.4 },
          },
          {
            id: "antigravity", name: "Antigravity", state: "ready", readAt: at - MINUTE,
            limits: [limit(44, FIVE_HOURS, at + 160 * MINUTE), limit(19, 10_080, opened + 6100 * MINUTE)],
          },
          {
            id: "ollama", name: "Ollama", state: "no_limit", readAt: at, limits: [], runsHere: true, facts: { version: "1.2.3" },
            local: { installed: 5, memoryGigabytes: 16, loaded: [{ name: "example-model:8b", gigabytes: 4.6, gpuPercent: 100, unloadsAt: at + 4 * MINUTE }] },
          },
        ],
      };
    },
    usage() {
      const LENGTH = 30;
      const times = Array.from({ length: LENGTH }, (_, index) => now() - (LENGTH - 1 - index) * DAY_MS);
      const shape = (time, index, turn) => ([0, 6].includes(new Date(time).getUTCDay()) ? 0.25 : 1) * (0.55 + 0.45 * Math.sin(index * 0.9 + turn)) * (0.7 + index / 60);
      const series = (provider, model, turn, peaks, live = 0) => {
        const list = (peak, digits) => times.map((time, index) => Number((peak * (shape(time, index, turn) + (index === LENGTH - 1 ? live * state.asked : 0))).toFixed(digits)));
        return { provider, model, input: list(peaks[0], 0), output: list(peaks[1], 0), cached: list(peaks[2], 0), cost: list(peaks[3], 2), unpriced: times.map(() => 0) };
      };
      return {
        version: 1, currency: "USD", pricesOn: "2026-12-27", euro: { dollars: 1.0662, on: "2026-12-29" },
        days: times.map((time) => new Date(time).toISOString().slice(0, 10)),
        series: [
          series("claude", "claude-opus-5-6", 0, [2.1e6, 9e5, 9e7, 44], 0.05),
          series("claude", "claude-sonnet-5-5", 2, [1.4e6, 6e5, 6e7, 15]),
          series("openai", "gpt-6.1-sol", 1, [1.8e6, 2e5, 2.6e7, 9]),
          series("openai", "gpt-6.3-astra", 3, [3e5, 5e4, 3e6, 5.5]),
        ],
      };
    },
  };
}
