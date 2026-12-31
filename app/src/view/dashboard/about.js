/** Who made what: the version, the license, the components of others and what happens to the data. */
import { APP_NAME, logo } from "../brand.js";
import { button, element } from "../dom.js";
import { tool } from "../icons.js";

const paragraph = (document, words) => element(document, "p", {}, words);

function part(document, title, ...children) {
  return element(document, "section", {}, element(document, "h3", {}, title), ...children);
}

function component(document, { name, version, license }) {
  return element(document, "li", {}, element(document, "span", { class: "tt-name" }, `${name} ${version}`), element(document, "span", { class: "tt-quiet" }, license));
}

/** A text that only the host can open. The button says when it could not. */
function reader(document, words, which, onRead) {
  const read = button(document, { key: `read:${which}`, onPress: press }, words.read[which]);
  async function press() {
    try {
      await onRead(which);
      read.replaceChildren(words.read[which]);
    } catch {
      read.replaceChildren(words.notOpened);
    }
  }
  return read;
}

function terms(document, words, { copyright, license, onRead }) {
  const lines = license ? (words.terms[license] ?? [license]) : [words.noLicense];
  const readers = license && onRead ? [element(document, "div", { class: "tt-reads", role: "status" }, ...Object.keys(words.read).map((which) => reader(document, words, which, onRead)))] : [];
  return part(document, words.license, ...[copyright, ...lines].filter(Boolean).map((line) => paragraph(document, line)), ...readers);
}

/**
 * `about` comes from the host: { version, copyright, license, components: [{ name, version, license }] }, the license by its short name.
 * @returns follow takes what is known of a newer version: only an app that looks for one says so
 */
export function aboutDialog(document, { text, version, copyright, license, components = [], onRead }) {
  const words = text.about;
  const dialog = element(document, "dialog", { class: "tt-about", "aria-label": words.title });
  const close = tool(document, { name: "close", key: "about:close", label: text.dashboard.close, onPress: () => dialog.close() });
  const privacy = Object.fromEntries(Object.entries(words.privacyLines).map(([name, line]) => [name, paragraph(document, line)]));
  const follow = (status) => (privacy.updates.hidden = !status);
  follow(null);
  dialog.append(
    element(
      document,
      "div",
      { class: "tt-about-body tt-credits" },
      element(document, "header", {}, logo(document), element(document, "strong", {}, APP_NAME), element(document, "span", { class: "tt-quiet" }, version ? words.version(version) : ""), close),
      terms(document, words, { copyright, license, onRead }),
      part(document, words.independent, paragraph(document, words.independentLine)),
      part(document, words.privacy, ...Object.values(privacy)),
      ...(components.length > 0 ? [part(document, `${words.components} · ${components.length}`, element(document, "ul", { tabindex: 0, "aria-label": words.components }, ...components.map((one) => component(document, one))))] : []),
    ),
  );
  // The body fills the dialog, so a press on the dialog itself is a press beside it.
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog) dialog.close();
  });
  return { dialog, follow };
}
