import { useEffect, useRef, useState } from "react";
import type { Shown } from "../types";
import { write } from "./store";

/**
 * A value that follows the hand at once. While the plugin works, only the newest value waits, so a
 * slider never builds a queue, and what the plugin says wins in the end.
 */
export function useValue(shown: Shown, name: string, onProblem: (error: unknown) => void) {
  const reported = shown.thing.values?.[name];
  const [wish, setWish] = useState<{ value: unknown }>();
  const waiting = useRef<{ value: unknown }>(undefined);
  const sending = useRef(false);

  useEffect(() => {
    if (!sending.current) {
      setWish(undefined);
    }
  }, [reported]);

  const send = async (value: unknown) => {
    setWish({ value });
    waiting.current = { value };
    if (sending.current) {
      return;
    }
    sending.current = true;
    try {
      while (waiting.current) {
        const next: { value: unknown } = waiting.current;
        waiting.current = undefined;
        await write(shown, name, next.value);
      }
    } catch (error) {
      waiting.current = undefined;
      onProblem(error);
    } finally {
      sending.current = false;
      setWish(undefined);
    }
  };

  return [wish ? wish.value : reported, send] as const;
}
