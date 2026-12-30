/** Invented use over time for the preview. None of these numbers was read from a program. */

const DAY_MS = 86_400_000;
const LENGTH = 30;

/** Uneven but always the same: quiet weekends and a wave over the weeks. */
function shape(time, index, turn) {
  const weekend = [0, 6].includes(new Date(time).getUTCDay()) ? 0.25 : 1;
  return weekend * (0.55 + 0.45 * Math.sin(index * 0.9 + turn)) * (0.7 + index / 60);
}

export function buildUsageSample(now) {
  const times = Array.from({ length: LENGTH }, (_, index) => now - (LENGTH - 1 - index) * DAY_MS);
  const days = times.map((time) => new Date(time).toISOString().slice(0, 10));
  const series = (provider, model, turn, { input, output, cached, cost }, unpriced = 0) => {
    const list = (peak, digits) => times.map((time, index) => Number((peak * shape(time, index, turn)).toFixed(digits)));
    return {
      provider,
      model,
      input: list(input, 0),
      output: list(output, 0),
      cached: list(cached, 0),
      cost: cost === null ? days.map(() => null) : list(cost, 2),
      // A day without a cost must have responses that explain it.
      unpriced: list(unpriced, 0).map((count) => (cost === null ? Math.max(1, count) : count)),
    };
  };
  return {
    version: 1,
    currency: "USD",
    pricesOn: "2026-12-27",
    euro: { dollars: 1.0662, on: "2026-12-29" },
    days,
    series: [
      series("claude", "claude-opus-5-6", 0, { input: 2.1e6, output: 9e5, cached: 9e7, cost: 44 }),
      series("claude", "claude-sonnet-5-5", 2, { input: 1.4e6, output: 6e5, cached: 6e7, cost: 15 }),
      series("claude", "claude-haiku-5-5", 4, { input: 4e5, output: 1e5, cached: 2e6, cost: 0.12 }),
      series("openai", "gpt-6.1-sol", 1, { input: 1.8e6, output: 2e5, cached: 2.6e7, cost: 9 }),
      series("openai", "gpt-6.3-astra", 3, { input: 3e5, output: 5e4, cached: 3e6, cost: 5.5 }),
      series("openai", "codex-auto-review", 5, { input: 2e5, output: 1e4, cached: 4e5, cost: null }, 7),
      series("gemini", "gemini-example", 2.5, { input: 1.1e6, output: 2e5, cached: 5e6, cost: 4 }),
    ],
  };
}
