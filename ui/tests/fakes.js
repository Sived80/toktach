/** Just enough of a document and of a timer to run the widget without a browser. */

class FakeNode extends EventTarget {
  focusVisible = true;
  constructor(tag, owner) {
    super();
    this.owner = owner;
    this.tag = tag;
    this.attributes = {};
    this.nodes = [];
    this.hidden = false;
    this.style = { values: {}, setProperty: (name, value) => (this.style.values[name] = value) };
  }
  setAttribute(name, value) {
    this.attributes[name] = String(value);
  }
  getAttribute(name) {
    return this.attributes[name] ?? null;
  }
  append(...nodes) {
    this.nodes.push(...nodes);
  }
  contains(node) {
    return node === this || this.children.some((child) => child.contains(node));
  }
  /** Only the one selector the widget asks about. */
  matches(selector) {
    if (selector !== ":focus-visible") throw new Error(`not supported: ${selector}`);
    return this.focusVisible;
  }
  /** Only the other one: the open dropdown around this node. */
  closest(selector) {
    if (selector !== "select:open") throw new Error(`not supported: ${selector}`);
    const { openDropdown } = this.owner;
    return openDropdown?.contains(this) ? openDropdown : null;
  }
  focus() {
    this.owner.activeElement = this;
  }
  showModal() {
    this.open = true;
  }
  close() {
    this.open = false;
  }
  press() {
    this.dispatchEvent(new Event("click"));
  }
  replaceChildren(...nodes) {
    if (this !== this.owner.activeElement && this.contains(this.owner.activeElement)) this.owner.activeElement = null;
    this.nodes = nodes;
  }
  remove() {
    this.removed = true;
  }
  /** Elements only, like the real one. */
  get children() {
    return this.nodes.filter((node) => typeof node !== "string");
  }
  get text() {
    return this.nodes.map((child) => (typeof child === "string" ? child : child.text)).join("");
  }
  all(test) {
    return [...this.children.filter(test), ...this.children.flatMap((node) => node.all(test))];
  }
  byClass(name) {
    return this.all((node) => (node.attributes.class ?? "").split(" ").includes(name));
  }
}

export class FakeDocument extends EventTarget {
  hidden = false;
  activeElement = null;
  openDropdown = null;
  createElement(tag) {
    return new FakeNode(tag, this);
  }
  createElementNS(_namespace, tag) {
    return new FakeNode(tag, this);
  }
}

export class FakeTimers {
  now = 0;
  #next = 1;
  #waiting = new Map();
  set = (run, delay) => {
    this.#waiting.set(this.#next, { run, at: this.now + delay });
    return this.#next++;
  };
  clear = (id) => this.#waiting.delete(id);
  get waiting() {
    return this.#waiting.size;
  }
  advance(milliseconds) {
    const end = this.now + milliseconds;
    for (;;) {
      const due = [...this.#waiting].filter(([, timer]) => timer.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      this.#waiting.delete(due[0]);
      this.now = due[1].at;
      due[1].run();
    }
    this.now = end;
  }
}
