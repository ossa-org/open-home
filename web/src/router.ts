import { useSyncExternalStore, type MouseEvent } from "react";

const listeners = new Set<() => void>();

const tell = () => listeners.forEach((listener) => listener());

window.addEventListener("popstate", tell);

export function go(path: string, replace = false) {
  if (path !== window.location.pathname) {
    window.history[replace ? "replaceState" : "pushState"](null, "", path);
  }
  window.scrollTo(0, 0);
  tell();
}

/** The parts of the address, decoded. */
export function useRoute(): string[] {
  const path = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => window.location.pathname,
  );
  return path.split("/").filter(Boolean).map(decodeURIComponent);
}

/** Properties of a link that changes the page without loading it again. */
export function to(path: string) {
  return {
    href: path,
    onClick: (event: MouseEvent) => {
      if (event.button === 0 && !event.metaKey && !event.ctrlKey && !event.shiftKey) {
        event.preventDefault();
        go(path);
      }
    },
  };
}
