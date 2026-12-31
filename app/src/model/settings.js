/**
 * What the user can choose. A new choice needs a line here, its meaning where it is used, its name
 * in text.js and its place in view/dashboard/settings.js. The first value of each is the default.
 */
const ON = ["on", "off"];
const OFF = ["off", "on"];
export const OPTIONS = Object.freeze({
  // The docked bar
  side: ["top", "right", "bottom", "left"],
  // Only the host can apply this one: it owns the window.
  layer: ["front", "behind"],
  size: ["normal", "small", "large"],
  limit: ["tightest", "shortest", "longest", "all"],
  figures: ["both", "number", "bar"],
  names: OFF,
  unlimited: ON,
  // The panel
  opening: ["hover", "press"],
  panelSize: ["normal", "large"],
  panelContext: ON,
  // The dashboard
  models: ON,
  facts: ON,
  dashboardContext: ON,
  currency: ["usd", "eur"],
  // Every view
  resting: ON,
  warning: ["80", "70", "90"],
  reset: ["both", "left", "instant"],
  motion: ON,
  // Only a host with updates shows and applies this one.
  updates: ON,
});

/** An option that is only on or off is drawn as a switch. */
export const isSwitch = (name) => OPTIONS[name].includes("off");

/** Every option with a known value: an unknown one falls back to its default. */
export function readSettings(raw, options = OPTIONS) {
  const entries = Object.entries(options).map(([name, values]) => [name, values.includes(raw?.[name]) ? raw[name] : values[0]]);
  return Object.fromEntries(entries);
}
