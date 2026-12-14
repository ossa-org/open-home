import { useQueryClient } from "@tanstack/react-query";
import { LayoutDashboard, Plus, Settings } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { wordsOf } from "./api";
import { useBoards } from "./boards/useBoards";
import { HOME, newId } from "./boards/widgets";
import { useLoad } from "./hooks";
import { Logo } from "./Logo";
import { PluginIcon } from "./PluginIcon";
import { PluginWords } from "./PluginWords";
import { NameDialog } from "./NameDialog";
import { go, to } from "./router";
import { SkeletonLinks } from "./Skeleton";
import { SidebarProvider, useSidebarState } from "./sidebar";
import { statusOf } from "./things/describe";
import { Disc } from "./things/Disc";
import { useThings } from "./things/store";
import type { AppLink, Me, Plugin } from "./types";
import { t } from "./i18n";

const THINGS_LISTED = 8;
const UPDATES_MS = 10 * 60 * 1000;

type ShellProps = { me: Me; route: string[]; children: ReactNode };

/** The sidebar with everything there is to open, beside the page that is open. */
export function Shell({ me, route, children }: ShellProps) {
  const sidebar = useSidebarState();
  const { isPhone, isOpen, toggle, close } = sidebar;
  const { connected } = useThings();
  const queries = useQueryClient();
  const { value: apps } = useLoad<AppLink[]>("apps");
  const sheet = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    if (isPhone && isOpen) {
      sheet.current?.showModal();
    }
    return () => sheet.current?.close();
  }, [isPhone, isOpen]);

  useEffect(() => {
    if (connected) {
      void queries.invalidateQueries();
    }
  }, [connected, queries]);

  return (
    <SidebarProvider value={sidebar}>
      <div className="flex min-h-dvh" data-sidebar={isPhone ? "over" : isOpen ? "expanded" : "collapsed"}>
        {isPhone ? (
          isOpen && (
            <dialog
              ref={sheet}
              className="sidebar-sheet"
              aria-label={t("Sidebar")}
              onCancel={(event) => {
                event.preventDefault();
                close();
              }}
              onPointerDown={(event) => event.target === event.currentTarget && close()}
            >
              <Sidebar me={me} route={route} isIcons={false} onGo={close} />
            </dialog>
          )
        ) : (
          <>
            <Sidebar me={me} route={route} isIcons={!isOpen} onGo={close} />
            <button
              type="button"
              className="sidebar-rail"
              tabIndex={-1}
              aria-hidden="true"
              title={t("Toggle sidebar")}
              onClick={toggle}
            />
          </>
        )}
        {children}
        {apps?.filter(({ view }) => view).map(({ id }) => <PluginWords key={id} plugin={id} />)}
      </div>
    </SidebarProvider>
  );
}

type SidebarProps = { me: Me; route: string[]; isIcons: boolean; onGo: () => void };

