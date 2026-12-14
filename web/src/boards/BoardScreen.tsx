import { Check, Minus, PanelsTopLeft, Pencil, Plus } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { tellProblem } from "../Toasts";
import { wordsOf } from "../api";
import { Bar } from "../Bar";
import { Dialog } from "../Dialog";
import { useLoad } from "../hooks";
import { Logo } from "../Logo";
import { NameDialog } from "../NameDialog";
import { go, to } from "../router";
import { useThings } from "../things/store";
import { ThingSheet } from "../things/ThingSheet";
import type { AppLink, Board, Me, Widget, WidgetSize } from "../types";
import { NoticeBar } from "./NoticeBar";
import { BoardSkeleton } from "./BoardSkeleton";
import { bodyOf, chosenGridOf, GAP, gridOf, lengthOf, mostColumns, placesOf, scaleOf } from "./layout";
import { addTo, aim, aimFree, nudge, pinAll, resizeFree } from "./arrange";
import { ColumnsBar } from "./ColumnsBar";
import { ResizeGrip } from "./ResizeGrip";
import { useArrange } from "./useArrange";
import { useBoards } from "./useBoards";
import { automatic, groupsOf, HOME, move, offersOf, sizesOf, thingOf, titleOf } from "./widgets";
import { WidgetFace } from "./WidgetFace";
import { WidgetSheet } from "./WidgetSheet";
import { t } from "../i18n";
import { push, screen, tool, welcome } from "../styles";

type Change = Pick<Board, "widgets" | "columns">;

const tell = (error: unknown) => tellProblem(wordsOf(error));

type BoardScreenProps = { me: Me; id: string; startsEditing: boolean };

