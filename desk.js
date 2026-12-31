/** The page is a desk: the real bar and dashboard of TokTach, two windows and invented numbers. */
import { createDashboard, createMemorySource, createWidget, textFor } from "./app/src/index.js";
import { ANSWERS, DOWNLOAD, UNKNOWN } from "./answers.js";
import { createNumbers } from "./numbers.js";
import { playStory } from "./story.js";

const one = (selector, root = document) => root.querySelector(selector);
const [desk, dock, page, log, ideas, form, line, level, pace] = ["#desk", "#dock", "#dashboard", ".log", ".ideas", ".ask form", "#line", "#level", "#pace"].map((name) => one(name));
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const wait = (time) => new Promise((done) => setTimeout(done, time));
const text = textFor("en");
const numbers = createNumbers();
const source = createMemorySource(numbers.snapshot());
const usageSource = createMemorySource(numbers.usage());

/* The wall is a bar too. Before the bar arrives nobody knows how full it is. */
let known = calm.matches;
function paint() {
  one("#shelf time").textContent = new Date(numbers.now()).toLocaleTimeString("en", { hour: "2-digit", minute: "2-digit" });
  if (!known) {
    desk.dataset.state = "unknown";
    level.style.height = "50%";
    one("b", level).textContent = "?%";
    return;
  }
  const { used, elapsed } = numbers;
  level.style.height = `${used}%`;
  one("b", level).textContent = `${used}%`;
  pace.style.bottom = `${elapsed}%`;
  desk.dataset.state = used >= 100 ? "full" : used >= 80 ? "near" : "fine";
}
function refresh() {
  source.set(numbers.snapshot());
  usageSource.set(numbers.usage());
  paint();
}

/* Windows */
let top = 1;
const windows = [...document.querySelectorAll(".window")];
const raise = (node) => {
  if (Number(node.style.zIndex) === top) return;
  node.style.zIndex = ++top;
  windows.forEach((other) => other.classList.toggle("front", other === node));
};
function open(name) {
  if (name === "dashboard") return openDashboard();
  closeDashboard();
  const node = one(`#${name}`);
  node.hidden = false;
  raise(node);
  one(name === "terminal" ? "#line" : ".paper", node).focus({ preventScroll: true });
}
document.addEventListener("click", ({ target }) => {
  const name = target.closest("[data-open]")?.dataset.open;
  if (name) open(name);
  const closing = target.closest("[data-close]")?.closest(".window");
  if (!closing) return;
  closing.hidden = true;
  one(`#shelf [data-open="${closing.id}"]`).focus();
});
for (const node of windows) {
  node.addEventListener("pointerdown", () => raise(node));
  node.addEventListener("focusin", () => raise(node));
  one(".grip", node).addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || event.target.closest("button") || matchMedia("(max-width: 899px)").matches) return;
    const [box, room] = [node.getBoundingClientRect(), desk.getBoundingClientRect()];
    const [dx, dy] = [event.clientX - box.left, event.clientY - box.top];
    const between = (low, value, high) => Math.min(Math.max(low, value), high);
    const move = ({ clientX, clientY }) => {
      node.style.left = `${between(80 - box.width, clientX - dx, room.width - 80)}px`;
      node.style.top = `${between(0, clientY - dy, room.height - 40)}px`;
      node.style.right = "auto";
    };
    const stop = () => { removeEventListener("pointermove", move); };
    addEventListener("pointermove", move);
    addEventListener("pointerup", stop, { once: true });
    addEventListener("pointercancel", stop, { once: true });
  });
}

/* TokTach */
let settings = {};
let dashboard = null;
let back = null;
const widget = createWidget({ root: dock, source, text, now: numbers.now, onDashboard: openDashboard });
function openDashboard() {
  if (dashboard) return page.focus();
  back = document.activeElement;
  page.hidden = false;
  dashboard = createDashboard({
    root: page, source, usageSource, text, settings, now: numbers.now, onClose: closeDashboard,
    about: { version: "0.1.0", license: "GPL-3.0-only", copyright: "Copyright © 2026 Sived80", components: [] },
    onSettings(next) {
      settings = next;
      widget.update(next);
      desk.classList.toggle("behind", next.layer === "behind");
    },
    onEditing(view) {
      desk.classList.toggle("editing", view !== null);
      widget.hold(view === "panel");
    },
  });
  page.focus();
}
function closeDashboard() {
  if (!dashboard) return;
  dashboard.destroy();
  dashboard = null;
  desk.classList.remove("editing");
  widget.hold(false);
  page.hidden = true;
  if (back?.isConnected) back.focus();
}

