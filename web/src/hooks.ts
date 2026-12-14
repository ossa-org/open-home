import { useCallback, useEffect, useRef, useState } from "react";
import { get, wordsOf } from "./api";

/** Reads something from the portal, again when asked and every so often when told. */
export function useLoad<T>(path: string | null, everyMs?: number) {
  const [value, setValue] = useState<T>();
  const [problem, setProblem] = useState<string>();
  const latest = useRef(0);

  const reload = useCallback(async () => {
    if (path === null) {
      return;
    }
    const turn = ++latest.current;
    try {
      const read = await get<T>(path);
      if (turn === latest.current) {
        setValue(read);
        setProblem(undefined);
      }
    } catch (error) {
      if (turn === latest.current) {
        setProblem(wordsOf(error));
      }
    }
  }, [path]);

  useEffect(() => {
    void reload();
    if (!everyMs) {
      return;
    }
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") {
        void reload();
      }
    }, everyMs);
    return () => window.clearInterval(timer);
  }, [reload, everyMs]);

  return { value, problem, reload };
}

/** Runs one thing at a time and keeps what went wrong. */
export function useWork() {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();

  const run = async (work: () => Promise<unknown>): Promise<boolean> => {
    setBusy(true);
    setProblem(undefined);
    try {
      await work();
      return true;
    } catch (error) {
      setProblem(wordsOf(error));
      return false;
    } finally {
      setBusy(false);
    }
  };

  return { busy, problem, run };
}
