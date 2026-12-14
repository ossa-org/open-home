import { skipToken, useMutation, useQuery } from "@tanstack/react-query";
import { get, wordsOf } from "./api";

/** Reads something from the portal, and every so often when told. */
export function useLoad<T>(path: string | null, everyMs?: number) {
  const { data, error } = useQuery({
    queryKey: ["portal", path],
    queryFn: path === null ? skipToken : () => get<T>(path),
    refetchInterval: everyMs,
  });
  return { value: data, problem: error ? wordsOf(error) : undefined };
}

/** Runs a change, and keeps or tells what went wrong. */
export function useWork(onProblem?: (problem: string) => void) {
  const { mutateAsync, isPending, error, reset } = useMutation({
    mutationFn: (work: () => Promise<unknown>) => work(),
    onError: (problem) => onProblem?.(wordsOf(problem)),
  });
  const run = (work: () => Promise<unknown>): Promise<boolean> =>
    mutateAsync(work).then(
      () => true,
      () => false,
    );
  return { busy: isPending, problem: error ? wordsOf(error) : undefined, run, clear: reset };
}
