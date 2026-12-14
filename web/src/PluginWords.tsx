import { useQuery } from "@tanstack/react-query";
import { useEffect } from "react";
import { language, learn } from "./i18n";
import { useView } from "./useView";

const read = (address: string) => fetch(address).then((answer) => (answer.ok ? answer.json() : {}));

/** Fetches what the titles and states of a plugin are called in the language of the person. */
export function PluginWords({ plugin }: { plugin: string }) {
  const tag = language();
  const { address } = useView(plugin);
  const { data } = useQuery({
    queryKey: ["words", plugin, tag, address],
    queryFn: () => read(`${address}languages/${tag}.json`),
    enabled: address !== undefined && tag !== "en",
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });

  useEffect(() => learn(tag, data), [tag, data]);

  return null;
}
