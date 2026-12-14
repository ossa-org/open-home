import type { Widget } from "../types";
import { GAP, gridOf, lengthOf, placesOf } from "./layout";

const WAITING: Widget[] = (["small", "small", "small", "small", "wide"] as const).map((size, at) => ({
  id: String(at),
  kind: "card",
  size,
  config: {},
}));

/** Tiles where widgets are about to be. */
export function BoardSkeleton({ width }: { width: number }) {
  const { columns, cell } = gridOf(width);
  const { places, rows } = placesOf(WAITING, columns);
  const edge = (width - lengthOf(columns, cell)) / 2;
  return (
    <div style={{ height: lengthOf(rows, cell) }}>
      {[...places].map(([id, place]) => (
        <div
          key={id}
          className="widget skeleton"
          aria-hidden="true"
          style={{
            left: edge + place.x * (cell + GAP),
            top: place.y * (cell + GAP),
            width: lengthOf(place.width, cell),
            height: lengthOf(place.height, cell),
          }}
        >
          <div className="face" />
        </div>
      ))}
    </div>
  );
}
