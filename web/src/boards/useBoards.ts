import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ask, get } from "../api";
import type { Board } from "../types";
import { withHome } from "./widgets";

const KEY = ["boards"];

/** The boards with this one in its place, or at the end when it is new. */
export const withBoard = (all: Board[], board: Board): Board[] =>
  all.some((one) => one.id === board.id)
    ? all.map((one) => (one.id === board.id ? board : one))
    : [...all, board];

/**
 * The boards of the person, or nothing until they are read. A change is shown at once and saved
 * after the ones before it. `isKept` is false for an automatic one.
 */
export function useBoards() {
  const queries = useQueryClient();
  const { data: kept } = useQuery({ queryKey: KEY, queryFn: () => get<Board[]>("boards") });

  const show = (next: (all: Board[]) => Board[]) => {
    void queries.cancelQueries({ queryKey: KEY }, { revert: false });
    queries.setQueryData<Board[]>(KEY, (all = []) => next(all));
  };
  const shared = {
    mutationKey: KEY,
    scope: { id: "boards" },
    onSettled: () => {
      if (queries.isMutating({ mutationKey: KEY }) === 1) {
        void queries.invalidateQueries({ queryKey: KEY });
      }
    },
  };
  const { mutateAsync: keep } = useMutation({
    ...shared,
    mutationFn: (board: Board) => ask("PUT", `boards/${board.id}`, board),
  });
  const { mutateAsync: drop } = useMutation({
    ...shared,
    mutationFn: (id: string) => ask("DELETE", `boards/${id}`),
  });

  return {
    boards: kept && withHome(kept),
    isKept: (id: string) => kept?.some((board) => board.id === id) ?? false,
    save: (board: Board) => {
      show((all) => withBoard(all, board));
      return keep(board);
    },
    remove: (id: string) => {
      show((all) => all.filter((board) => board.id !== id));
      return drop(id);
    },
  };
}
