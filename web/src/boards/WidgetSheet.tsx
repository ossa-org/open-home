import { useState, type CSSProperties } from "react";
import { Dialog } from "../Dialog";
import { Input, SchemaForm } from "../things/Controls";
import { actionsOf, inputOf, labelOf, rowsOf } from "../things/describe";
import { keyOf, useThings } from "../things/store";
import { inOrder } from "../things/ThingSheet";
import type { Shown, Widget, WidgetSize } from "../types";
import { ICONS } from "./icons";
import { SPANS } from "./layout";
import { WidgetFace } from "./WidgetFace";
import {
  doableOf,
  doablesOf,
  keyOfStep,
  propertyOf,
  refOf,
  sizesOf,
  specOf,
  stepFor,
  switchOf,
  thingOf,
  titleOf,
  type ButtonConfig,
  type CardConfig,
  type Step,
  type ValueConfig,
  type ViewConfig,
} from "./widgets";
import { t, word } from "../i18n";
import { ending, plate, plates, push, stepRemove, tabs } from "../styles";

const SIZE_NAMES: Record<WidgetSize, string> = { mini: word("Mini"), small: word("Small"), wide: word("Wide"), large: word("Large") };
const ORDER: WidgetSize[] = ["mini", "small", "wide", "large"];

type WidgetSheetProps = {
  widget: Widget;
  isNew: boolean;
  onDone: (widget: Widget) => void;
  onRemove: () => void;
  onClose: () => void;
};

/** Everything that can be chosen for a widget, with the widget itself on top as it will look. */
export function WidgetSheet({ widget, isNew, onDone, onRemove, onClose }: WidgetSheetProps) {
  const { all } = useThings();
  const [draft, setDraft] = useState(widget);
  const shown = thingOf(draft, all);
  const sizes = sizesOf(draft, shown);
  const set = (config: object) => setDraft({ ...draft, config: { ...draft.config, ...config } });
  const { title = "" } = draft.config as { title?: string };
  const plain = titleOf({ ...draft, config: { ...draft.config, title: undefined } }, all);

  const setThing = (next: Shown) =>
    setDraft({
      ...draft,
      thing: refOf(next),
      config: draft.kind === "view" ? draft.config : { title: draft.config.title },
    });

  return (
    <Dialog label={plain} onClose={onClose}>
      <div className="preview -mx-3 grid w-[calc(100%+24px)] justify-center" inert>
        <div
          className="widget"
          data-kind={draft.kind}
          data-size={draft.size}
          style={{ "--w": SPANS[draft.size][0], "--h": draft.kind === "heading" ? 0.5 : SPANS[draft.size][1] } as CSSProperties}
        >
          <div className="widget-face">
            <WidgetFace widget={draft} onOpen={() => undefined} onProblem={() => undefined} />
          </div>
        </div>
      </div>
      {sizes.length > 1 && (
        <div className={`${tabs} w-full`} role="group" aria-label={t("Size")}>
          {ORDER.filter((size) => sizes.includes(size)).map((size) => (
            <button key={size} type="button" aria-pressed={size === draft.size} onClick={() => setDraft({ ...draft, size })}>
              {t(SIZE_NAMES[size])}
            </button>
          ))}
        </div>
      )}
      <div className={plate}>
        {draft.kind !== "view" && (
          <label className="row">
            <span>{t("Title")}</span>
            <input
              type="text"
              maxLength={40}
              placeholder={plain}
              value={title}
              onChange={(event) => set({ title: event.target.value || undefined })}
            />
          </label>
        )}
        {draft.thing && (
          <ThingChoice
            label={t("Component")}
            current={draft.thing && keyOf(draft.thing.plugin, draft.thing.thing)}
            fits={(one) =>
              draft.kind === "view"
                ? one.thing.widgets?.[(draft.config as ViewConfig).view] !== undefined
                : draft.kind !== "value" || propertyOf(one) !== undefined
            }
            onChange={setThing}
          />
        )}
        {draft.kind === "card" && shown && <CardFields config={draft.config} size={draft.size} shown={shown} onSet={set} />}
        {draft.kind === "value" && shown && <ValueFields config={draft.config} shown={shown} onSet={set} />}
        {draft.kind === "view" && <ViewFields widget={draft} shown={shown} onSet={set} />}
      </div>
      {draft.kind === "button" && <ButtonFields config={draft.config as ButtonConfig} onSet={set} />}
      <div className={`${ending} sticky bottom-0 z-1 -mb-6 bg-paper pt-3 pb-6`}>
        <button type="button" className={isNew ? push() : push("remove")} onClick={isNew ? onClose : onRemove}>
          {isNew ? t("Cancel") : t("Remove")}
        </button>
        <button type="button" className={push("main")} onClick={() => onDone(draft)}>
          {isNew ? t("Add") : t("Done")}
        </button>
      </div>
    </Dialog>
  );
}

