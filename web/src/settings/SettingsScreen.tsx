import { Bar } from "../Bar";
import { to } from "../router";
import type { Me } from "../types";
import { Account } from "./Account";
import { Activity } from "./Activity";
import { PeopleSettings } from "./PeopleSettings";
import { PluginPage } from "./PluginPage";
import { PluginSettings } from "./PluginSettings";
import { StorageSettings } from "./StorageSettings";

const SECTIONS = [
  ["plugins", "Plugins"],
  ["people", "People"],
  ["storage", "Storage"],
  ["activity", "Activity"],
  ["account", "You"],
] as const;

type SettingsProps = {
  me: Me;
  version: string;
  section?: string;
  item?: string;
  onChange: () => Promise<void>;
};

export function SettingsScreen({ me, version, section, item, onChange }: SettingsProps) {
  const current = me.admin ? (section ?? "plugins") : "account";

  if (current === "plugins" && item) {
    return <PluginPage key={item} id={item} />;
  }
  return (
    <div className="screen">
      <Bar title="Settings" />
      {me.admin && (
        <nav className="tabs" aria-label="Settings">
          {SECTIONS.map(([id, name]) => (
            <a key={id} aria-current={id === current ? "page" : undefined} {...to(`/settings/${id}`)}>
              {name}
            </a>
          ))}
        </nav>
      )}
      <main className="page">
        {current === "plugins" && <PluginSettings />}
        {current === "people" && <PeopleSettings me={me} />}
        {current === "storage" && <StorageSettings />}
        {current === "activity" && <Activity />}
        {current === "account" && <Account me={me} version={version} onChange={onChange} />}
      </main>
    </div>
  );
}
