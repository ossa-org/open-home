import { useEffect, useState } from "react";
import { ask, wordsOf } from "./api";
import { useThings } from "./things/store";

const RETRY_MS = 2000;

const opened = new Map<string, string>();
const opening = new Map<string, Promise<string>>();

/** Whether a view is there. After a restart of the portal its address is another one. */
const answers = (address: string) =>
  fetch(address).then(
    (answer) => answer.ok,
    () => false,
  );

async function open(plugin: string): Promise<string> {
  const known = opened.get(plugin);
  if (known && (await answers(known))) {
    return known;
  }
  const { address } = await ask<{ address: string }>("POST", `plugins/${plugin}/view`);
  if (!(await answers(address))) {
    throw new Error("The plugin is starting");
  }
  opened.set(plugin, address);
  return address;
}

/** One look at a time for each plugin, however many frames show it. */
function openOnce(plugin: string): Promise<string> {
  const current = opening.get(plugin) ?? open(plugin).finally(() => opening.delete(plugin));
  opening.set(plugin, current);
  return current;
}

/** The address of the pages of a plugin. It is looked for again after a restart. */
export function useView(plugin: string) {
  const { connected } = useThings();
  const [address, setAddress] = useState<string>();
  const [problem, setProblem] = useState<string>();

  useEffect(() => {
    if (!connected) {
      return;
    }
    let isCurrent = true;
    let timer = 0;
    const look = async () => {
      try {
        const found = await openOnce(plugin);
        if (isCurrent) {
          setAddress(found);
          setProblem(undefined);
        }
      } catch (error) {
        if (isCurrent) {
          setProblem(wordsOf(error));
          timer = window.setTimeout(() => void look(), RETRY_MS);
        }
      }
    };
    void look();
    return () => {
      isCurrent = false;
      window.clearTimeout(timer);
    };
  }, [plugin, connected]);

  return { address, problem };
}
