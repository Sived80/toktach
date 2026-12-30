/** Invented data for the preview. None of these numbers was read from a program. */

const MINUTE = 60;
const FIVE_HOURS = 300;
const DAY = 1440;
const WEEK = 10_080;

export function buildSamples(now) {
  const limit = (usedPercent, windowMinutes, minutesLeft) => ({ usedPercent, windowMinutes, resetsAt: now + minutesLeft * MINUTE });
  const ready = (name, limits, minutesAgo = 1) => ({ id: name.toLowerCase(), name, state: "ready", readAt: now - minutesAgo * MINUTE, limits });
  const without = (name, state, facts = {}, local) => ({ id: name.toLowerCase(), name, state, readAt: state === "no_limit" ? now : null, limits: [], facts, local, runsHere: local !== undefined });
  const working = (provider, usedPercent, model, effort, facts) => ({ ...provider, context: { usedPercent, model, effort }, facts });
  const claudeFacts = { responseSeconds: 1.8, compactions: 3 };
  const openaiFacts = { plan: "Plus", credits: 120, responseSeconds: 2.4 };
  const ollama = without("Ollama", "no_limit", { version: "1.2.3" }, { installed: 5, memoryGigabytes: 16, loaded: [{ name: "example-model:8b", gigabytes: 4.6, gpuPercent: 100, unloadsAt: now + 4 * MINUTE }] });
  const snapshot = (...providers) => ({ version: 1, providers });
  return {
    mixed: snapshot(
      { ...working(ready("Claude", [limit(44, FIVE_HOURS, 128), limit(20, WEEK, 5000)]), 38, "claude-opus-5-6", "high", claudeFacts), link: { state: "on", way: "choice" } },
      working(ready("OpenAI", [limit(72, FIVE_HOURS, 190), limit(35, WEEK, 7300)]), 81, "gpt-6.1-sol", "medium", openaiFacts),
      ready("Gemini", [limit(31, FIVE_HOURS, 205), limit(52, DAY, 610), limit(12, WEEK, 2900)]),
      ollama,
    ),
    accounts: snapshot(
      { ...working(ready("Claude", [limit(12, FIVE_HOURS, 214), limit(63, WEEK, 4860)], 9), 22, "claude-opus-5-6", "high", claudeFacts), account: "terminal", link: { state: "on", way: "extension" } },
      { ...working(ready("Claude", [limit(71, FIVE_HOURS, 96), limit(38, WEEK, 7900)]), 57, "claude-opus-5-6", "medium", {}), id: "claude-app", family: "claude", account: "app" },
      working(ready("OpenAI", [limit(39, FIVE_HOURS, 61), limit(35, WEEK, 7300)]), 54, "gpt-6.1-sol", "medium", openaiFacts),
      ollama,
    ),
    app: snapshot(
      { ...ready("Claude", [{ usedPercent: 34, windowMinutes: FIVE_HOURS, resetsAt: null }, { usedPercent: 64, windowMinutes: WEEK, resetsAt: null }], 7), link: { state: "on", way: "app" } },
      working(ready("OpenAI", [limit(39, FIVE_HOURS, 61), limit(35, WEEK, 7300)]), 54, "gpt-6.1-sol", "medium", openaiFacts),
      ollama,
    ),
    choose: snapshot(
      { ...working(without("Claude", "unavailable"), 22, "claude-opus-5-6", "high", claudeFacts), problem: "choose", link: { state: "off", way: "choice" } },
      working(ready("OpenAI", [limit(39, FIVE_HOURS, 61), limit(35, WEEK, 7300)]), 54, "gpt-6.1-sol", "medium", openaiFacts),
      ollama,
    ),
    four: snapshot(
      working(ready("Claude", [limit(44, FIVE_HOURS, 128), limit(20, WEEK, 5000)]), 38, "claude-opus-5-6", "high", claudeFacts),
      ready("Gemini", [limit(31, FIVE_HOURS, 205), limit(12, WEEK, 2900)]),
      working(ready("OpenAI", [limit(39, FIVE_HOURS, 61), limit(35, WEEK, 7300)]), 81, "gpt-6.1-sol", "medium", openaiFacts),
      ready("DeepSeek", [limit(21, WEEK, 4100)]),
    ),
    six: snapshot(
      working(ready("Claude", [limit(44, FIVE_HOURS, 128), limit(20, WEEK, 5000)]), 38, "claude-opus-5-6", "high", claudeFacts),
      working(ready("OpenAI", [limit(72, FIVE_HOURS, 190), limit(35, WEEK, 7300)]), 81, "gpt-6.1-sol", "medium", openaiFacts),
      ready("Gemini", [limit(31, FIVE_HOURS, 205), limit(52, DAY, 610), limit(100, WEEK, 2900)]),
      ready("DeepSeek", [limit(21, WEEK, 4100)]),
      without("Antigravity", "no_limit"),
      ollama,
    ),
    today: snapshot(
      working(without("Claude", "no_limit"), 22, "claude-opus-5-6", "high", claudeFacts),
      ready("OpenAI", [limit(62, FIVE_HOURS, 74), limit(15, WEEK, 9000)]),
      without("Antigravity", "no_limit"),
      ollama,
    ),
    full: snapshot(
      ready("Claude", [limit(97, FIVE_HOURS, 42), limit(60, WEEK, 5200)]),
      ready("Gemini", [limit(83, FIVE_HOURS, 190), limit(41, WEEK, 1500)]),
      ready("OpenAI", [limit(39, FIVE_HOURS, 61)]),
    ),
    problems: snapshot(
      { ...ready("Claude", [limit(55, FIVE_HOURS, 90)], 140), problem: "refused", link: { state: "on", way: "choice" } },
      working(ready("OpenAI", [limit(70, FIVE_HOURS, -3), limit(4, WEEK, 9000)], 5), 54, "gpt-6.1-sol", "high", openaiFacts),
      ready("DeepSeek", [limit(21, WEEK, -3)]),
      { ...without("Gemini", "unavailable"), problem: "no_answer", link: { state: "off", way: "setting" } },
      { ...without("Mistral", "unavailable"), problem: "broken_program" },
      { ...ollama, local: { ...ollama.local, loaded: [] } },
    ),
    empty: snapshot(),
    unreadable: { version: 0 },
  };
}
