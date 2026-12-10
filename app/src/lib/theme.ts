import { useSyncExternalStore } from "react";

export type Theme = "dark" | "light";
const STORAGE_KEY = "markpad-theme";

const listeners = new Set<() => void>();

export function getTheme(): Theme {
  const saved = localStorage.getItem(STORAGE_KEY);
  if (saved === "light" || saved === "dark") return saved;
  return window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

function applyTheme(theme: Theme) {
  document.documentElement.dataset.theme = theme;
}

export function setTheme(theme: Theme) {
  localStorage.setItem(STORAGE_KEY, theme);
  applyTheme(theme);
  listeners.forEach((fn) => fn());
}

export function toggleTheme() {
  setTheme(getTheme() === "dark" ? "light" : "dark");
}

export function onThemeChange(fn: () => void): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

/** React hook — re-renders the component on theme change. */
export function useTheme(): Theme {
  return useSyncExternalStore(
    (cb) => onThemeChange(cb),
    () => getTheme(),
  );
}

// apply before first render to avoid a flash of the wrong theme
applyTheme(getTheme());
