import type { ReactNode } from "react";

/** A titled card of rows. What can be done with them is the last row, as wide as the others. */
export function Group({ title, children }: { title?: string; children: ReactNode }) {
  return (
    <section className="group">
      {title && <h2>{title}</h2>}
      <div className="card">{children}</div>
    </section>
  );
}
