/**
 * The only thing the widget receives: a plain snapshot, version 1, described in ui/README.md.
 * Anything outside the described form is refused or marked as unavailable here, so the rest of the
 * widget can trust its input.
 */

const SNAPSHOT_VERSION = 1;
const STATES = new Set(["ready", "no_limit", "unavailable"]);
/** Why something is missing. A name not known here says only that there are no data. */
const PROBLEMS = new Set(["broken_program", "no_program", "too_long", "no_answer", "stopped", "refused", "choose", "not_running", "no_data"]);
/** Which account of an AI used here with two. */
const ACCOUNTS = new Set(["terminal", "app"]);
const MAX_PROVIDERS = 12;
const MAX_LIMITS = 8;
const MAX_LOADED = 16;
const MAX_TEXT = 40;

const isText = (value) => typeof value === "string" && value.trim() !== "";
const isCount = (value) => Number.isFinite(value) && value >= 0;
const isWhole = (value) => Number.isInteger(value) && value >= 0;

/** What a provider can tell besides its limits. An unknown fact is dropped. */
const text = (value) => (isText(value) ? value.slice(0, MAX_TEXT) : undefined);
const whole = (value) => (isWhole(value) ? value : undefined);
const count = (value) => (isCount(value) ? value : undefined);
const FACTS = {
  plan: text,
  credits: count,
  responseSeconds: count,
  compactions: whole,
  version: text,
};

/** How full the last conversation is. Without a percentage there is nothing to draw. */
function readContext(raw) {
  if (!isCount(raw?.usedPercent)) return null;
  return { usedPercent: Math.min(raw.usedPercent, 100), model: text(raw.model) ?? null, effort: text(raw.effort) ?? null };
}

function readFacts(raw) {
  const known = Object.entries(FACTS).map(([name, read]) => [name, read(raw?.[name])]);
  return Object.fromEntries(known.filter(([, value]) => value !== undefined));
}

/** The models of a program that runs them on this computer. */
function readModel(raw) {
  if (!isText(raw?.name)) return [];
  const gpuPercent = isCount(raw.gpuPercent) ? Math.min(raw.gpuPercent, 100) : null;
  return [{ name: text(raw.name), gigabytes: count(raw.gigabytes) ?? null, gpuPercent, unloadsAt: count(raw.unloadsAt) ?? null }];
}

function readLocal(raw) {
  if (!isWhole(raw?.installed) || !Array.isArray(raw.loaded)) return null;
  const loaded = raw.loaded.slice(0, MAX_LOADED).flatMap(readModel);
  const memoryGigabytes = count(raw.memoryGigabytes) || null;
  return { installed: Math.max(raw.installed, loaded.length), memoryGigabytes, loaded };
}

/** Where its limits come from, when the user can choose: how it stands and what it changes on the computer. */
const LINK_STATES = new Set(["off", "waiting", "on", "failed"]);
const LINK_WAYS = new Set(["app", "choice", "extension", "setting"]);
const readLink = (raw) => (LINK_STATES.has(raw?.state) && LINK_WAYS.has(raw.way) ? { state: raw.state, way: raw.way } : null);

const readProblem = (raw) => (PROBLEMS.has(raw) ? raw : isText(raw) ? "no_data" : null);

/** A reset that is null is not known: nobody has begun the window, or the source never says it. */
function readLimit(raw) {
  const { usedPercent, windowMinutes, resetsAt } = raw ?? {};
  if (!isCount(usedPercent) || !isCount(windowMinutes) || windowMinutes === 0 || !(isCount(resetsAt) || resetsAt === null)) {
    return [];
  }
  return [{ usedPercent: Math.min(usedPercent, 100), windowMinutes, resetsAt }];
}

function readProvider(raw) {
  const { id, name, state, readAt, limits, context, facts, local, runsHere, problem, link, family, account } = raw ?? {};
  if (!isText(id) || !isText(name)) {
    return [];
  }
  const head = { id, name: name.slice(0, MAX_TEXT), runsHere: runsHere === true, family: isText(family) ? family : id, account: ACCOUNTS.has(account) ? account : null };
  if (!STATES.has(state)) {
    return [{ ...head, state: "unavailable", readAt: null, limits: [], context: null, facts: {}, local: null, problem: "no_data", link: null }];
  }
  return [
    {
      ...head,
      state,
      readAt: isCount(readAt) ? readAt : null,
      limits: Array.isArray(limits) ? limits.slice(0, MAX_LIMITS).flatMap(readLimit) : [],
      context: readContext(context),
      facts: readFacts(facts),
      local: readLocal(local),
      problem: readProblem(problem),
      link: readLink(link),
    },
  ];
}

export function readSnapshot(raw) {
  if (raw?.version !== SNAPSHOT_VERSION || !Array.isArray(raw.providers)) {
    throw new TypeError("unknown snapshot form");
  }
  return { providers: raw.providers.slice(0, MAX_PROVIDERS).flatMap(readProvider) };
}