/** A dashboard. Every change is saved at once, so leaving the page loses nothing. */
export function BoardScreen({ me, id, startsEditing }: BoardScreenProps) {
  const { all, ready } = useThings();
  const { boards, isKept, save: keep, remove } = useBoards();
  const { value: apps } = useLoad<AppLink[]>("apps");
  const [editing, setEditing] = useState(startsEditing);
  const [moving, setMoving] = useState<Change>();
  const [sheet, setSheet] = useState<"offers" | "name" | { widget: Widget; isNew: boolean }>();
  const [open, setOpen] = useState<string>();
  const into = useRef<string>(undefined);
  const made = useRef<{ key: string; widgets: Widget[] }>(undefined);
  const grid = useRef<HTMLDivElement>(null);

  const board = boards?.find((one) => one.id === id);
  const isAutomatic = id === HOME && !isKept(HOME);
  const everything = [...all].map(([key, { thing }]) => `${key} ${thing.area ?? ""}`).join();
  if (made.current?.key !== everything) {
    made.current = { key: everything, widgets: automatic([...all.values()]) };
  }
  const still = isAutomatic ? made.current.widgets : (board?.widgets ?? []);
  const widgets = moving?.widgets ?? still;

  const isRead = ready && boards !== undefined;

  const [width, setWidth] = useState(0);
  const most = mostColumns(width);
  const kept = moving ? moving.columns : board?.columns;
  const free = kept === undefined ? undefined : chosenGridOf(width, kept);
  const isFree = free !== undefined;
  const { columns, cell } = free ?? gridOf(width);
  const canPlace = isFree || (most > 0 && kept === undefined);
  const { places, empty, tops, rows } = useMemo(() => placesOf(widgets, columns, editing, isFree), [widgets, columns, editing, isFree]);
  const slotOf = (one: string) => {
    const { x = 0, y = 0 } = places.get(one) ?? {};
    return { x: x * (cell + GAP), y: y * (cell + GAP) };
  };

  useLayoutEffect(() => {
    const element = grid.current;
    if (!element) {
      return;
    }
    const measure = () => setWidth(element.clientWidth);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const save = (next: Partial<Board>) => {
    if (board) {
      void keep({ ...board, widgets, ...next }).catch(tell);
    }
  };
  const change = (next: Change, isDone: boolean) => {
    if (isDone) {
      save(next);
    }
    setMoving(isDone ? undefined : next);
  };
  const inCells = ({ x, y }: { x: number; y: number }) => ({ x: x / (cell + GAP), y: y / (cell + GAP) });
  const { lifted, handlers } = useArrange({
    grid,
    widgets,
    slotOf,
    aimAt: (held, hand, corner) =>
      canPlace
        ? aimFree(pinAll(still, columns, board?.columns !== undefined), held, inCells(hand), inCells(corner), columns)
        : aim(widgets, held, inCells(hand), columns),
    onStep: (held, right, down) =>
      canPlace
        ? change({ widgets: nudge(pinAll(widgets, columns, isFree), held, right, down, columns), columns }, true)
        : change({ widgets: move(widgets, held, widgets.findIndex((one) => one.id === held) + right + down), columns: kept }, true),
    onChange: (next, isDone) => change({ widgets: next, columns: canPlace ? columns : kept }, isDone),
    onPick: (picked) => {
      const widget = widgets.find((one) => one.id === picked);
      if (widget) {
        setSheet({ widget, isNew: false });
      }
    },
  });

  useEffect(() => {
    if (boards && !board) {
      go("/", true);
    }
  }, [boards, board]);

  const offer = (group?: string) => {
    into.current = group;
    setSheet("offers");
  };
  const put = (widget: Widget) =>
    save({
      widgets: widgets.some((one) => one.id === widget.id)
        ? widgets.map((one) => (one.id === widget.id ? widget : one))
        : addTo(widgets, widget, into.current),
    });
  const take = (gone: string) => save({ widgets: widgets.filter((one) => one.id !== gone) });
  const resize = (id: string, size: WidgetSize, isDone: boolean) => {
    const next = isFree
      ? resizeFree(pinAll(still, columns, true), id, size, columns)
      : widgets.map((one) => (one.id === id ? { ...one, size } : one));
    change({ widgets: next, columns: kept }, isDone);
  };
  const regrid = (next: number | undefined) =>
    change({ widgets: next === undefined ? widgets.map(({ at: _, ...rest }) => rest) : pinAll(widgets, next, isFree), columns: next }, true);
  const finish = () => {
    setEditing(false);
    if (startsEditing) {
      go(id === HOME ? "/" : `/board/${id}`, true);
    }
  };
  const waiting = (apps ?? []).filter(({ view }) => view);
  const shown = open === undefined ? undefined : all.get(open);

  return (
    <div className={screen}>
      <Bar
        title={
          editing ? (
            <button type="button" className="relative max-w-full rounded-sm px-7 py-1 font-semibold hover:bg-hover" title={t("Rename")} onClick={() => setSheet("name")}>
              {board?.name}
              <Pencil size={13} className="absolute top-[calc(50%-6px)] right-2 text-soft" />
            </button>
          ) : (
            board?.name
          )
        }
        left={
          editing && (
            <button type="button" className={tool} aria-label={t("Add widget")} title={t("Add widget")} onClick={() => offer()}>
              <Plus size={20} />
            </button>
          )
        }
        right={
          isRead &&
          (editing ? (
            <button type="button" className={tool} aria-label={t("Done")} title={t("Done")} onClick={finish}>
              <Check size={20} />
            </button>
          ) : (
            <button type="button" className={tool} aria-label={t("Edit dashboard")} title={t("Edit dashboard")} onClick={() => setEditing(true)}>
              <Pencil size={17} />
            </button>
          ))
        }
      />
      {!editing && <NoticeBar me={me} />}
      <main className="grid flex-1 content-start px-[max(12px,env(safe-area-inset-left))] pt-3 pb-[calc(12px+env(safe-area-inset-bottom))] data-[empty=true]:content-center-safe data-[placing=true]:grid-rows-[1fr_auto] data-[placing=true]:content-stretch data-[placing=true]:gap-4 data-[placing=true]:pb-[calc(16px+env(safe-area-inset-bottom))] data-[placing=true]:*:[.board]:min-h-full" data-empty={isRead && widgets.length === 0} data-placing={editing && canPlace}>
        {isRead && widgets.length === 0 && (
          <div className={welcome}>
            {all.size === 0 && !editing ? <Logo size={72} /> : <PanelsTopLeft size={56} strokeWidth={1.25} />}
            {all.size === 0 && !editing && waiting.length === 0 && !me.admin && <p>{t("Nothing shared with you yet")}</p>}
            {all.size > 0 || editing ? (
              <button
                type="button"
                className={push("main")}
                onClick={() => {
                  setEditing(true);
                  offer();
                }}
              >
                {t("Add widget")}
              </button>
            ) : (
              <>
                {waiting.map(({ id: plugin, name }) => (
                  <a key={plugin} className={push("main")} {...to(`/open/${plugin}`)}>
                    {t("Set up {{name}}", { name })}
                  </a>
                ))}
                {me.admin && apps && waiting.length === 0 && (
                  <a className={push("main")} {...to("/settings/plugins")}>
                    {apps.length ? t("Add plugin") : t("Add first plugin")}
                  </a>
                )}
              </>
            )}
          </div>
        )}
        <div ref={grid} className="board relative w-full" data-editing={editing} aria-busy={!isRead} style={{ height: isRead ? Math.max(0, lengthOf(rows, cell)) : undefined }}>
          {editing && canPlace && tops.map((_, part) => (
            <div
              key={part}
              className="absolute inset-[auto_-7px_0_-6px] bg-[radial-gradient(circle_at_1px_1px,var(--text-off)_1px,transparent_1.5px)]"
              style={{
                top: bodyOf(tops, part) * (cell + GAP) - GAP / 2,
                height: part + 1 < tops.length ? (tops[part + 1] - bodyOf(tops, part)) * (cell + GAP) : undefined,
                backgroundSize: `${cell + GAP}px ${cell + GAP}px`,
              }}
            />
          ))}
          {editing && lifted !== undefined && places.has(lifted) && (
            <div
              className="absolute rounded-3xl border-[1.5px] border-dashed border-line"
              style={{
                left: slotOf(lifted).x,
                top: slotOf(lifted).y,
                width: lengthOf(places.get(lifted)?.width ?? 0, cell),
                height: lengthOf(places.get(lifted)?.height ?? 0, cell),
              }}
            />
          )}
          {width > 0 && !isRead && <BoardSkeleton width={width} />}
          {editing &&
            empty.map(({ y }) => (
              <div key={y} className="absolute rounded-3xl border-[1.5px] border-dashed border-line" style={{ left: 0, top: y * (cell + GAP) + GAP / 2, width: lengthOf(columns, cell), height: cell }} />
            ))}
          {width > 0 && isRead && widgets.map((widget) => (
            <div
              key={widget.id}
              className="widget"
              data-widget={widget.id}
              data-kind={widget.kind}
              data-size={widget.size}
              data-lifted={widget.id === lifted}
              style={{
                left: slotOf(widget.id).x,
                top: slotOf(widget.id).y,
                width: lengthOf(places.get(widget.id)?.width ?? 0, cell),
                height: lengthOf(places.get(widget.id)?.height ?? 0, cell) + (widget.kind === "heading" ? GAP / 2 : 0),
              }}
            >
              <div className="widget-face" inert={editing} style={{ zoom: widget.kind === "view" ? undefined : scaleOf(cell) }}>
                <WidgetFace widget={widget} onOpen={setOpen} onProblem={tell} />
              </div>
              {editing && (
                <>
                  <button
                    type="button"
                    className="absolute inset-0 cursor-grab touch-manipulation rounded-3xl [-webkit-touch-callout:none] in-data-[lifted=true]:cursor-grabbing"
                    aria-label={t("Set up {{name}}. The arrow keys move it", { name: titleOf(widget, all) })}
                    {...handlers(widget.id)}
                  />
                  <button
                    type="button"
                    className="absolute grid size-6 place-items-center rounded-full bg-ink text-paper after:absolute after:-inset-2 -top-1.5 -left-1.5 in-data-[kind=heading]:top-2 in-data-[kind=heading]:left-0"
                    aria-label={t("Remove {{name}}", { name: titleOf(widget, all) })}
                    onClick={() => take(widget.id)}
                  >
                    <Minus size={14} strokeWidth={3} />
                  </button>
                  {widget.kind === "heading" && (
                    <button
                      type="button"
                      className="absolute grid size-6 place-items-center rounded-full bg-ink text-paper after:absolute after:-inset-2 top-2 right-0"
                      aria-label={t("Add widget to {{name}}", { name: titleOf(widget, all) })}
                      onClick={() => offer(widget.id)}
                    >
                      <Plus size={14} strokeWidth={3} />
                    </button>
                  )}
                  {sizesOf(widget, thingOf(widget, all)).length > 1 && (
                    <ResizeGrip
                      label={t("Resize {{name}}", { name: titleOf(widget, all) })}
                      size={widget.size}
                      sizes={sizesOf(widget, thingOf(widget, all))}
                      cell={cell}
                      onChange={(size, isDone) => resize(widget.id, size, isDone)}
                    />
                  )}
                </>
              )}
            </div>
          ))}
        </div>
        {editing && most > 0 && widgets.length > 0 && <ColumnsBar columns={kept} shown={columns} most={most} onChange={regrid} />}
      </main>
      {shown && (
        <ThingSheet shown={shown} hasView={shown.thing.view !== undefined} onClose={() => setOpen(undefined)} />
      )}
      {sheet === "offers" && (
        <Dialog label={t("Add widget")} onClose={() => setSheet(undefined)}>
          <h2>{t("Add widget")}</h2>
          <div className="offers grid w-full gap-5">
            {groupsOf(offersOf(all), apps ?? []).map(([name, offers]) => (
              <section key={name} aria-label={name}>
                <h3 className="mb-2 text-center text-sm font-medium text-soft">{name}</h3>
                <ul className="grid gap-2">
                  {offers.map((offer) => (
                    <li key={offer.key}>
                      <button
                        type="button"
                        className="grid w-full justify-items-center rounded-xl bg-hover px-4 py-3 hover:bg-press"
                        onClick={() => setSheet({ widget: offer.make(), isNew: true })}
                      >
                        <strong className="font-medium">{offer.title}</strong>
                        <span className="text-sm text-soft">{offer.text}</span>
                      </button>
                    </li>
                  ))}
                </ul>
              </section>
            ))}
          </div>
          <button type="button" className={push("plain", true)} onClick={() => setSheet(undefined)}>
            {t("Cancel")}
          </button>
        </Dialog>
      )}
      {sheet === "name" && board && (
        <NameDialog
          title={t("Dashboard")}
          action={t("Save")}
          name={board.name}
          remove={
            isAutomatic
              ? undefined
              : {
                  label: id === HOME ? t("Reset dashboard") : t("Delete dashboard"),
                  onRemove: () => {
                    setSheet(undefined);
                    void remove(id).catch(tell);
                  },
                }
          }
          onDone={async (name) => {
            save({ name });
            setSheet(undefined);
          }}
          onClose={() => setSheet(undefined)}
        />
      )}
      {typeof sheet === "object" && (
        <WidgetSheet
          key={sheet.widget.id}
          widget={sheet.widget}
          isNew={sheet.isNew}
          onDone={(widget) => {
            put(widget);
            setSheet(undefined);
          }}
          onRemove={() => {
            take(sheet.widget.id);
            setSheet(undefined);
          }}
          onClose={() => setSheet(undefined)}
        />
      )}
    </div>
  );
}
