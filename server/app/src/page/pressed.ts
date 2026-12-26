// Whether a click came from a key. Its `detail` is 0 then, but for a link in Firefox, where Enter reads as a pointer.

let wasKey = false;
addEventListener("keydown", () => (wasKey = true), { capture: true });
addEventListener("pointerdown", () => (wasKey = false), { capture: true });

export const isByKey = ({ detail }: { detail: number }): boolean => detail === 0 || wasKey;
