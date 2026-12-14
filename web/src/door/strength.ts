import { useEffect, useState } from "react";

export const LEAST_CHARS = 10;
export const BARS = 4;
const ENOUGH = 3;

type Judge = (password: string, name: string) => number;

let judge: Promise<Judge> | undefined;

async function load(): Promise<Judge> {
  const [{ ZxcvbnFactory }, { adjacencyGraphs, dictionary }] = await Promise.all([
    import("@zxcvbn-ts/core"),
    import("@zxcvbn-ts/language-common"),
  ]);
  const zxcvbn = new ZxcvbnFactory({ graphs: adjacencyGraphs, dictionary });
  return (password, name) => zxcvbn.check(password.slice(0, 100), [name, "open home", "openhome"]).score;
}

/** How many bars a password gets. A short one never gets enough, as the portal refuses it. */
export const barsOf = (password: string, score: number) =>
  password === "" ? 0 : Math.max(1, password.length < LEAST_CHARS ? Math.min(score, ENOUGH - 1) : score);

export const isEnough = (bars: number) => bars >= ENOUGH;

/** Judges a password the way the portal does. The word lists are read when somebody types. */
export function useStrength(password: string, name: string): number {
  const [bars, setBars] = useState(0);

  useEffect(() => {
    if (password === "") {
      setBars(0);
      return;
    }
    let isCurrent = true;
    judge ??= load();
    judge.then(
      (of) => isCurrent && setBars(barsOf(password, of(password, name))),
      () => (judge = undefined),
    );
    return () => {
      isCurrent = false;
    };
  }, [password, name]);

  return bars;
}
