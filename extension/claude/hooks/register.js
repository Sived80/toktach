/**
 * Loaded by Claude Code. After each response the service says how much of each window is used:
 * these numbers and the size of the context of the model, and nothing else, go to one small file
 * that TokTach reads. No request is sent.
 */

/** The desktop app can use another account: its limits must not take the place of the others. */
const FILES = { terminal: "/.toktach/claude-limits.json", app: "/.toktach/claude-app-limits.json" };
const WINDOWS = ["five_hour", "seven_day"];

/** A mark after the name, such as the one of a larger context, is not in the logs. */
const nameOf = (model) => model.replace(/\[.*$/, "");

/** The model in use and the size of its context; null when Claude does not say it, as the limits count more. */
async function contextOf($, { window }) {
  try {
    return { model: nameOf(await $.session.model()), window };
  } catch {
    return null;
  }
}

/** The document to write, or null when the last response had no limits. */
function documentOf(rateLimits, context, at) {
  const windows = rateLimits.filter(({ kind }) => WINDOWS.includes(kind));
  if (windows.length === 0) return null;
  return { at, context, ...Object.fromEntries(windows.map(({ kind, percentUsed, resetsAt }) => [kind, { percentUsed, resetsAt: resetsAt ?? null }])) };
}

/** An open session that is not in use still has its old numbers: only a new response tells new ones. */
const isResponse = (changed) => changed.includes("cost") || changed.includes("rateLimits");

async function write($, { rateLimits, changed, context }) {
  if (!isResponse(changed)) return;
  const file = (await $.env.get("CLAUDE_CODE_ENTRYPOINT")) === "claude-desktop" ? FILES.app : FILES.terminal;
  const home = (await $.env.get("USERPROFILE")) ?? (await $.env.get("HOME"));
  const document = documentOf(rateLimits, await contextOf($, context), await $.clock.now());
  if (home && document) await $.fs.write(home + file, JSON.stringify(document));
}

export const register = (on) => {
  on("session.measure", async ($, e, next) => {
    try {
      await write($, e);
    } catch {
      // The session of the user goes on: TokTach then asks the program, as without this file.
    }
    return next(e);
  });
};
