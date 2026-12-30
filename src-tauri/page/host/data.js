/** What the two pages have in common: the data and the choices, received from the program. */
import { createMemorySource, textFor } from "../index.js";

const { core, event } = window.__TAURI__;
/** For who must know when it could not be done. */
export const demand = (name, values) => core.invoke(name, values);
export const ask = (name, values) => demand(name, values).catch((error) => console.error(name, error));
export const text = textFor(navigator.language);
/** The only word that belongs to the program and not to the views. */
export const QUIT = navigator.language.startsWith("it") ? "Esci" : "Quit";

const minutesFromUtc = () => -new Date().getTimezoneOffset();

/** Listens first and then asks for the last reading, so that none is lost in between. */
export async function connect() {
  const [source, usageSource, updateSource] = [createMemorySource(), createMemorySource(), createMemorySource()];
  let offset = minutesFromUtc();
  function receive(reading) {
    if (!reading) return;
    // Without a snapshot the views say that the data cannot be read.
    source.set(reading.snapshot ?? null);
    if (reading.usage) usageSource.set(reading.usage);
    if (offset === minutesFromUtc()) return;
    // Summer time, or a journey: from the next reading the days begin at the new midnight.
    offset = minutesFromUtc();
    ask("start", { utcOffset: offset });
  }
  await event.listen("reading", ({ payload }) => receive(payload));
  let told = false;
  await event.listen("update", ({ payload }) => {
    told = true;
    updateSource.set(payload);
  });
  const { settings, reading, update, sealsReports, byHand } = await core.invoke("start", { utcOffset: offset });
  receive(reading);
  if (!told) updateSource.set(update);
  return { source, usageSource, updateSource, settings, sealsReports, byHand };
}

export const onSettings = (listener) => event.listen("settings", ({ payload }) => listener(payload));
