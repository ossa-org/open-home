import { Check, LoaderCircle } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Confirm } from "../Dialog";
import { PluginFrame } from "../PluginFrame";
import { go } from "../router";
import { Input } from "../things/Controls";
import { actionsOf, controlOf, labelOf, rowsOf, statusOf, wordsFor } from "../things/describe";
import { Disc } from "../things/Disc";
import { call, keyOf, useThings, write } from "../things/store";
import { ICONS as ACTION_ICONS, inOrder } from "../things/ThingSheet";
import { useValue } from "../things/useValue";
import type { Shown, Widget } from "../types";
import { useView } from "../useView";
import { ICONS, iconFor } from "./icons";
import {
  doableOf,
  obstacleOf,
  pathOf,
  propertyOf,
  specOf,
  switchOf,
  thingOf,
  titleOf,
  type ButtonConfig,
  type CardConfig,
  type Step,
  type ValueConfig,
  type ViewConfig,
} from "./widgets";
import { heard, t } from "../i18n";
import { control } from "../styles";

const DONE_MS = 1400;
const DISCS = { mini: 44, small: 78, wide: 112, large: 132 };

export type FaceProps = {
  widget: Widget;
  onOpen: (key: string) => void;
  onProblem: (error: unknown) => void;
};

/** What is on a widget. It only draws and acts, its place on the board is somebody else's. */
export function WidgetFace(props: FaceProps) {
  const { all, ready } = useThings();
  const { widget } = props;
  const shown = thingOf(widget, all);
  if (widget.kind === "heading") {
    return <h2 className="face-heading">{titleOf(widget, all)}</h2>;
  }
  if (widget.kind === "button") {
    return <ButtonFace {...props} />;
  }
  if (!shown || (widget.kind === "view" && !specOf(widget, shown))) {
    return (
      <div className="face face-gone">
        <span>{ready ? t("Unavailable") : ""}</span>
      </div>
    );
  }
  switch (widget.kind) {
    case "card":
      return <CardFace {...props} shown={shown} />;
    case "value":
      return <ValueFace {...props} shown={shown} />;
    case "view":
      return <ViewFace {...props} shown={shown} />;
    default:
      return <div className="face face-gone">{t("Update Open Home to see this")}</div>;
  }
}

type ThingFaceProps = FaceProps & { shown: Shown };

/** A thing. Its picture does what was chosen for a tap, and its name opens everything about it. */
function CardFace({ widget, shown, onOpen, onProblem }: ThingFaceProps) {
  const { thing } = shown;
  const { tap = "auto", actions: wanted } = widget.config as CardConfig;
  const power = switchOf(shown);
  const [on, send] = useValue(shown, power?.name ?? "", onProblem);
  const isAway = thing.available === false;
  const now = power ? { ...shown, thing: { ...thing, values: { ...thing.values, [power.name]: on } } } : shown;
  const status = statusOf(now.thing);
  const open = () => onOpen(keyOf(shown.plugin, thing.id));
  const isSwitch = tap === "auto" && power !== undefined && !isAway;
  const press = () => {
    if (isSwitch) {
      void send(on !== true);
    } else if (tap === "view" && thing.view) {
      go(`/open/${shown.plugin}/${encodeURIComponent(thing.id)}`);
    } else if (thing.actions?.[tap]) {
      void call(shown, tap).catch(onProblem);
    } else {
      open();
    }
  };
  const isRoomy = widget.size === "wide" || widget.size === "large";
  const buttons = isRoomy
    ? inOrder(actionsOf(shown)).filter(([name, { input }]) => !input && (wanted?.includes(name) ?? true))
    : [];
  const main = buttons.find(([, { means }]) => means === "start" || means === "pause")?.[0];
  const sliders =
    widget.size === "large" || (widget.size === "wide" && buttons.length === 0)
      ? rowsOf(thing)
          .filter(([, property]) => controlOf(property, shown.level) === "slider" || controlOf(property, shown.level) === "warmth")
          .slice(0, widget.size === "large" ? 2 : 1)
      : [];

  return (
    <div className="face face-card" data-lit={power !== undefined && on === true && !isAway} data-away={isAway}>
      <button
        type="button"
        className="face-press"
        role={isSwitch ? "switch" : undefined}
        aria-checked={isSwitch ? on === true : undefined}
        aria-label={thing.title}
        onClick={press}
      >
        <Disc shown={now} size={DISCS[widget.size]} />
      </button>
      <div className="face-side">
        <button type="button" className="face-text" onClick={open}>
          <strong>{(widget.config as CardConfig).title || thing.title}</strong>
          {status.text && (
            <span className="status" data-tone={status.tone}>
              <span>{status.text}</span>
            </span>
          )}
        </button>
        {buttons.length > 0 && (
          <div className="face-controls">
            {buttons.map(([name, action]) => {
              const Icon = ACTION_ICONS[action.means as keyof typeof ACTION_ICONS];
              return (
                <button
                  key={name}
                  type="button"
                  className={control(name === main ? "main" : "plain", "small")}
                  aria-label={action.title}
                  title={action.title}
                  disabled={action.ready === false || isAway}
                  onClick={() => void call(shown, name).catch(onProblem)}
                >
                  <Icon size={18} fill={action.means === "home" ? "none" : "currentColor"} />
                </button>
              );
            })}
          </div>
        )}
        {sliders.map(([name]) => (
          <BareValue key={name} shown={shown} name={name} onProblem={onProblem} />
        ))}
      </div>
    </div>
  );
}

