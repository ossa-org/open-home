import { Bar } from "./Bar";
import { PluginFrame } from "./PluginFrame";
import { useLoad } from "./hooks";
import { keyOf, useThings } from "./things/store";
import type { AppLink } from "./types";
import { useView } from "./useView";
import { screen, welcome } from "./styles";

/** The pages of a plugin, in a frame that cannot reach the portal. It opens again after a restart. */
export function PluginView({ plugin, thing }: { plugin: string; thing?: string }) {
  const { value: apps } = useLoad<AppLink[]>("apps");
  const { all, ready } = useThings();
  const { address, problem } = useView(plugin);
  const path = thing === undefined ? "/" : (all.get(keyOf(plugin, thing))?.thing.view ?? "/");
  const name = apps?.find((app) => app.id === plugin)?.name ?? "";

  return (
    <div className={`${screen} h-dvh overflow-hidden`}>
      <Bar title={name} />
      {problem ? (
        <main className={welcome}>
          <p>{problem}</p>
        </main>
      ) : address && (ready || thing === undefined) ? (
        <PluginFrame
          key={path}
          className="min-h-0 w-full flex-1 border-0"
          title={name}
          src={address + path.slice(1)}
          sandbox="allow-scripts allow-forms allow-downloads allow-modals"
          allow="fullscreen"
        />
      ) : (
        <main className="skeleton min-h-0 w-full flex-1" aria-busy="true">
          <div className="face" />
        </main>
      )}
    </div>
  );
}
