import { House, Pause, Play, Square } from "lucide-react";
import { useState } from "react";
import { wordsOf } from "../api";
import { Dialog } from "../Dialog";
import { useWork } from "../hooks";
import { go } from "../router";
import type { ActionSpec, Shown } from "../types";
import { PropertyRow, SchemaForm } from "./Controls";
import { actionsOf, rowsOf, startOf, statusOf } from "./describe";
import { Disc } from "./Disc";
import { call } from "./store";
import type { ActionMeaning } from "./words";
import { t } from "../i18n";
import { control, controls, ending, plate, problemText, push } from "../styles";

export const ICONS = { start: Play, pause: Pause, stop: Square, home: House };

/** The way these buttons sit next to each other, with the main one in the middle. */
const ORDER: (ActionMeaning | undefined)[] = ["stop", "pause", "start", "home"];

/** The actions that have an icon, in the order of a row of buttons. */
export function inOrder(actions: [string, ActionSpec][]) {
  const place = ([, action]: [string, ActionSpec]) => ORDER.indexOf(action.means);
  return actions
    .filter((entry) => place(entry) >= 0)
    .sort((left, right) => place(left) - place(right));
}

type SheetProps = { shown: Shown; hasView: boolean; onClose: () => void };

/** Everything about one thing, drawn from its own description. */
export function ThingSheet({ shown, hasView, onClose }: SheetProps) {
  const { thing, plugin } = shown;
  const [problem, setProblem] = useState<string>();
  const [form, setForm] = useState<[string, ActionSpec]>();
  const status = statusOf(thing);
  const actions = actionsOf(shown);
  const withIcon = inOrder(actions);
  const main = withIcon.find(([, { means }]) => means === "start") ?? withIcon.find(([, { means }]) => means === "pause");
  const plain = actions.filter((entry) => !withIcon.includes(entry));
  const onProblem = (error: unknown) => setProblem(wordsOf(error));

  const ask = async (name: string, action: ActionSpec) => {
    if (action.input) {
      setForm([name, action]);
      return;
    }
    setProblem(undefined);
    await call(shown, name).catch(onProblem);
  };

  if (form) {
    return <ActionForm shown={shown} name={form[0]} action={form[1]} onClose={() => setForm(undefined)} />;
  }
  return (
    <Dialog label={thing.title} onClose={onClose}>
      <Disc shown={shown} size={148} />
      <h2>{thing.title}</h2>
      {status.text && (
        <span className="status" data-tone={status.tone}>
          {status.text}
        </span>
      )}
      {withIcon.length > 0 && (
        <div className={controls}>
          {withIcon.map(([name, action]) => {
            const Icon = ICONS[action.means as keyof typeof ICONS];
            return (
              <button
                key={name}
                type="button"
                className={control(name === main?.[0] ? "main" : "plain")}
                aria-label={action.title}
                title={action.title}
                disabled={action.ready === false || thing.available === false}
                onClick={() => void ask(name, action)}
              >
                <Icon size={20} fill={action.means === "home" ? "none" : "currentColor"} />
              </button>
            );
          })}
        </div>
      )}
      <p className={problemText} role="alert">
        {problem}
      </p>
      <div className={plate}>
        {rowsOf(thing).map(([name, property]) => (
          <PropertyRow key={name} shown={shown} name={name} property={property} onProblem={onProblem} />
        ))}
      </div>
      {plain.length > 0 && (
        <div className="grid w-full gap-2">
          {plain.map(([name, action]) => (
            <button
              key={name}
              type="button"
              className={push()}
              disabled={action.ready === false || thing.available === false}
              onClick={() => void ask(name, action)}
            >
              {action.title}
            </button>
          ))}
        </div>
      )}
      <div className={ending}>
        <button type="button" className={push()} onClick={onClose}>
          {t("Close")}
        </button>
        {hasView && (
          <button
            type="button"
            className={push("main")}
            onClick={() => go(`/open/${plugin}/${encodeURIComponent(thing.id)}`)}
          >
            {t("Open")}
          </button>
        )}
      </div>
    </Dialog>
  );
}

type ActionFormProps = { shown: Shown; name: string; action: ActionSpec; onClose: () => void };

function ActionForm({ shown, name, action, onClose }: ActionFormProps) {
  const schema = action.input ?? {};
  const [value, setValue] = useState(() => startOf(schema));
  const { busy, problem, run } = useWork();

  const send = async () => {
    if (await run(() => call(shown, name, value ?? (schema.type === "object" ? {} : null)))) {
      onClose();
    }
  };

  return (
    <Dialog label={action.title} onClose={onClose}>
      <h2>{action.title}</h2>
      <div className={plate}>
        <SchemaForm schema={schema} value={value} onChange={setValue} />
      </div>
      <p className={problemText} role="alert">
        {problem}
      </p>
      <div className={ending}>
        <button type="button" className={push()} onClick={onClose}>
          {t("Cancel")}
        </button>
        <button type="button" className={push("main")} disabled={busy} onClick={() => void send()}>
          {action.title}
        </button>
      </div>
    </Dialog>
  );
}
