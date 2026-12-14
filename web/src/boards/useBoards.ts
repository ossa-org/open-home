import { useSyncExternalStore } from "react";
import { ask, get } from "../api";
import type { Board } from "../types";
import { withHome } from "./widgets";

let boards: Board[] | undefined;
const listeners = new Set<() => void>();
const saving = new Map<string, Promise<void>>();

function change(next: Board[] | undefined) {
  boards = next;
  listeners.forEach((listener) => listener());
}

export const forgetBoards = () => change(undefined);

/** Reads the boards again, for what was changed on another device. */
export async function loadBoards() {
  if (saving.size === 0) {
    const read = await get<Board[]>("boards");
    if (saving.size === 0) {
      change(read);
    }
  }
}

/** The boards of the person, or nothing until they are read. `isKept` is false for an automatic one. */
export function useBoards() {
  const kept = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => boards,
  );
  return {
    boards: kept && withHome(kept),
    isKept: (id: string) => kept?.some((board) => board.id === id) ?? false,
  };
}

/** Shows a change at once and saves it after the ones before it. */
export function saveBoard(board: Board): Promise<void> {
  const known = boards ?? [];
  change(
    known.some((one) => one.id === board.id)
      ? known.map((one) => (one.id === board.id ? board : one))
      : [...known, board],
  );
  return inTurn(board.id, () => ask("PUT", `boards/${board.id}`, board));
}

export function removeBoard(id: string): Promise<void> {
  change(boards?.filter((board) => board.id !== id));
  return inTurn(id, () => ask("DELETE", `boards/${id}`));
}

function inTurn(id: string, work: () => Promise<void>): Promise<void> {
  const before = saving.get(id) ?? Promise.resolve();
  const turn = before.catch(() => undefined).then(work);
  saving.set(id, turn);
  return turn.finally(() => {
    if (saving.get(id) === turn) {
      saving.delete(id);
    }
  });
}
