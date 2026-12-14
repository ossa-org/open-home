import { ChevronLeft, CircleUserRound, PanelLeft } from "lucide-react";
import type { ReactNode } from "react";
import { to } from "./router";
import { useSidebar } from "./sidebar";
import { t } from "./i18n";
import { tool } from "./styles";

type BarProps = { title: ReactNode; left?: ReactNode; right?: ReactNode; back?: string };

/**
 * The top of every screen: one button on each side and the name in the middle. Without others they
 * are the sidebar's button and the person's own page.
 */
export function Bar({ title, left, right, back }: BarProps) {
  const { isOpen, toggle } = useSidebar();
  return (
    <header className="sticky top-0 z-2 grid h-[calc(56px+env(safe-area-inset-top))] flex-none grid-cols-[1fr_auto_1fr] items-center gap-3 border-b border-line bg-side px-(--edge) pt-[env(safe-area-inset-top)]">
      <div className="flex min-h-10 items-center">
        {left ||
          (back ? (
            <a className={tool} aria-label={t("Back")} title={t("Back")} {...to(back)}>
              <ChevronLeft size={20} />
            </a>
          ) : (
            <button
              type="button"
              className={tool}
              aria-label={t("Toggle sidebar")}
              aria-expanded={isOpen}
              title={t("Toggle sidebar")}
              onClick={toggle}
            >
              <PanelLeft size={18} />
            </button>
          ))}
      </div>
      <h1 className="truncate">{title}</h1>
      <div className="flex min-h-10 items-center justify-end">
        {right || (
          <a className={tool} aria-label={t("Your account")} title={t("Your account")} {...to("/settings/account")}>
            <CircleUserRound size={19} />
          </a>
        )}
      </div>
    </header>
  );
}