type BareProps = { shown: Shown; name: string; onProblem: (error: unknown) => void };

function BareValue({ shown, name, onProblem }: BareProps) {
  const property = shown.thing.properties?.[name] ?? {};
  const [value, send] = useValue(shown, name, onProblem);
  return (
    <Input
      control={shown.thing.available === false ? "value" : controlOf(property, shown.level)}
      schema={property}
      label={labelOf(name, property.title)}
      value={value}
      onChange={(next) => void send(next)}
    />
  );
}

/** One property, large enough to read from across the room. */
function ValueFace({ widget, shown, onOpen, onProblem }: ThingFaceProps) {
  const { all } = useThings();
  const config = widget.config as ValueConfig;
  const [name, property] = propertyOf(shown, config.property) ?? ["", {}];
  const [value, send] = useValue(shown, name, onProblem);
  const isAway = shown.thing.available === false;
  const control = config.locked || isAway ? "value" : controlOf(property, shown.level);
  const title = titleOf(widget, all);
  const open = () => onOpen(keyOf(shown.plugin, shown.thing.id));

  if (control === "switch") {
    return (
      <button
        type="button"
        className="face face-value"
        role="switch"
        aria-checked={value === true}
        aria-label={`${shown.thing.title}, ${title}`}
        data-lit={value === true}
        onClick={() => void send(value !== true)}
      >
        <b>{value ? t("On") : t("Off")}</b>
        <span>{config.title || shown.thing.title}</span>
      </button>
    );
  }
  const isPlain = control === "value" || widget.size === "mini";
  return (
    <div className="face face-value" data-away={isAway}>
      <button type="button" className="face-text" onClick={open}>
        <b>{wordsFor(value, property)}</b>
        <span>{title}</span>
      </button>
      {!isPlain && (
        <div className="face-control">
          <Input control={control} schema={property} label={title} value={value} onChange={(next) => void send(next)} />
        </div>
      )}
    </div>
  );
}

const perform = (step: Step, shown: Shown) =>
  step.action === undefined
    ? write(shown, step.property ?? "", step.input)
    : call(shown, step.action, step.input ?? null);

/** Does its steps one after the other, and stops at the first that fails. */
function ButtonFace({ widget, onProblem }: FaceProps) {
  const { all } = useThings();
  const { icon, confirm, steps = [] } = widget.config as ButtonConfig;
  const [state, setState] = useState<"rest" | "asking" | "busy" | "done">("rest");
  const timer = useRef(0);
  const title = titleOf(widget, all);
  const obstacle = obstacleOf(steps, all);
  const first = steps.at(0);
  const thing = first && all.get(keyOf(first.plugin, first.thing));
  const means = first && (first.action ? thing?.thing.actions?.[first.action]?.means : thing?.thing.properties?.[first.property ?? ""]?.means);
  const Icon = ICONS[icon ?? iconFor(means)] ?? ICONS.zap;
  const isAlone = new Set(steps.map((step) => keyOf(step.plugin, step.thing))).size === 1;

  useEffect(() => () => window.clearTimeout(timer.current), []);

  const run = async () => {
    setState("busy");
    try {
      for (const step of steps) {
        const shown = all.get(keyOf(step.plugin, step.thing));
        if (shown && doableOf(step, all)) {
          await perform(step, shown);
        }
      }
      setState("done");
      timer.current = window.setTimeout(() => setState("rest"), DONE_MS);
    } catch (error) {
      setState("rest");
      onProblem(error);
    }
  };

  return (
    <>
      <button
        type="button"
        className="face face-button"
        aria-busy={state === "busy"}
        disabled={obstacle !== undefined || state === "busy"}
        onClick={() => (confirm ? setState("asking") : void run())}
      >
        <span className="face-icon" data-state={state}>
          {state === "busy" ? <LoaderCircle size={20} /> : state === "done" ? <Check size={20} /> : <Icon size={20} />}
        </span>
        <span className="face-text">
          <strong>{title}</strong>
          <span>{obstacle ?? (isAlone ? thing?.thing.title : t("{{count}} actions", { count: steps.length }))}</span>
        </span>
      </button>
      {state === "asking" && (
        <Confirm
          title={title}
          text={t("Start now?")}
          action={t("Start")}
          onConfirm={() => void run()}
          onClose={() => setState("rest")}
        />
      )}
    </>
  );
}

/** A small page of a plugin. A tap opens the whole one, unless the page takes it. */
function ViewFace({ widget, shown, onOpen }: ThingFaceProps) {
  const { view, settings } = widget.config as ViewConfig;
  const spec = specOf(widget, shown);
  const { address } = useView(shown.plugin);
  const { thing } = shown;
  if (!spec) {
    return null;
  }
  const open = () =>
    thing.view ? go(`/open/${shown.plugin}/${encodeURIComponent(thing.id)}`) : onOpen(keyOf(shown.plugin, thing.id));
  return (
    <div className="face face-view" data-away={thing.available === false}>
      {address && (
        <PluginFrame
          key={view}
          title={`${thing.title}, ${heard(spec.title)}`}
          src={address + pathOf(spec.view, settings, widget.size)}
          sandbox="allow-scripts"
          tabIndex={spec.interactive ? 0 : -1}
          data-interactive={spec.interactive === true}
          onOpen={open}
        />
      )}
      {!spec.interactive && (
        <button
          type="button"
          className="face-cover"
          aria-label={`${thing.title}, ${heard(spec.title)}`}
          onClick={open}
        />
      )}
    </div>
  );
}