type ThingChoiceProps = {
  label: string;
  current: string;
  fits: (shown: Shown) => boolean;
  onChange: (shown: Shown) => void;
};

function ThingChoice({ label, current, fits, onChange }: ThingChoiceProps) {
  const { all } = useThings();
  return (
    <label className="row">
      <span>{label}</span>
      <select
        value={current}
        onChange={(event) => {
          const next = all.get(event.target.value);
          if (next) {
            onChange(next);
          }
        }}
      >
        {!all.has(current) && <option value={current}>{t("Unavailable")}</option>}
        {[...all]
          .filter(([key, shown]) => key === current || fits(shown))
          .map(([key, { thing }]) => (
            <option key={key} value={key}>
              {thing.area && thing.area !== thing.title ? `${thing.title}, ${thing.area}` : thing.title}
            </option>
          ))}
      </select>
    </label>
  );
}

type FieldsProps = { config: Record<string, unknown>; shown: Shown; onSet: (config: object) => void };

function CardFields({ config, size, shown, onSet }: FieldsProps & { size: WidgetSize }) {
  const { tap = "auto", actions: wanted } = config as CardConfig;
  const simple = actionsOf(shown).filter(([, { input }]) => !input);
  const buttons = inOrder(simple);
  const isRoomy = size === "wide" || size === "large";
  const isOn = (name: string) => wanted?.includes(name) ?? true;
  return (
    <>
      <label className="row">
        <span>{t("Tap")}</span>
        <select value={tap} onChange={(event) => onSet({ tap: event.target.value })}>
          <option value="auto">{switchOf(shown) ? t("Turn on or off") : t("Open details")}</option>
          {switchOf(shown) && <option value="open">{t("Open details")}</option>}
          {shown.thing.view && <option value="view">{t("Open page")}</option>}
          {simple.map(([name, { title }]) => (
            <option key={name} value={name}>
              {title}
            </option>
          ))}
        </select>
      </label>
      {isRoomy &&
        buttons.map(([name, { title }]) => (
          <Input
            key={name}
            control="switch"
            schema={{}}
            label={t("Button: {{name}}", { name: title })}
            value={isOn(name)}
            onChange={(on) =>
              onSet({
                actions: buttons.map(([one]) => one).filter((one) => (one === name ? on : isOn(one))),
              })
            }
          />
        ))}
    </>
  );
}

function ValueFields({ config, shown, onSet }: FieldsProps) {
  const { property, locked = false } = config as ValueConfig;
  const found = propertyOf(shown, property);
  return (
    <>
      <label className="row">
        <span>{t("What to show")}</span>
        <select value={found?.[0] ?? ""} onChange={(event) => onSet({ property: event.target.value })}>
          {!found && <option value="">–</option>}
          {rowsOf(shown.thing)
            .filter(([, { secret }]) => !secret)
            .map(([name, { title }]) => (
              <option key={name} value={name}>
                {labelOf(name, title)}
              </option>
            ))}
        </select>
      </label>
      {found?.[1].writable && (
        <Input
          control="switch"
          schema={{}}
          label={t("Editable")}
          value={!locked}
          onChange={(open) => onSet({ locked: !open })}
        />
      )}
    </>
  );
}

