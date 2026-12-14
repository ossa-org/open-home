import type { ReactNode } from "react";
import { plate } from "../styles";

/** A titled card of rows. What can be done with them is the last row, as wide as the others. */
export function Group({ title, children }: { title?: string; children: ReactNode }) {
  return (
    <section className="grid gap-2.5 text-center">
      {title && <h2 className="px-4 text-left text-md">{title}</h2>}
      <div className={plate}>{children}</div>
    </section>
  );
}
