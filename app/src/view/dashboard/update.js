/**
 * A newer version of the app: a sign beside the present one, a line in the settings and a dialog
 * that says what happens before anything does. The host does the work and says how far it is.
 */
import { button, element } from "../dom.js";

const MEGABYTE = 1024 * 1024;
const OFFERED = new Set(["available", "downloading", "installing", "failed"]);

const isOffered = (status) => OFFERED.has(status?.state) && Boolean(status.version);
const paragraph = (document, words) => element(document, "p", {}, words);

function part(document, title, ...children) {
  return element(document, "section", {}, element(document, "h3", {}, title), ...children);
}

/** The present version; it becomes a button with a dot while there is a newer one. */
export function versionSign(document, version, { text, onOpen }) {
  const plain = element(document, "sup", { class: "tt-quiet" }, version);
  const sign = button(document, { key: "update:sign", class: "tt-newer", onPress: onOpen }, version);
  const place = element(document, "span", { class: "tt-version" }, plain);
  function follow(status) {
    const offered = isOffered(status);
    if (offered) {
      const label = text.update.offered(status.version);
      sign.setAttribute("aria-label", label);
      sign.setAttribute("title", label);
    }
    place.replaceChildren(offered ? sign : plain);
  }
  return { place, follow };
}

/** What is known, and the only thing to do about it. */
export function updateLine(document, status, { text, onUpdate, onOpen }) {
  const words = text.update;
  const offered = isOffered(status);
  const label = offered ? words.offered(status.version) : words.states[status.state];
  const [key, name, press] = offered ? ["update:open", words.yes, onOpen] : ["update:check", words.check, () => onUpdate("check")];
  const action = status.state === "checking" ? [] : [button(document, { key, class: "tt-link", onPress: press }, name)];
  return element(document, "div", { class: "tt-switch", role: "status" }, element(document, "span", { class: "tt-quiet" }, label), ...action);
}

function progress(document, { got, total }, { update }) {
  const [done, all] = [got, total ?? 0].map((bytes) => Math.round(bytes / MEGABYTE));
  const bar = element(document, "progress", { class: "tt-progress", "aria-label": update.loading, ...(total ? { value: got, max: total } : {}) });
  return [bar, paragraph(document, total ? update.amount(done, all) : update.amountOnly(done))];
}

/** `follow` draws it again while it is open; `open` shows it. */
export function updateDialog(document, { text, onUpdate }) {
  const words = text.update;
  const dialog = element(document, "dialog", { class: "tt-about" });
  let status = null;
  const close = () => dialog.close();
  const stop = () => {
    onUpdate("cancel");
    close();
  };
  const install = () => onUpdate("install");
  const press = (key, label, onPress, look) => button(document, { key: `update:${key}`, class: look, onPress }, label);

  const pages = {
    available: () => ({
      title: words.title(status.version),
      parts: [...(status.notes?.length > 0 ? [part(document, words.newsTitle, element(document, "ul", { class: "tt-news" }, ...status.notes.map((line) => element(document, "li", {}, line))))] : []), part(document, words.stepsTitle, paragraph(document, words.steps))],
      choices: [press("later", words.later, close), press("install", words.yes, install, "tt-main")],
    }),
    downloading: () => ({ title: words.loading, parts: progress(document, status, text), choices: [press("cancel", words.cancel, stop)] }),
    installing: () => ({ title: words.installing, parts: [paragraph(document, words.closing)], choices: [] }),
    failed: () => ({
      title: words.failed,
      parts: [paragraph(document, words.faults[status.fault] ?? words.faults.network), paragraph(document, words.recorded)],
      choices: [press("close", text.dashboard.close, close), press("install", words.again, install, "tt-main")],
    }),
  };

  function draw() {
    const { title, parts, choices } = pages[status.state]();
    dialog.setAttribute("aria-label", title);
    dialog.replaceChildren(element(document, "div", { class: "tt-about-body" }, element(document, "h2", {}, title), ...parts, element(document, "footer", { class: "tt-choices" }, ...choices)));
  }

  function follow(next) {
    status = next;
    if (!dialog.open) return;
    if (isOffered(status)) draw();
    else if (status?.state !== "checking") close();
  }

  function open() {
    if (!isOffered(status)) return;
    draw();
    dialog.showModal();
  }

  // Escape is the way out of a download too, but not of an installation that has begun.
  dialog.addEventListener("cancel", (event) => {
    if (status?.state === "installing") event.preventDefault();
    if (status?.state === "downloading") onUpdate("cancel");
  });
  return { dialog, open, follow };
}
