import { useCallback, useEffect, useState } from "react";
import { get } from "./api";
import { BoardScreen } from "./boards/BoardScreen";
import { forgetBoards } from "./boards/useBoards";
import { HOME } from "./boards/widgets";
import { Entrance } from "./Entrance";
import { Logo } from "./Logo";
import { PluginView } from "./PluginView";
import { useRoute } from "./router";
import { Shell } from "./Shell";
import { SettingsScreen } from "./settings/SettingsScreen";
import { follow, unfollow } from "./things/store";
import type { Me, StateOfHome } from "./types";

const RETRY_MS = 3000;

export function App() {
  const [state, setState] = useState<StateOfHome>();
  const [isAway, setAway] = useState(false);
  const route = useRoute();

  const reload = useCallback(async () => {
    try {
      setState(await get<StateOfHome>("state"));
      setAway(false);
    } catch {
      setAway(true);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  useEffect(() => {
    if (!isAway || state) {
      return;
    }
    const timer = window.setInterval(() => void reload(), RETRY_MS);
    return () => window.clearInterval(timer);
  }, [isAway, state, reload]);

  const person = state?.me?.id;
  useEffect(() => {
    if (person === undefined) {
      return;
    }
    follow(() => void reload());
    return () => {
      unfollow();
      forgetBoards();
    };
  }, [person, reload]);

  if (!state) {
    return (
      <main className="welcome welcome-full">
        <Logo size={72} />
        {isAway && <p>No connection. Retrying…</p>}
      </main>
    );
  }
  if (!state.me) {
    return <Entrance settled={state.settled} onEnter={reload} />;
  }
  return (
    <Shell route={route}>
      <Page me={state.me} version={state.version} route={route} onChange={reload} />
    </Shell>
  );
}

type PageProps = { me: Me; version: string; route: string[]; onChange: () => Promise<void> };

function Page({ me, version, route, onChange }: PageProps) {
  const [section, item, part] = route;
  switch (section) {
    case "open":
      return <PluginView key={item} plugin={item ?? ""} thing={part} />;
    case "settings":
      return <SettingsScreen me={me} version={version} section={item} item={part} onChange={onChange} />;
    default:
      return <BoardScreen key={item ?? HOME} me={me} id={item ?? HOME} startsEditing={part === "edit"} />;
  }
}
