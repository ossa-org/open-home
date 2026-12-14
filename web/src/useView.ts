import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ask, wordsOf } from "./api";
import { t } from "./i18n";
import { useThings } from "./things/store";

const RETRY_MS = 2000;

/** Whether a view is there. After a restart of the portal its address is another one. */
const answers = (address: string) =>
  fetch(address).then(
    (answer) => answer.ok,
    () => false,
  );

async function open(plugin: string, known?: string): Promise<string> {
  if (known && (await answers(known))) {
    return known;
  }
  const { address } = await ask<{ address: string }>("POST", `plugins/${plugin}/view`);
  if (!(await answers(address))) {
    throw new Error(t("The plugin is starting"));
  }
  return address;
}

/** The address of the pages of a plugin. It is looked for again after a restart. */
export function useView(plugin: string) {
  const { connected } = useThings();
  const queries = useQueryClient();
  const queryKey = ["view", plugin];
  const { data, failureReason } = useQuery({
    queryKey,
    queryFn: () => open(plugin, queries.getQueryData(queryKey)),
    enabled: connected,
    refetchOnWindowFocus: false,
    retry: true,
    retryDelay: RETRY_MS,
  });
  return { address: data, problem: failureReason ? wordsOf(failureReason) : undefined };
}
