// Whether the browser keeps anything for this address. Whoever blocks all cookies has one that does not: it throws as soon as a page
// asks for its storage, and nobody can be signed in there. This is the first thing that each page brings in, so that it is found out
// before anything else asks, and the page can say so (`noCookies` in `door/wrong.ts`).

export let keepsNothing = false;
for (const name of ["localStorage", "sessionStorage"] as const) {
  try {
    void window[name];
  } catch {
    keepsNothing = true;
    // Enough for what asks as it is brought in. No page goes on from there.
    Object.defineProperty(window, name, { configurable: true, value: { getItem: () => null } });
  }
}
// Firefox refuses such a page its other tabs as well.
if (keepsNothing) Object.defineProperty(window, "BroadcastChannel", { configurable: true, value: EventTarget });
