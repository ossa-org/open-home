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
import type { AppLink, Board, Me, Widget } from "../types";
import { NoticeBar } from "./NoticeBar";
import { BoardSkeleton } from "./BoardSkeleton";
import { GAP, gridOf, lengthOf, placesOf } from "./layout";
import { useArrange } from "./useArrange";
import { useBoards } from "./useBoards";
import { automatic, HOME, offersOf, titleOf } from "./widgets";
import { WidgetFace } from "./WidgetFace";
import { WidgetSheet } from "./WidgetSheet";
import { t } from "../i18n";

const tell = (error: unknown) => tellProblem(wordsOf(error));

type BoardScreenProps = { me: Me; id: string; startsEditing: boolean };

/** A dashboard. Every change is saved at once, so leaving the page loses nothing. */
export function BoardScreen({ me, id, startsEditing }: BoardScreenProps) {
  const { all, ready } = useThings();
  const { boards, isKept, save: keep, remove } = useBoards();
  const { value: apps } = useLoad<AppLink[]>("apps");
  const [editing, setEditing] = useState(startsEditing);
  const [moving, setMoving] = useState<Widget[]>();
  const [sheet, setSheet] = useState<"offers" | "name" | { widget: Widget; isNew: boolean }>();
  const [open, setOpen] = useState<string>();
  const made = useRef<{ key: string; widgets: Widget[] }>(undefined);
  const grid = useRef<HTMLDivElement>(null);

  const board = boards?.find((one) => one.id === id);
  const isAutomatic = id === HOME && !isKept(HOME);
  const everything = [...all].map(([key, { thing }]) => `${key} ${thing.area ?? ""}`).join();
  if (made.current?.key !== everything) {
    made.current = { key: everything, widgets: automatic([...all.values()]) };
  }
  const widgets = moving ?? (isAutomatic ? made.current.widgets : (board?.widgets ?? []));

  const isRead = ready && boards !== undefined;

  const [width, setWidth] = useState(0);
  const { columns, cell } = gridOf(width);
  const { places, rows } = useMemo(() => placesOf(widgets, columns), [widgets, columns]);
  const edge = (width - lengthOf(columns, cell)) / 2;
  const slotOf = (one: string) => {
    const { x = 0, y = 0 } = places.get(one) ?? {};
    return { x: edge + x * (cell + GAP), y: y * (cell + GAP) };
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
  const { lifted, handlers } = useArrange({
    grid,
    widgets,
    slotOf,
    onChange: (next, isDone) => {
      if (isDone && next !== board?.widgets) {
        save({ widgets: next });
      }
      setMoving(isDone ? undefined : next);
    },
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

  const put = (widget: Widget) =>
    save({
      widgets: widgets.some((one) => one.id === widget.id)
        ? widgets.map((one) => (one.id === widget.id ? widget : one))
        : [...widgets, widget],
    });
  const take = (gone: string) => save({ widgets: widgets.filter((one) => one.id !== gone) });
  const finish = () => {
    setEditing(false);
    if (startsEditing) {
      go(id === HOME ? "/" : `/board/${id}`, true);
    }
  };
  const shown = open === undefined ? undefined : all.get(open);

  return (
    <div className="screen">
      <Bar
        title={
          editing ? (
            <button type="button" className="bar-name" title={t("Rename")} onClick={() => setSheet("name")}>
              {board?.name}
              <Pencil size={13} />
            </button>
          ) : (
            board?.name
          )
        }
        left={
          editing && (
            <button type="button" className="tool" aria-label={t("Add widget")} title={t("Add widget")} onClick={() => setSheet("offers")}>
              <Plus size={20} />
            </button>
          )
        }
        right={
          (all.size > 0 || widgets.length > 0) &&
          (editing ? (
            <button type="button" className="tool" aria-label={t("Done")} title={t("Done")} onClick={finish}>
              <Check size={20} />
            </button>
          ) : (
            <button type="button" className="tool" aria-label={t("Edit dashboard")} title={t("Edit dashboard")} onClick={() => setEditing(true)}>
              <Pencil size={17} />
            </button>
          ))
        }
      />
      {!editing && <NoticeBar me={me} />}
      <main className="home">
        {isRead && widgets.length === 0 && (
          <div className="welcome">
            {all.size === 0 ? <Logo size={72} /> : <PanelsTopLeft size={56} strokeWidth={1.25} />}
            {all.size === 0 && !me.admin && <p>{t("Nothing shared with you yet")}</p>}
            {all.size > 0 ? (
              <button
                type="button"
                className="push push-main"
                onClick={() => {
                  setEditing(true);
                  setSheet("offers");
                }}
              >
                {t("Add widget")}
              </button>
            ) : (
              me.admin && (
                <a className="push push-main" {...to("/settings/plugins")}>
                  {apps?.length ? t("Add plugin") : t("Add first plugin")}
                </a>
              )
            )}
          </div>
        )}
        <div ref={grid} className="board" data-editing={editing} aria-busy={!isRead} style={{ height: isRead ? Math.max(0, lengthOf(rows, cell)) : undefined }}>
          {width > 0 && !isRead && <BoardSkeleton width={width} />}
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
              <div className="widget-face" inert={editing}>
                <WidgetFace widget={widget} onOpen={setOpen} onProblem={tell} />
              </div>
              {editing && (
                <>
                  <button
                    type="button"
                    className="widget-grip"
                    aria-label={t("Set up {{name}}. The arrow keys move it", { name: titleOf(widget, all) })}
                    {...handlers(widget.id)}
                  />
                  <button
                    type="button"
                    className="widget-remove"
                    aria-label={t("Remove {{name}}", { name: titleOf(widget, all) })}
                    onClick={() => take(widget.id)}
                  >
                    <Minus size={14} strokeWidth={3} />
                  </button>
                </>
              )}
            </div>
          ))}
        </div>
      </main>
      {shown && (
        <ThingSheet shown={shown} hasView={shown.thing.view !== undefined} onClose={() => setOpen(undefined)} />
      )}
      {sheet === "offers" && (
        <Dialog label={t("Add widget")} onClose={() => setSheet(undefined)}>
          <h2>{t("Add widget")}</h2>
          <ul className="offers">
            {offersOf(all).map((offer) => (
              <li key={offer.key}>
                <button type="button" onClick={() => setSheet({ widget: offer.make(), isNew: true })}>
                  <strong>{offer.title}</strong>
                  <span>{offer.text}</span>
                </button>
              </li>
            ))}
          </ul>
          <button type="button" className="push push-wide" onClick={() => setSheet(undefined)}>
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
