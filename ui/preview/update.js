/** A pretend newer version. The first download fails its check, the next one goes well. */
import { createMemorySource } from "../src/index.js";

const SIZE = 12 * 1024 * 1024;
const offer = { version: "9.9.9", notes: ["A first change", "A second change"] };
let work = 0;
let good = false;

export const updateSource = createMemorySource({ ...offer, state: "available" });
const pause = (time) => new Promise((resolve) => setTimeout(resolve, time));

async function download() {
  const mine = ++work;
  for (let got = 0; got <= SIZE; got += SIZE / 24) {
    updateSource.set({ ...offer, state: "downloading", got, total: SIZE });
    await pause(100);
    if (mine !== work) return;
  }
  updateSource.set(good ? { ...offer, state: "installing" } : { ...offer, state: "failed", fault: "signature" });
  if (good) await pause(1500);
  if (good) updateSource.set({ state: "current" });
  good = !good;
}

export function followUpdate(wish) {
  if (wish === "install") return void download();
  work += 1;
  updateSource.set({ ...offer, state: "available" });
}
