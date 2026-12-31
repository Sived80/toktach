/** The record of events, for who looks into a problem: who will read it is chosen before it is written. */
import { button, element } from "../dom.js";

/** `onExport` takes the reader, "developer" or "me", and gives, or promises, { place, name } or { fault }. */
export function reportDialog(document, { text, onExport, sealsReports }) {
  const { report: words, dashboard } = text;
  const dialog = element(document, "dialog", { class: "tt-about" });
  const paragraph = (line) => element(document, "p", {}, line);
  const act = (name, label, onPress, look) => button(document, { key: `report:${name}`, class: look, onPress }, label);
  const close = () => act("close", dashboard.close, () => dialog.close());

  function draw(title, parts, ...buttons) {
    dialog.setAttribute("aria-label", title);
    const last = element(document, "footer", { class: "tt-choices" }, ...buttons);
    dialog.replaceChildren(element(document, "div", { class: "tt-about-body", role: "status" }, element(document, "h2", {}, title), ...parts, last));
  }

  function choose() {
    if (!sealsReports) return draw(words.title, [paragraph(words.intro), paragraph(words.about.me)], close(), act("me", words.only, () => write("me"), "tt-main"));
    const part = (reader) => element(document, "section", {}, element(document, "h3", {}, words.readers[reader]), paragraph(words.about[reader]));
    const pick = (reader, look) => act(reader, words.readers[reader], () => write(reader), look);
    draw(words.title, [paragraph(words.intro), part("developer"), part("me")], close(), pick("me"), pick("developer", "tt-main"));
  }

  async function write(reader) {
    let made;
    try {
      made = await onExport(reader);
    } catch {
      made = null;
    }
    if (!dialog.open) return;
    const place = words.places[made?.place];
    const end = close();
    if (place) draw(place, [made.name, words.after[reader]].map(paragraph), end);
    else draw(words.failed, [paragraph(words.faults[made?.fault] ?? words.faults.write)], end, act("again", words.again, choose, "tt-main"));
    end.focus();
  }

  function open() {
    choose();
    dialog.showModal();
  }
  return { dialog, open };
}
