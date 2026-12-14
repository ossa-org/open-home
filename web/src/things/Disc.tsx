import { Gauge, Power, ToggleLeft } from "lucide-react";
import { useDark } from "../look";
import type { Shown } from "../types";
import { lightOf, meaning, readingOf, shortReadingOf } from "./describe";

const READING_PX = 22;
const CHARACTER_WIDTH = 0.6;
const ROOM = 0.8;
const SMALL_PX = 48;
const SMALLEST_ICON_PX = 16;

/** The size of the letters with which a reading stays inside its disc. */
const fitting = (reading: string, size: number) => Math.min(READING_PX, (size * ROOM) / (CHARACTER_WIDTH * reading.length));

type DiscProps = { shown: Shown; size: number };

/** What a thing looks like: its picture, its light, what it measures, or its first letter. */
export function Disc({ shown, size }: DiscProps) {
  const { thing, plugin } = shown;
  const { picture } = thing;
  const isDark = useDark();
  const isOff = thing.available === false;
  if (picture) {
    const at = (path: string) => `/api/plugins/${plugin}/picture${path}`;
    return (
      <picture className="data-[off=true]:opacity-45" data-off={isOff} style={{ width: size, height: size }}>
        <img className="block object-contain" src={at(isDark ? picture.dark : picture.light)} alt="" width={size} height={size} draggable={false} />
      </picture>
    );
  }
  const light = lightOf(thing);
  const reading = size < SMALL_PX ? shortReadingOf(thing) : readingOf(thing);
  const kind = thing.is?.[0];
  return (
    <span
      className="grid place-items-center rounded-full bg-hover text-soft transition-[background] duration-200 empty:shadow-[inset_0_0_0_1.5px_var(--line)] data-[lit=true]:shadow-[inset_0_0_0_1px_var(--line)] data-[off=true]:opacity-45"
      data-off={isOff}
      data-lit={light !== undefined}
      style={{ width: size, height: size, background: light }}
    >
      {kind === "light" ? null : reading ? (
        <span className="font-medium text-normal tabular-nums" style={{ fontSize: fitting(reading, size) }}>{reading}</span>
      ) : meaning(thing, "on-off") ? (
        kind === "switch" ? (
          <ToggleLeft size={size * 0.34} />
        ) : (
          <Power size={size * 0.34} />
        )
      ) : kind === "sensor" ? (
        <Gauge size={Math.max(SMALLEST_ICON_PX, size * 0.34)} />
      ) : (
        <span className="text-4xl in-[.sidebar]:text-xs font-medium">{thing.title.charAt(0).toUpperCase()}</span>
      )}
    </span>
  );
}
