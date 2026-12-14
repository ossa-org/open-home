import { MutationCache, QueryClient } from "@tanstack/react-query";
import { isAway } from "./api";

const TRIES = 2;

/**
 * Everything read from the portal. It is on the same network, so the state of the internet does not
 * matter. After a change all that is on the screen is read again, except by a change that looks
 * after its own data and therefore has a key.
 */
export const queries = new QueryClient({
  mutationCache: new MutationCache({
    onSuccess: (_data, _input, _before, mutation) => {
      if (!mutation.options.mutationKey) {
        void queries.invalidateQueries();
      }
    },
  }),
  defaultOptions: {
    queries: { networkMode: "always", retry: (count, error) => isAway(error) && count < TRIES },
    mutations: { networkMode: "always" },
  },
});