function ViewFields({ widget, shown, onSet }: { widget: Widget; shown?: Shown; onSet: (config: object) => void }) {
  const { config } = specOf(widget, shown) ?? {};
  const { settings } = widget.config as ViewConfig;
  return config && <SchemaForm schema={config} value={settings} onChange={(next) => onSet({ settings: next })} />;
}

function ButtonFields({ config, onSet }: { config: ButtonConfig; onSet: (config: object) => void }) {
  const { all } = useThings();
  const { steps = [], icon, confirm = false } = config;
  const able = [...all.values()].filter((shown) => doablesOf(shown).length > 0);
  const put = (at: number, step: Step) => onSet({ steps: steps.map((one, place) => (place === at ? step : one)) });

  return (
    <>
      <ol className={`${plates} *:*:rounded-none *:*:bg-transparent`}>
        {steps.map((step, at) => (
          <li key={at}>
            <StepFields step={step} onChange={(next) => put(at, next)} />
            {steps.length > 1 && (
              <button
                type="button"
                className={stepRemove}
                onClick={() => onSet({ steps: steps.filter((_, place) => place !== at) })}
              >
                {t("Remove")}
              </button>
            )}
          </li>
        ))}
      </ol>
      {able.length > 0 && (
        <button
          type="button"
          className={push("plain", true)}
          onClick={() => onSet({ steps: [...steps, stepFor(able[0], doablesOf(able[0])[0])] })}
        >
          {t("Add action")}
        </button>
      )}
      <div className="grid w-full grid-cols-[repeat(7,40px)] justify-between gap-y-1" role="group" aria-label={t("Icon")}>
        {Object.entries(ICONS).map(([name, Icon]) => (
          <button
            key={name}
            type="button"
            className="grid h-10 place-items-center rounded-lg text-soft hover:bg-hover aria-pressed:bg-accent aria-pressed:text-paper"
            aria-label={name}
            aria-pressed={icon === name}
            onClick={() => onSet({ icon: icon === name ? undefined : name })}
          >
            <Icon size={18} />
          </button>
        ))}
      </div>
      <div className={plate}>
        <Input
          control="switch"
          schema={{}}
          label={t("Confirm first")}
          value={confirm}
          onChange={(next) => onSet({ confirm: next })}
        />
      </div>
    </>
  );
}

function StepFields({ step, onChange }: { step: Step; onChange: (step: Step) => void }) {
  const { all } = useThings();
  const key = keyOf(step.plugin, step.thing);
  const shown = all.get(key);
  const doables = shown ? doablesOf(shown) : [];
  const doable = doableOf(step, all);
  const { schema } = doable ?? {};
  return (
    <div className={plate}>
      <ThingChoice
        label={t("Component")}
        current={key}
        fits={(one) => doablesOf(one).length > 0}
        onChange={(next) => onChange(stepFor(next, doablesOf(next)[0]))}
      />
      <label className="row">
        <span>{t("Action")}</span>
        <select
          value={keyOfStep(step)}
          onChange={(event) => {
            const next = doables.find((one) => one.key === event.target.value);
            if (shown && next) {
              onChange(stepFor(shown, next));
            }
          }}
        >
          {!doable && <option value={keyOfStep(step)}>{labelOf(step.action ?? step.property ?? "")}, {t("Unavailable")}</option>}
          {doables.map((one) => (
            <option key={one.key} value={one.key}>
              {one.title}
            </option>
          ))}
        </select>
      </label>
      {schema &&
        (step.property === undefined ? (
          <SchemaForm schema={schema} value={step.input} onChange={(input) => onChange({ ...step, input })} />
        ) : (
          <Input
            control={inputOf(schema, shown?.thing.properties?.[step.property]?.means)}
            schema={schema}
            label={schema.type === "boolean" ? t("Turn on") : t("Value")}
            value={step.input}
            onChange={(input) => onChange({ ...step, input })}
          />
        ))}
    </div>
  );
}
