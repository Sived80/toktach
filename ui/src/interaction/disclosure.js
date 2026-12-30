/**
 * Which item is open, if any. It follows the pointer and the keyboard focus, ignores items that are
 * only crossed, gives the pointer time to come back, and can be dismissed without moving either.
 */
export function createDisclosure({ timers, onChange, switchDelay = 80, closeDelay = 250 }) {
  let open = null;
  let hovered = false;
  let focused = false;
  let held = false;
  let waiting = null;

  function cancel() {
    if (waiting !== null) timers.clear(waiting);
    waiting = null;
  }

  function show(id) {
    cancel();
    if (id === open) return;
    open = id;
    onChange(id);
  }

  function showAfter(delay, id) {
    cancel();
    if (id === open) return;
    waiting = timers.set(() => show(id), delay);
  }

  const closeIfLeft = () => {
    if (!hovered && !focused && !held) showAfter(closeDelay, null);
  };

  return {
    /** The pointer is over the widget, panel included. */
    pointerEnter() {
      hovered = true;
      cancel();
    },
    pointerLeave() {
      hovered = false;
      closeIfLeft();
    },
    itemEnter: (id) => showAfter(switchDelay, id),
    itemLeave: cancel,
    /** `id` is given when the focus is on an item, not inside the panel. */
    focusIn(id = open) {
      focused = true;
      show(id);
    },
    focusOut() {
      focused = false;
      closeIfLeft();
    },
    /** While held, leaving closes nothing. */
    hold(on) {
      held = on;
    },
    show,
    dismiss: () => show(null),
    destroy: cancel,
  };
}
