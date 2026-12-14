import { createContext, useContext, useEffect, useState, useSyncExternalStore } from "react";

const KEY = "sidebar";
const PHONE = window.matchMedia("(width < 768px)");

export type SidebarState = {
  isPhone: boolean;
  isOpen: boolean;
  toggle: () => void;
  close: () => void;
};

const Context = createContext<SidebarState>({
  isPhone: false,
  isOpen: false,
  toggle: () => undefined,
  close: () => undefined,
});

export const SidebarProvider = Context.Provider;
export const useSidebar = () => useContext(Context);

/**
 * Whether the sidebar is open. On a desktop it is either wide or a row of icons, and this is kept.
 * On a phone it lies over the page, so it starts closed each time. Ctrl or Cmd with B toggles it.
 */
export function useSidebarState(): SidebarState {
  const isPhone = useSyncExternalStore(
    (listener) => {
      PHONE.addEventListener("change", listener);
      return () => PHONE.removeEventListener("change", listener);
    },
    () => PHONE.matches,
  );
  const [isWide, setWide] = useState(() => localStorage.getItem(KEY) !== "collapsed");
  const [isOver, setOver] = useState(false);

  const toggle = () => {
    if (isPhone) {
      setOver((open) => !open);
    } else {
      localStorage.setItem(KEY, isWide ? "collapsed" : "expanded");
      setWide(!isWide);
    }
  };

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "b" && (event.metaKey || event.ctrlKey)) {
        event.preventDefault();
        toggle();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  return { isPhone, isOpen: isPhone ? isOver : isWide, toggle, close: () => setOver(false) };
}
