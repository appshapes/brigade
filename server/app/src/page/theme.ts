// Dark or light: as the system has it, until somebody says otherwise in this browser.

import { useSyncExternalStore } from "react";

export type Theme = "auto" | "light" | "dark";
const ORDER: Theme[] = ["auto", "light", "dark"];
const KEY = "brigade-theme";
const listeners = new Set<() => void>();
let theme: Theme = ORDER.find((one) => one === localStorage.getItem(KEY)) ?? "auto";

function show(): void {
  if (theme === "auto") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
}
show();

export function useTheme(): { theme: Theme; set(theme: Theme): void; next(): void } {
  const now = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => theme,
  );
  const set = (chosen: Theme) => {
    theme = chosen;
    localStorage.setItem(KEY, theme);
    show();
    for (const listener of listeners) listener();
  };
  return { theme: now, set, next: () => set(ORDER[(ORDER.indexOf(theme) + 1) % ORDER.length]!) };
}
