import { Gauge, Power, ToggleLeft } from "lucide-react";
import { useDark } from "../look";
import type { Shown } from "../types";
import { lightOf, meaning, readingOf } from "./describe";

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
      <picture className="disc-picture" data-off={isOff} style={{ width: size, height: size }}>
        <img src={at(isDark ? picture.dark : picture.light)} alt="" width={size} height={size} draggable={false} />
      </picture>
    );
  }
  const light = lightOf(thing);
  const reading = readingOf(thing);
  const kind = thing.is?.[0];
  return (
    <span
      className="disc"
      data-off={isOff}
      data-lit={light !== undefined}
      style={{ width: size, height: size, background: light }}
    >
      {kind === "light" ? null : reading ? (
        <span className="disc-reading">{reading}</span>
      ) : meaning(thing, "on-off") ? (
        kind === "switch" ? (
          <ToggleLeft size={size * 0.34} />
        ) : (
          <Power size={size * 0.34} />
        )
      ) : kind === "sensor" ? (
        <Gauge size={size * 0.34} />
      ) : (
        <span className="disc-letter">{thing.title.charAt(0).toUpperCase()}</span>
      )}
    </span>
  );
}