/* Terminal */
let busy = false;
const asked = new Set();
function add(kind, words = "") {
  const node = document.createElement("p");
  node.className = kind;
  node.textContent = words;
  log.append(node);
  log.scrollTop = log.scrollHeight;
  return node;
}
async function write(node, words, pause) {
  if (calm.matches) node.textContent = words;
  else for (const part of words.match(/\S+\s*/g)) {
    node.textContent += part;
    log.scrollTop = log.scrollHeight;
    await wait(pause);
  }
  log.scrollTop = log.scrollHeight;
}
function button(words, action) {
  const node = document.createElement("button");
  node.type = "button";
  node.textContent = words;
  node.addEventListener("click", action);
  return node;
}
function suggest() {
  const left = ANSWERS.filter(({ ask }) => !asked.has(ask)).slice(0, 3);
  ideas.replaceChildren(...(numbers.full
    ? [button(`Wait ${span(numbers.minutesLeft)}`, skip)]
    : left.map(({ ask }) => button(ask, () => question(ask)))));
  log.scrollTop = log.scrollHeight;
}
const span = (minutes) => (minutes >= 60 ? `${Math.floor(minutes / 60)}h ${minutes % 60}m` : `${minutes}m`);

async function reply(words, link) {
  one("#said").textContent = words;
  const node = add("reply");
  await write(node, words, 28);
  if (!link) return;
  const anchor = document.createElement("a");
  Object.assign(anchor, { href: link.href, textContent: link.text });
  node.append(" ", anchor);
  log.scrollTop = log.scrollHeight;
}
async function question(words) {
  if (busy || !words.trim()) return;
  busy = true;
  add("you", words);
  if (numbers.full) {
    await reply(`Limit reached. It resets in ${span(numbers.minutesLeft)}.`);
  } else {
    const answer = ANSWERS.find(({ ask }) => ask === words) ?? ANSWERS.find((item) => item.words.test(words));
    if (answer) asked.add(answer.ask);
    numbers.spend();
    refresh();
    await reply(answer?.say ?? UNKNOWN, answer?.link);
    if (numbers.full) await reply("That was the last one: limit reached. The bar saw it coming. With TokTach on your PC, you would too.", DOWNLOAD);
  }
  suggest();
  busy = false;
}
async function skip() {
  if (busy) return;
  busy = true;
  add("note", `${span(numbers.minutesLeft)} later`);
  numbers.skip();
  refresh();
  await reply("Back to zero. In real life you have to wait.");
  if (asked.size === ANSWERS.length) asked.clear();
  suggest();
  busy = false;
  line.focus();
}
form.addEventListener("submit", (event) => {
  event.preventDefault();
  if (busy) return;
  const words = line.value;
  line.value = "";
  question(words);
});

async function tellStory() {
  const rest = [one("main"), one("#icons"), dock];
  desk.classList.add("telling");
  rest.forEach((node) => { node.inert = true; });
  document.querySelectorAll("#shelf > button").forEach((node) => { node.disabled = true; });
  await playStory({
    desk,
    arrive() { known = true; desk.classList.remove("telling"); desk.classList.add("told"); paint(); },
    hold: (on) => widget.hold(on),
  });
  desk.classList.remove("told");
  rest.forEach((node) => { node.inert = false; });
  document.querySelectorAll("#shelf > button").forEach((node) => { node.disabled = false; });
}

setInterval(refresh, 30_000);
raise(one("#terminal"));
suggest();
paint();
if (!calm.matches) await tellStory();
if (matchMedia("(hover: hover)").matches) line.focus({ preventScroll: true });
await wait(calm.matches ? 0 : 500);
if (asked.size === 0 && !busy) question(ANSWERS[0].ask);
