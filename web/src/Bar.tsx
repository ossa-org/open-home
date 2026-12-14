import { ChevronLeft, CircleUserRound, PanelLeft } from "lucide-react";
import type { ReactNode } from "react";
import { to } from "./router";
import { useSidebar } from "./sidebar";

type BarProps = { title: ReactNode; left?: ReactNode; right?: ReactNode; back?: string };

/**
 * The top of every screen: one button on each side and the name in the middle. Without others they
 * are the sidebar's button and the person's own page.
 */
export function Bar({ title, left, right, back }: BarProps) {
  const { isOpen, toggle } = useSidebar();
  return (
    <header className="bar">
      <div className="bar-side">
        {left ||
          (back ? (
            <a className="tool" aria-label="Back" title="Back" {...to(back)}>
              <ChevronLeft size={20} />
            </a>
          ) : (
            <button
              type="button"
              className="tool"
              aria-label="Toggle sidebar"
              aria-expanded={isOpen}
              title="Toggle sidebar"
              onClick={toggle}
            >
              <PanelLeft size={18} />
            </button>
          ))}
      </div>
      <h1>{title}</h1>
      <div className="bar-side">
        {right || (
          <a className="tool" aria-label="Your account" title="Your account" {...to("/settings/account")}>
            <CircleUserRound size={19} />
          </a>
        )}
      </div>
    </header>
  );
}
