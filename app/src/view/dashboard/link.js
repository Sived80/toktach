/**
 * Where the limits of an AI come from, when the user can choose. Claude is asked now and then,
 * tells them by itself once linked, or is left alone; who has only its app sees what the app keeps. For the others the link is the last resort:
 * it is offered beside the problem it solves. Any of them is taken back from the settings.
 */
import { button, element } from "../dom.js";

function part(document, title, ...lines) {
  return element(document, "section", {}, element(document, "h3", {}, title), ...lines.map((line) => element(document, "p", {}, line)));
}

const isChoice = ({ link }) => link.way === "choice";
const isApp = ({ link }) => link.way === "app";

/** Only while something is wrong; null when there is nothing to do. */
export function linkAction(document, row, { text, onLinkOpen }) {
  if (!row.link || !row.problem) return null;
  const offer = isChoice(row) ? text.ways.open : { off: text.link.connect(row.brand), waiting: text.link.waiting(row.brand) }[row.link.state];
  const words = row.link.state === "failed" ? text.link.failed : offer;
  return words ? button(document, { key: `link:${row.id}`, class: "tt-do", onPress: () => onLinkOpen(row) }, words) : null;
}

/** One line for each AI that is asked by choice or linked; nothing at all for who has none. */
export function linkLines(document, rows, { text, onLinkOpen }) {
  const chosen = rows.filter(({ link }) => link && link.state !== "off");
  if (chosen.length === 0) return [];
  const line = (row) => {
    const source = { choice: text.ways.asked, app: text.ways.fromApp }[row.link.way];
    const [name, change] = source ? [source(row.brand), text.ways.change] : [row.brand, text.link.disconnect];
    const label = row.link.state === "failed" ? text.link.failed : change;
    return element(
      document,
      "div",
      { class: "tt-switch" },
      element(document, "span", { class: "tt-quiet" }, name),
      button(document, { key: `linked:${row.id}`, class: "tt-link", onPress: () => onLinkOpen(row) }, label),
    );
  };
  return [element(document, "h3", {}, text.link.group), ...chosen.map(line)];
}

/** Says what would change on the computer before anything does. `open` takes a row with a link. */
export function linkDialog(document, { text, onLink, byHand }) {
  const { link: words, ways } = text;
  const dialog = element(document, "dialog", { class: "tt-about" });
  const close = ["close", text.dashboard.close, null];
  const connect = (label) => ["connect", label, "connect", "tt-main"];

  /** The link, made by the button or written by hand: one thing with two ways to do it. */
  function linking(gain) {
    if (!byHand) return part(document, ways.linkTitle, gain);
    const both = part(document, ways.linkTitle, gain, ways.either);
    both.append(element(document, "code", { class: "tt-code" }, byHand));
    return both;
  }

  /** The title, what the dialog says and its buttons: a key, a label, the wish and a look. */
  function choose({ brand, link }) {
    const asks = link.state !== "off";
    const buttons = asks ? [close, ["stop", ways.stop, "stop"]] : [["later", ways.later, null], ["ask", ways.askYes, "ask"]];
    return [ways.title(brand), [element(document, "p", {}, asks ? ways.now : ways.intro), part(document, ways.askTitle, ways.ask), linking(ways.link)], [...buttons, connect(ways.linkYes)]];
  }

  const fromApp = ({ brand }) => [ways.title(brand), [part(document, words.nowTitle, ways.app(brand)), linking(ways.gain)], [close, connect(ways.linkYes)]];

  const offer = ({ brand }) => [words.connect(brand), [part(document, words.gainTitle, words.gain), part(document, words.changeTitle, words.change, words.private)], [["later", words.later, "later"], connect(words.yes)]];

  function undo({ brand, link: { state, way } }) {
    const now = state === "waiting" ? words.restart : words.now[way];
    return [words.linked(brand), [part(document, words.nowTitle, now), part(document, words.undoTitle, words.undo[way])], [close, ["disconnect", words.disconnect, "disconnect"]]];
  }

  function contentOf(row) {
    if (isChoice(row)) return choose(row);
    if (isApp(row)) return fromApp(row);
    const isOffered = row.link.way === "setting" && ["off", "failed"].includes(row.link.state);
    return isOffered ? offer(row) : undo(row);
  }

  function open(row) {
    const [title, parts, buttons] = contentOf(row);
    const act = (wish) => () => {
      dialog.close();
      if (wish) onLink(row.id, wish);
    };
    const choices = buttons.map(([name, label, wish, look]) => button(document, { key: `link:${name}`, class: look, onPress: act(wish) }, label));
    dialog.setAttribute("aria-label", title);
    dialog.replaceChildren(element(document, "div", { class: "tt-about-body" }, element(document, "h2", {}, title), ...parts, element(document, "footer", { class: "tt-choices" }, ...choices)));
    dialog.showModal();
  }
  return { dialog, open };
}
