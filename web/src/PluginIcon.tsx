import { useQuery } from "@tanstack/react-query";
import { Puzzle } from "lucide-react";

const RETRY_MS = 3000;

/** Whether a plugin brings an icon. One that is starting is asked again. */
async function brings(address: string): Promise<boolean> {
  const answer = await fetch(address);
  if (answer.status >= 500) {
    throw new Error(answer.statusText);
  }
  return answer.ok;
}

/**
 * The icon that a plugin brings as `icon.svg`, or a piece of a puzzle when it has none. Only its shape
 * is used: it takes the colour of the words beside it, as every other icon does.
 */
export function PluginIcon({ plugin }: { plugin: string }) {
  const address = `/api/plugins/${plugin}/picture/icon.svg`;
  const { data: isThere } = useQuery({
    queryKey: ["icon", plugin],
    queryFn: () => brings(address),
    staleTime: Number.POSITIVE_INFINITY,
    retry: true,
    retryDelay: RETRY_MS,
  });
  return isThere ? (
    <span
      className="size-4.5 flex-none bg-current mask-contain mask-center mask-no-repeat"
      style={{ maskImage: `url("${address}")` }}
      aria-hidden="true"
    />
  ) : (
    <Puzzle size={18} />
  );
}
