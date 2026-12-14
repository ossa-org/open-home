import { Check, Minus, PanelsTopLeft, Pencil, Plus } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { wordsOf } from "../api";
import { Bar } from "../Bar";
import { Dialog } from "../Dialog";
import { Logo } from "../Logo";
import { NameDialog } from "../NameDialog";
import { go, to } from "../router";
import { useThings } from "../things/store";
import { ThingSheet } from "../things/ThingSheet";
import type { Board, Me, Widget } from "../types";
import { GAP, gridOf, lengthOf, placesOf } from "./layout";
import { useArrange } from "./useArrange";
import { removeBoard, saveBoard, useBoards } from "./useBoards";
import { automatic, HOME, offersOf, titleOf } from "./widgets";
import { WidgetFace } from "./WidgetFace";
import { WidgetSheet } from "./WidgetSheet";

const PROBLEM_MS = 5000;

type BoardScreenProps = { me: Me; id: string; startsEditing: boolean };

/** A dashboard. Every change is saved at once, so leaving the page loses nothing. */
export function BoardScreen({ me, id, startsEditing }: BoardScreenProps) {
  const { all, ready, connected } = useThings();
  const { boards, isKept } = useBoards();
  const [editing, setEditing] = useState(startsEditing);
  const [moving, setMoving] = useState<Widget[]>();
  const [sheet, setSheet] = useState<"offers" | "name" | { widget: Widget; isNew: boolean }>();
  const [open, setOpen] = useState<string>();
  const [problem, setProblem] = useState<string>();
  const made = useRef<{ key: string; widgets: Widget[] }>(undefined);
  const grid = useRef<HTMLDivElement>(null);
  const timer = useRef(0);

  const tell = (error: unknown) => {
    setProblem(wordsOf(error));
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setProblem(undefined), PROBLEM_MS);
  };

  const board = boards?.find((one) => one.id === id);
  const isAutomatic = id === HOME && !isKept(HOME);
  const everything = [...all].map(([key, { thing }]) => `${key} ${thing.area ?? ""}`).join();
  if (made.current?.key !== everything) {
    made.current = { key: everything, widgets: automatic([...all.values()]) };
  }
  const widgets = moving ?? (isAutomatic ? made.current.widgets : (board?.widgets ?? []));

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
      void saveBoard({ ...board, widgets, ...next }).catch(tell);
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
            <button type="button" className="bar-name" title="Rename" onClick={() => setSheet("name")}>
              {board?.name}
              <Pencil size={13} />
            </button>
          ) : (
            board?.name
          )
        }
        left={
          editing && (
            <button type="button" className="tool" aria-label="Add widget" title="Add widget" onClick={() => setSheet("offers")}>
              <Plus size={20} />
            </button>
          )
        }
        right={
          (all.size > 0 || widgets.length > 0) &&
          (editing ? (
            <button type="button" className="tool" aria-label="Done" title="Done" onClick={finish}>
              <Check size={20} />
            </button>
          ) : (
            <button type="button" className="tool" aria-label="Edit dashboard" title="Edit dashboard" onClick={() => setEditing(true)}>
              <Pencil size={17} />
            </button>
          ))
        }
      />
      <main className="home">
        {ready && boards && widgets.length === 0 && (
          <div className="welcome">
            {all.size === 0 ? <Logo size={72} /> : <PanelsTopLeft size={56} strokeWidth={1.25} />}
            <p>{all.size > 0 ? "Empty dashboard" : me.admin ? "No plugins yet" : "Nothing shared with you yet"}</p>
            {all.size > 0 ? (
              <button
                type="button"
                className="push push-main"
                onClick={() => {
                  setEditing(true);
                  setSheet("offers");
                }}
              >
                Add widget
              </button>
            ) : (
              me.admin && (
                <a className="push push-main" {...to("/settings/plugins")}>
                  Add plugin
                </a>
              )
            )}
          </div>
        )}
        <div ref={grid} className="board" data-editing={editing} style={{ height: Math.max(0, lengthOf(rows, cell)) }}>
          {width > 0 && widgets.map((widget) => (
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
                    aria-label={`Set up ${titleOf(widget, all)}. The arrow keys move it`}
                    {...handlers(widget.id)}
                  />
                  <button
                    type="button"
                    className="widget-remove"
                    aria-label={`Remove ${titleOf(widget, all)}`}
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
      {(problem || !connected) && (
        <p className="notice" role="alert">
          {problem ?? "No connection. Retrying…"}
        </p>
      )}
      {shown && (
        <ThingSheet shown={shown} hasView={shown.thing.view !== undefined} onClose={() => setOpen(undefined)} />
      )}
      {sheet === "offers" && (
        <Dialog label="Add widget" onClose={() => setSheet(undefined)}>
          <h2>Add widget</h2>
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
            Cancel
          </button>
        </Dialog>
      )}
      {sheet === "name" && board && (
        <NameDialog
          title="Dashboard"
          action="Save"
          name={board.name}
          remove={
            isAutomatic
              ? undefined
              : {
                  label: id === HOME ? "Reset dashboard" : "Delete dashboard",
                  onRemove: () => {
                    setSheet(undefined);
                    void removeBoard(id).catch(tell);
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
