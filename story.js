/** The opening: somebody tries to work and keeps checking the limits, until the bar arrives. */
const CHECKS = [
  { think: "how much have I got left?", title: "Claude usage", at: [52, 9], rows: [["Session", 58, "resets in 1h 36m"], ["Week", 41, "resets on Monday"]] },
  { think: "and Codex?", title: "Codex usage", at: [8, 50], left: [["5-hour limit", 73, "2h 11m"], ["Weekly limit", 65, "Tuesday"]] },
  { think: "Antigravity, too", title: "Antigravity", at: [60, 45], lines: ["> /usage", "", "5 hours   44%", "Week      19%"] },
  { think: "what's Claude at now?", title: "Claude usage", at: [38, 24], rows: [["Session", 58, "resets in 1h 35m"], ["Week", 41, "resets on Monday"]] },
  { think: "still 58. and Codex?", title: "Codex usage", at: [20, 12], left: [["5-hour limit", 73, "2h 10m"], ["Weekly limit", 65, "Tuesday"]] },
  { think: "is a model still in memory?", title: "Ollama", at: [47, 58], lines: ["> ollama ps", "", "example-model:8b", "4.6 GB   100% GPU"] },
];
/* One page says what is used, another what is left: each AI has its own way. */
/** What is written between one check and the next: it stops in the middle of a word. */
const WORK = ["Monday\n\n1. Fix the log", "in page\n2. Ans", "wer the ema", "ils\n3. Wr", "ite t", "h"];
const REST = "e tests\n4. Go home early";

function make(kind, words, parent) {
  const node = document.createElement("div");
  node.className = kind;
  if (words !== undefined) node.textContent = words;
  parent?.append(node);
  return node;
}

/** @param arrive called when the bar comes down; @param hold keeps its panel open */
export async function playStory({ desk, arrive, hold }) {
  let hurry = false;
  let wake = () => {};
  const nap = (time) => (hurry ? Promise.resolve() : new Promise((done) => {
    const timer = setTimeout(done, time);
    wake = () => { clearTimeout(timer); done(); };
  }));

  const stage = make("story", undefined, desk);
  const scene = make("scene", undefined, stage);
  scene.setAttribute("aria-hidden", "true");
  const work = make("sheet work", undefined, scene);
  make("sheet-top", "to do.txt", work);
  const paper = make("typed", "", work);
  const hand = make("hand", undefined, scene);
  const thought = make("thought", "", hand);
  const skip = document.createElement("button");
  skip.type = "button";
  skip.className = "skip";
  skip.textContent = "Skip";
  stage.append(skip);
  const end = () => { hurry = true; wake(); };
  const key = (event) => { if (["Escape", "Enter", " "].includes(event.key)) { event.preventDefault(); end(); } };
  skip.addEventListener("click", end);
  addEventListener("keydown", key);

  async function type(words, pause) {
    for (const letter of words) {
      paper.textContent += letter;
      await nap(pause);
    }
  }
  const point = (x, y) => { hand.style.left = `${x}%`; hand.style.top = `${y}%`; };

  function check({ title, at, rows, left, lines }) {
    const node = make(`sheet check${lines ? " dark" : left ? " tiles" : ""}`, undefined, scene);
    node.style.left = `min(${at[0]}%, 100% - min(350px, 88vw))`;
    node.style.top = `${at[1]}%`;
    make("sheet-top", title, node);
    const body = make("sheet-body", undefined, node);
    make("loading", undefined, body);
    return { node, load() {
      body.replaceChildren();
      if (lines) make("lines", lines.join("\n"), body);
      for (const [name, percent, reset] of left ?? []) {
        const tile = make("tile", undefined, body);
        make("", name, tile);
        make("big", `${percent}%`, tile);
        make("", "left", tile);
        make("again", `↻ ${reset}`, tile);
      }
      for (const [name, used, reset] of rows ?? []) {
        const row = make("row", undefined, body);
        make("", name, row);
        make("much", `${used}% used`, row);
        const track = make("track", undefined, row);
        make("", undefined, track).style.width = `${used}%`;
        make("reset", reset, row);
      }
    } };
  }

  point(30, 70);
  await nap(300);
  const open = [];
  for (const [index, one] of CHECKS.entries()) {
    const pace = 0.8 - index * 0.1;
    await type(WORK[index], 52 * pace);
    await nap(260 * pace);
    thought.textContent = one.think;
    hand.classList.add("thinking");
    point(one.at[0] + 6, 96);
    await nap(780 * pace);
    const opened = check(one);
    open.push(opened.node);
    point(one.at[0] + 14, one.at[1] + 16);
    await nap(560 * pace);
    opened.load();
    desk.style.setProperty("--unrest", (index + 1) / CHECKS.length);
    await nap(820 * pace);
    hand.classList.remove("thinking");
  }
  scene.classList.add("too-much");
  await nap(700);

  // The bar arrives, and everything that was asked is already in it.
  scene.classList.remove("too-much");
  arrive();
  await nap(850);
  for (const node of open) {
    const box = node.getBoundingClientRect();
    node.style.transform = `translate(${innerWidth / 2 - box.left - box.width / 2}px, ${-box.top - box.height / 2 + 20}px) scale(.05)`;
    node.style.opacity = 0;
    await nap(130);
  }
  desk.style.setProperty("--unrest", 0);
  await nap(700);
  point(50, 3);
  await nap(600);
  if (!hurry) hold(true);
  hand.classList.add("under");
  thought.textContent = "oh. it's all here.";
  hand.classList.add("thinking");
  await nap(2000);
  hold(false);
  hand.classList.remove("thinking", "under");
  point(34, 66);
  await nap(400);
  await type(REST, 42);
  await nap(600);

  removeEventListener("keydown", key);
  if (!hurry) {
    stage.classList.add("over");
    await nap(450);
  }
  stage.remove();
}
