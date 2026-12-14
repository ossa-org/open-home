import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useReducer } from "react";
import { get } from "./api";
import { BoardScreen } from "./boards/BoardScreen";
import { HOME } from "./boards/widgets";
import { measureIn, useDegrees } from "./degrees";
import { Entrance } from "./door/Entrance";
import { onLanguage, speak, t } from "./i18n";
import { wear } from "./look";
import { Logo } from "./Logo";
import { PluginView } from "./PluginView";
import { useRoute } from "./router";
import { Shell } from "./Shell";
import { SettingsScreen } from "./settings/SettingsScreen";
import { follow, unfollow } from "./things/store";
import type { Me, StateOfHome } from "./types";
import { welcome } from "./styles";

const RETRY_MS = 3000;
const STATE = ["state"];

async function readState(): Promise<StateOfHome> {
  const state = await get<StateOfHome>(`state?at=${encodeURIComponent(window.location.origin)}`);
  if (state.me?.language) {
    await speak(state.me.language);
  }
  if (state.me) {
    wear(state.me.look);
    measureIn(state.me.degrees);
  }
  return state;
}

export function App() {
  const queries = useQueryClient();
  const route = useRoute();
  useDegrees();
  const [, draw] = useReducer((times: number) => times + 1, 0);
  const { data: state, isError } = useQuery({
    queryKey: STATE,
    queryFn: readState,
    retry: false,
    refetchInterval: (query) => (query.state.data ? false : RETRY_MS),
  });

  useEffect(() => onLanguage(draw), []);

  const person = state?.me?.id;
  useEffect(() => {
    if (person === undefined) {
      return;
    }
    follow(() => void queries.invalidateQueries({ queryKey: STATE }));
    return () => {
      unfollow();
      queries.removeQueries({ predicate: ({ queryKey }) => queryKey[0] !== STATE[0] });
    };
  }, [person, queries]);

  if (!state) {
    return (
      <main className={`${welcome} min-h-dvh data-[away=true]:*:[svg]:animate-breathe`} data-away={isError}>
        <Logo size={72} />
        {isError && (
          <div role="status">
            <h1 className="mb-1 text-normal">{t("Can’t reach Open Home")}</h1>
            <p>{t("Reconnecting")}</p>
          </div>
        )}
      </main>
    );
  }
  if (!state.me) {
    return <Entrance home={state} />;
  }
  return (
    <Shell me={state.me} route={route}>
      <Page me={state.me} version={state.version ?? ""} route={route} />
    </Shell>
  );
}

type PageProps = { me: Me; version: string; route: string[] };

function Page({ me, version, route }: PageProps) {
  const [section, item, part] = route;
  switch (section) {
    case "open":
      return <PluginView key={item} plugin={item ?? ""} thing={part} />;
    case "settings":
      return <SettingsScreen me={me} version={version} section={item} item={part} />;
    default:
      return <BoardScreen key={item ?? HOME} me={me} id={item ?? HOME} startsEditing={part === "edit"} />;
  }
}
