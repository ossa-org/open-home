import { Bar } from "../Bar";
import { to } from "../router";
import type { Me } from "../types";
import { Account } from "./Account";
import { Activity } from "./Activity";
import { PeopleSettings } from "./PeopleSettings";
import { PluginPage } from "./PluginPage";
import { PluginSettings } from "./PluginSettings";
import { StorageSettings } from "./StorageSettings";
import { t, word } from "../i18n";
import { page, screen, tabs } from "../styles";

const SECTIONS = [
  ["plugins", word("Plugins")],
  ["people", word("People")],
  ["storage", word("System|tab")],
  ["activity", word("Activity")],
  ["account", word("You")],
] as const;

type SettingsProps = {
  me: Me;
  version: string;
  section?: string;
  item?: string;
};

export function SettingsScreen({ me, version, section, item }: SettingsProps) {
  const current = me.admin ? (section ?? "plugins") : "account";

  if (current === "plugins" && item) {
    return <PluginPage key={item} id={item} />;
  }
  return (
    <div className={screen}>
      <Bar title={t("Settings")} />
      {me.admin && (
        <nav className={`${tabs} mx-auto mt-4 w-[min(488px,100%-2*var(--edge))]`} aria-label={t("Settings")}>
          {SECTIONS.map(([id, name]) => (
            <a key={id} aria-current={id === current ? "page" : undefined} {...to(`/settings/${id}`)}>
              {t(name)}
            </a>
          ))}
        </nav>
      )}
      <main className={page}>
        {current === "plugins" && <PluginSettings />}
        {current === "people" && <PeopleSettings me={me} />}
        {current === "storage" && <StorageSettings />}
        {current === "activity" && <Activity />}
        {current === "account" && <Account me={me} version={version} />}
      </main>
    </div>
  );
}
