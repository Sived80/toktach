/** From a snapshot and the time to what is on screen. Pure: no document, no clock of its own. */

/** Provisional, in percent used. The user chooses where the warning starts. */
const CRITICAL_FROM = 95;
/** A value read longer ago than this is marked as old. */
const STALE_AFTER_MINUTES = 30;
/** Before this share of a window has passed, a pace would be a guess. */
const PACE_FROM_PERCENT = 10;

function levelOf(percent, warningFrom) {
  if (percent >= CRITICAL_FROM) return "critical";
  return percent >= warningFrom ? "warning" : "ok";
}

/** If use goes on at the average of this window so far: does the quota last until the reset? */
function paceOf(percent, minutesLeft, windowMinutes) {
  const elapsed = windowMinutes - minutesLeft;
  if (elapsed * 100 < windowMinutes * PACE_FROM_PERCENT) return null;
  const endsInMinutes = percent > 0 ? Math.floor((elapsed * (100 - percent)) / percent) : Infinity;
  return endsInMinutes >= minutesLeft ? { lasts: true } : { lasts: false, endsInMinutes };
}

/** Once its window has reset, the old number is no longer true and the new one is not zero: it is not known. */
const awaited = (windowMinutes) => ({ percent: null, level: "awaited", windowMinutes, resetsAt: null, minutesLeft: null, elapsed: null, pace: null });

function buildLimit({ usedPercent, windowMinutes, resetsAt }, { now, old, warningFrom }) {
  // Of a window nobody has begun there is nothing to say.
  if (resetsAt === null) return { ...awaited(windowMinutes), percent: usedPercent, level: levelOf(usedPercent, warningFrom), unsaid: usedPercent > 0 };
  if (resetsAt <= now) return awaited(windowMinutes);
  const minutesLeft = Math.ceil((resetsAt - now) / 60);
  return {
    percent: usedPercent,
    level: levelOf(usedPercent, warningFrom),
    windowMinutes,
    resetsAt,
    minutesLeft,
    // Where the bar would be with an even use.
    elapsed: old ? null : Math.max(0, 100 - (minutesLeft / windowMinutes) * 100),
    pace: old ? null : paceOf(usedPercent, minutesLeft, windowMinutes),
  };
}

const isKnown = (limit) => limit.percent !== null;

function statusOf(provider, main) {
  if (provider.state !== "ready") return provider.state;
  if (main === null) return "no_limit";
  return isKnown(main) ? "limit" : "awaited";
}

/** Which limit stands for a provider: it gives its state and, unless all are docked, its number. `limits` goes from the shortest window to the longest. */
const fullest = (best, limit) => (best.percent >= limit.percent ? best : limit);
const tightest = (limits) => (limits.some(isKnown) ? limits.filter(isKnown).reduce(fullest) : (limits.at(0) ?? null));
const MAIN_LIMIT = {
  tightest,
  all: tightest,
  shortest: (limits) => limits.at(0) ?? null,
  longest: (limits) => limits.at(-1) ?? null,
};

/** The last conversation. It has no reset: it shrinks when the program compacts it. */
const buildContext = ({ usedPercent, model, effort }, warningFrom) => ({ percent: usedPercent, level: levelOf(usedPercent, warningFrom), model, effort });

/** The models in memory, the largest first. */
function buildLocal({ loaded, ...local }, now) {
  const models = loaded.map(({ unloadsAt, ...model }) => ({ ...model, minutesLeft: unloadsAt === null || unloadsAt <= now ? null : Math.ceil((unloadsAt - now) / 60) }));
  return { ...local, loaded: models.sort((a, b) => b.gigabytes - a.gigabytes) };
}

function buildRow(provider, place, now, settings, accounts) {
  const ageMinutes = provider.readAt === null ? null : Math.max(0, Math.floor((now - provider.readAt) / 60));
  const old = ageMinutes !== null && ageMinutes > STALE_AFTER_MINUTES;
  const warningFrom = Number(settings.warning);
  const context = provider.context && settings.context !== "off" ? buildContext(provider.context, warningFrom) : null;
  const local = provider.local && provider.state !== "unavailable" ? buildLocal(provider.local, now) : null;
  const limits = (provider.state === "ready" ? provider.limits : [])
    .map((limit) => buildLimit(limit, { now, old, warningFrom }))
    .sort((a, b) => a.windowMinutes - b.windowMinutes);
  const main = MAIN_LIMIT[settings.limit](limits);
  const hasLimit = limits.some(isKnown);
  const problem = provider.problem ?? null;
  return {
    id: provider.id,
    name: accounts[provider.account]?.(provider.name) ?? provider.name,
    brand: provider.name,
    place,
    // Two accounts of an AI have its colour: this one is told by its mark.
    second: provider.account === "app",
    runsHere: provider.runsHere === true,
    status: statusOf(provider, main),
    limits,
    main,
    docked: settings.limit === "all" ? limits : limits.filter((limit) => limit === main),
    context,
    local,
    problem,
    link: provider.link ?? null,
    works: problem === null || hasLimit || context !== null,
    facts: Object.entries(provider.facts ?? {}),
    ageMinutes,
    // What is wrong is always told.
    resting: problem === null && (provider.runsHere ? !local?.loaded.length : old),
    stale: old && (hasLimit || context !== null || local !== null),
  };
}

/** Without the AIs at rest, if the user does not want them: old numbers, or no model in memory. */
export const inUse = (rows, { resting }) => (resting === "on" ? rows : rows.filter((row) => !row.resting));

/** An AI with nothing to show and nothing wrong takes no place. */
const hasSomething = ({ status, context, problem }) => status !== "unavailable" || context !== null || problem !== null;

/** The online AIs that work, then the online ones with nothing but a problem, then those of this computer. */
const groupOf = (row) => (row.runsHere ? 2 : row.works ? 0 : 1);

/** `settings.context` is the choice of the view that asks, `accounts` the words of text.js for them. `now` is in Unix seconds, like every instant of the snapshot. */
export function buildRows(snapshot, now, settings, accounts) {
  // The place, and so the colour, is the one in the snapshot: it does not change when an AI breaks or is repaired.
  const families = [...new Set(snapshot.providers.map(({ family }) => family))];
  return snapshot.providers.map((provider) => buildRow(provider, families.indexOf(provider.family), now, settings, accounts)).filter(hasSomething).sort((a, b) => groupOf(a) - groupOf(b));
}
