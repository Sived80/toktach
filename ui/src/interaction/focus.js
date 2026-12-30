/** Redraws without losing the keyboard's place: the control with the same key gets the focus back. */

function findKey(node, key) {
  if (node.getAttribute("data-key") === key) return node;
  for (const child of node.children) {
    const found = findKey(child, key);
    if (found) return found;
  }
  return null;
}

/** Returns false when the focus was inside and its place no longer exists. */
export function redrawKeepingFocus(document, box, redraw) {
  const active = document.activeElement;
  const key = active && box.contains(active) ? active.getAttribute("data-key") : null;
  redraw();
  if (key === null) return true;
  const target = findKey(box, key);
  target?.focus({ preventScroll: true });
  return target !== null;
}
