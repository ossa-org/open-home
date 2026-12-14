import { useEffect, useEffectEvent, useState } from "react";
import { createPortal } from "react-dom";
import { t } from "../i18n";

type FileDropProps = { disabled?: boolean; onFile: (file: File) => void };

const brings = (event: DragEvent) => event.dataTransfer?.types.includes("Files") ?? false;

/** Takes the package of a plugin that is dropped anywhere in the window, and says so while one hangs over it. */
export function FileDrop({ disabled, onFile }: FileDropProps) {
  const [isOver, setOver] = useState(false);

  const over = useEffectEvent((event: DragEvent) => {
    if (brings(event)) {
      event.preventDefault();
      setOver(!disabled);
    }
  });
  const leave = useEffectEvent((event: DragEvent) => event.relatedTarget === null && setOver(false));
  const drop = useEffectEvent((event: DragEvent) => {
    if (!brings(event)) {
      return;
    }
    event.preventDefault();
    setOver(false);
    const file = event.dataTransfer?.files[0];
    if (file && !disabled) {
      onFile(file);
    }
  });

  useEffect(() => {
    const listening = new AbortController();
    const { signal } = listening;
    window.addEventListener("dragover", (event) => over(event), { signal });
    window.addEventListener("dragleave", (event) => leave(event), { signal });
    window.addEventListener("drop", (event) => drop(event), { signal });
    return () => listening.abort();
  }, []);

  return isOver && createPortal(<div className="pointer-events-none fixed inset-3 z-10 grid place-items-center rounded-3xl border-[1.5px] border-dashed border-soft bg-paper/85 text-xl font-semibold">{t("Drop the plugin here")}</div>, document.body);
}