function Sidebar({ me, route, isIcons, onGo }: SidebarProps) {
  const { all } = useThings();
  const { boards, save } = useBoards();
  const plugins = [...new Set([...all.values()].map((shown) => shown.plugin))].sort().join();
  const { value: apps, problem: noApps } = useLoad<AppLink[]>("apps");
  const { value: installed } = useLoad<Plugin[]>(me.admin ? "plugins" : null, UPDATES_MS);
  const queries = useQueryClient();
  const [naming, setNaming] = useState(false);
  const [problem, setProblem] = useState<string>();
  const [section = "board", item = HOME, part] = route;

  useEffect(() => {
    void queries.invalidateQueries({ queryKey: ["portal", "apps"] });
  }, [plugins, route[0], queries]);

  const create = async (name: string) => {
    const id = newId();
    try {
      await save({ id, name, widgets: [] });
      setNaming(false);
      onGo();
      go(`/board/${id}/edit`);
    } catch (error) {
      setProblem(wordsOf(error));
    }
  };

  return (
    <aside className="sidebar" aria-label={t("Sidebar")}>
      <div className="sidebar-head">
        <SidebarLink path="/" name="Open Home" isIcons={isIcons} onGo={onGo} icon={<Logo size={22} />} />
      </div>
      <nav className="sidebar-body">
        <section>
          <h2>{t("Dashboards")}</h2>
          <button
            type="button"
            className="sidebar-add"
            aria-label={t("New dashboard")}
            title={t("New dashboard")}
            onClick={() => setNaming(true)}
          >
            <Plus size={16} />
          </button>
          {!boards && <SkeletonLinks count={1} />}
          {boards?.map((board) => (
            <SidebarLink
              key={board.id}
              path={board.id === HOME ? "/" : `/board/${board.id}`}
              name={board.name}
              isIcons={isIcons}
              isCurrent={section === "board" && item === board.id}
              onGo={onGo}
              icon={<LayoutDashboard size={18} />}
            />
          ))}
        </section>
        {!apps && !noApps && (
          <section>
            <SkeletonLinks count={2} />
          </section>
        )}
        {apps
          ?.filter((app) => app.view)
          .map((app) => {
            const things = [...all.values()].filter((shown) => shown.plugin === app.id && shown.thing.view);
            const isHere = section === "open" && item === app.id;
            return (
              <section key={app.id}>
                <h2>{app.name}</h2>
                {things.length === 0 || things.length > THINGS_LISTED ? (
                  <SidebarLink
                    path={`/open/${app.id}`}
                    name={app.name}
                    isIcons={isIcons}
                    isCurrent={isHere}
                    onGo={onGo}
                    icon={<PluginIcon plugin={app.id} />}
                  />
                ) : (
                  things.map((shown, at) => (
                    <SidebarLink
                      key={shown.thing.id}
                      path={`/open/${app.id}/${encodeURIComponent(shown.thing.id)}`}
                      name={shown.thing.title}
                      isIcons={isIcons}
                      isCurrent={isHere && (part === undefined ? at === 0 : part === shown.thing.id)}
                      onGo={onGo}
                      icon={<Disc shown={shown} size={26} />}
                      tone={statusOf(shown.thing).tone}
                    />
                  ))
                )}
              </section>
            );
          })}
      </nav>
      <div className="sidebar-foot">
        <SidebarLink
          path="/settings"
          name={t("Settings")}
          isIcons={isIcons}
          isCurrent={section === "settings"}
          onGo={onGo}
          icon={<Settings size={18} />}
          tone={installed?.some((plugin) => plugin.update) ? "active" : undefined}
        />
      </div>
      {naming && (
        <NameDialog
          title={t("New dashboard")}
          action={t("Create")}
          problem={problem}
          onDone={create}
          onClose={() => setNaming(false)}
        />
      )}
    </aside>
  );
}

type SidebarLinkProps = {
  path: string;
  name: string;
  icon: ReactNode;
  isIcons: boolean;
  isCurrent?: boolean;
  tone?: string;
  onGo: () => void;
};

/** Beside a row of icons the name is a tip. It lies over the page, so the sidebar cannot cut it. */
function SidebarLink({ path, name, icon, isIcons, isCurrent, tone, onGo }: SidebarLinkProps) {
  const [tip, setTip] = useState<number>();
  const link = to(path);
  const show = (target: HTMLElement) => {
    const { top, height } = target.getBoundingClientRect();
    setTip(top + height / 2);
  };

  return (
    <a
      {...link}
      className="sidebar-link"
      aria-current={isCurrent ? "page" : undefined}
      aria-label={name}
      onClick={(event) => {
        link.onClick(event);
        onGo();
      }}
      onPointerEnter={(event) => show(event.currentTarget)}
      onPointerLeave={() => setTip(undefined)}
      onFocus={(event) => show(event.currentTarget)}
      onBlur={() => setTip(undefined)}
    >
      <span className="sidebar-icon">{icon}</span>
      <span className="sidebar-name">{name}</span>
      {tone && <span className="status sidebar-tone" data-tone={tone} />}
      {isIcons && tip !== undefined && (
        <span className="pointer-events-none fixed left-15 z-10 -translate-y-1/2 rounded-sm bg-ink px-2.5 py-1.25 text-xs font-normal text-paper" role="tooltip" style={{ top: tip }}>
          {name}
        </span>
      )}
    </a>
  );
}
