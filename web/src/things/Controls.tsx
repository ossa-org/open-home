import { read, typed } from "../degrees";
import { t } from "../i18n";
import { useState } from "react";
import type { Property, Schema, Shown } from "../types";
import { choicesOf, controlOf, hasParts, inputOf, labelOf, stepOf, wordsFor, type Control } from "./describe";
import { useValue } from "./useValue";

type InputProps = {
  control: Control;
  schema: Schema & { unit?: string };
  label: string;
  value: unknown;
  onChange: (value: unknown) => void;
};

/** One control, drawn from what the plugin says a value is like. */
export function Input({ control, schema, label, value, onChange }: InputProps) {
  switch (control) {
    case "switch":
      return (
        <label className="row">
          <span>{label}</span>
          <input
            type="checkbox"
            role="switch"
            className="switch"
            checked={value === true}
            onChange={(event) => onChange(event.target.checked)}
          />
        </label>
      );
    case "slider":
    case "warmth":
      return (
        <label className="row row-slider">
          <span>{label}</span>
          <output>{wordsFor(value, schema)}</output>
          <input
            type="range"
            data-track={control}
            min={schema.minimum}
            max={schema.maximum}
            step={stepOf(schema)}
            value={typeof value === "number" ? value : (schema.minimum ?? 0)}
            onChange={(event) => onChange(event.target.valueAsNumber)}
          />
        </label>
      );
    case "color":
      return <ColorInput label={label} value={value} onChange={onChange} />;
    case "choice":
      return (
        <label className="row">
          <span>{label}</span>
          <select
            value={JSON.stringify(value)}
            onChange={(event) => onChange(JSON.parse(event.target.value))}
          >
            {!choicesOf(schema)?.some((choice) => choice.value === value) && (
              <option value={JSON.stringify(value)}>–</option>
            )}
            {choicesOf(schema)?.map((choice) => (
              <option key={JSON.stringify(choice.value)} value={JSON.stringify(choice.value)}>
                {choice.title}
              </option>
            ))}
          </select>
        </label>
      );
    case "text":
    case "number":
      return (
        <TypedInput
          key={String(value)}
          label={label}
          schema={schema}
          isNumber={control === "number"}
          value={value}
          onChange={onChange}
        />
      );
    case "value":
      return (
        <div className="row">
          <span>{label}</span>
          <output>{wordsFor(value, schema)}</output>
        </div>
      );
  }
}

type TypedProps = {
  label: string;
  schema: Schema & { unit?: string };
  isNumber: boolean;
  value: unknown;
  onChange: (value: unknown) => void;
};

/** Something that is typed. It is sent when the person is done with it. */
function TypedInput({ label, schema, isNumber, value, onChange }: TypedProps) {
  const [number, unit] = typeof value === "number" ? read(value, schema.unit) : [];
  const shown = number === undefined || unit === schema.unit ? value : Math.round(number * 10) / 10;
  const [text, setText] = useState(shown === undefined || shown === null ? "" : String(shown));

  const finish = () => {
    const next = isNumber ? Number(text) : text;
    if (next !== shown && !(isNumber && (text.trim() === "" || Number.isNaN(next)))) {
      onChange(typeof next === "number" ? typed(next, schema.unit) : next);
    }
  };

  return (
    <label className="row">
      <span>{label}</span>
      <input
        type="text"
        inputMode={isNumber ? "decimal" : undefined}
        maxLength={schema.maxLength}
        value={text}
        onChange={(event) => setText(event.target.value)}
        onBlur={finish}
        onKeyDown={(event) => event.key === "Enter" && event.currentTarget.blur()}
      />
    </label>
  );
}

type ColorProps = { label: string; value: unknown; onChange: (value: unknown) => void };

function ColorInput({ label, value, onChange }: ColorProps) {
  const { hue = 0, saturation = 0 } = (value ?? {}) as { hue?: number; saturation?: number };
  return (
    <fieldset className="row row-slider" style={{ "--hue": hue } as React.CSSProperties}>
      <legend>{label}</legend>
      <input
        type="range"
        data-track="hue"
        aria-label={`${label}, ${t("Hue")}`}
        min={0}
        max={360}
        value={hue}
        onChange={(event) => onChange({ hue: event.target.valueAsNumber, saturation })}
      />
      <input
        type="range"
        data-track="saturation"
        aria-label={`${label}, ${t("Saturation")}`}
        min={0}
        max={100}
        value={saturation}
        onChange={(event) => onChange({ hue, saturation: event.target.valueAsNumber })}
      />
    </fieldset>
  );
}

type PropertyRowProps = {
  shown: Shown;
  name: string;
  property: Property;
  onProblem: (error: unknown) => void;
};

/** A property of a thing, as a control or as a value. */
export function PropertyRow({ shown, name, property, onProblem }: PropertyRowProps) {
  const [value, send] = useValue(shown, name, onProblem);
  const isAway = shown.thing.available === false;
  const control = isAway ? "value" : controlOf(property, shown.level);
  if (control === "value" && hasParts(property)) {
    return null;
  }
  return (
    <Input
      control={control}
      schema={property}
      label={labelOf(name, property.title)}
      value={value}
      onChange={(next) => void send(next)}
    />
  );
}

type FormProps = { schema: Schema; value: unknown; onChange: (value: unknown) => void };

/** A form for the input of an action: one field, or one for each part of an object. */
export function SchemaForm({ schema, value, onChange }: FormProps) {
  if (schema.type !== "object" || !schema.properties) {
    return (
      <Input
        control={inputOf(schema)}
        schema={schema}
        label={schema.title ?? t("Value")}
        value={value}
        onChange={onChange}
      />
    );
  }
  const parts = (value ?? {}) as Record<string, unknown>;
  return (
    <>
      {Object.entries(schema.properties).map(([name, part]) => (
        <Input
          key={name}
          control={inputOf(part)}
          schema={part}
          label={labelOf(name, part.title)}
          value={parts[name]}
          onChange={(next) => onChange({ ...parts, [name]: next })}
        />
      ))}
    </>
  );
}
