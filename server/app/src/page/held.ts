// A key that is held down is one press. What it opened, or what stands behind what it closed, has the focus before it is let go,
// and is not what somebody pressed.

const TYPED = "textarea, input:not([type=checkbox], [type=radio]), [contenteditable]";

/** Where the key that is down went down. An input method may have been the first to have it, and it has another name then. */
let pressed: EventTarget | null = null;

addEventListener(
  "keydown",
  (event) => {
    if (!event.repeat) return void (pressed = event.target);
    const at = event.target as Element;
    // The letter that opened a box is not the first one in it. One that goes from card to card goes on.
    const isLetter = event.key.length === 1 && event.key !== " " && !event.ctrlKey && !event.metaKey;
    if (isLetter ? at === pressed || !at.matches(TYPED) : event.key !== "Enter" && event.key !== " ") return;
    // Where somebody writes, a key that is held goes on writing; and Space goes on down a page, from a link too.
    const goesOn = !isLetter && at === pressed && (event.key === " " ? at.matches(TYPED) || !at.matches("button, input, summary, [role=button]") : at.matches("textarea, [contenteditable]"));
    if (goesOn) return;
    event.preventDefault();
    event.stopImmediatePropagation();
  },
  { capture: true },
);
