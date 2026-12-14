import { useEffect, useState } from "react";

const SHOWN_MS = 5000;

/** Says how something went, over the page, and goes away by itself. */
export function Toast({ text, isProblem = false }: { text?: string; isProblem?: boolean }) {
  const [isShown, setShown] = useState(false);

  useEffect(() => {
    setShown(text !== undefined);
    const timer = window.setTimeout(() => setShown(false), SHOWN_MS);
    return () => window.clearTimeout(timer);
  }, [text]);

  return (
    text &&
    isShown && (
      <p className={isProblem ? "notice problem" : "notice"} role={isProblem ? "alert" : "status"}>
        {text}
      </p>
    )
  );
}
