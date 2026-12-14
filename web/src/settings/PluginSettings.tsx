import { useState } from "react";
import { ask, upload } from "../api";
import { useLoad, useWork } from "../hooks";
import { to } from "../router";
import { Skeleton } from "../Skeleton";
import type { Found, Offer, Plugin } from "../types";
import { PluginIcon } from "../PluginIcon";
import { PackageButton } from "./FileButton";
import { FileDrop } from "./FileDrop";
import { tellProblem } from "../Toasts";
import { Group } from "./Group";
import { InstallDialog } from "./InstallDialog";
import { healthOf } from "./words";
import { t } from "../i18n";

const REFRESH_MS = 3000;

export function PluginSettings() {
  const { value: plugins, problem: loading } = useLoad<Plugin[]>("plugins", REFRESH_MS);
  const { value: offers, problem: offline } = useLoad<Offer[]>("catalog");
  const [sought, setSought] = useState<string>();
  const [source, setSource] = useState("");
  const [found, setFound] = useState<Found>();
  const { busy, run } = useWork(tellProblem);

  const fresh = plugins && offers?.filter((offer) => plugins.every(({ manifest }) => manifest.id !== offer.id));

  const look = (at: string) => {
    setSought(at);
    void run(async () => setFound(await ask<Found>("POST", "packages", { source: at })));
  };

  const take = (file: File) => void run(async () => setFound(await upload<Found>("packages/file", file)));

  return (
    <>
      <FileDrop disabled={busy || found !== undefined} onFile={take} />
      <form
        onSubmit={(event) => {
          event.preventDefault();
          look(source);
        }}
      >
        <Group title={t("Link or file")}>
          <input
            className="line line-field"
            type="url"
            aria-label={t("Address of a repository")}
            placeholder="https://github.com/name/plugin"
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            required
            value={source}
            onChange={(event) => setSource(event.target.value)}
          />
          <div className="line-pair">
            <PackageButton disabled={busy} onFile={take}>
              {t("Choose file")}
            </PackageButton>
            <button type="submit" className="line line-action" disabled={busy}>
              {busy && sought === source ? t("Checking") : t("Get")}
            </button>
          </div>
        </Group>
      </form>
      {plugins && plugins.length > 0 && (
        <Group title={t("Installed")}>
          {plugins.map((plugin) => {
            const health = healthOf(plugin.health);
            const hasNews = plugin.update !== null && health.tone !== "warning";
            return (
              <a key={plugin.manifest.id} className="line line-open" {...to(`/settings/plugins/${plugin.manifest.id}`)}>
                <PluginIcon plugin={plugin.manifest.id} />
                <strong>{plugin.manifest.name}</strong>
                <span className="status" data-tone={hasNews ? "active" : health.tone}>
                  {hasNews ? t("Update available") : health.text}
                </span>
              </a>
            );
          })}
        </Group>
      )}
      <Group title={t("Catalog")}>
        {!fresh && <Skeleton problem={loading ?? offline} rows={2} isTall />}
        {fresh?.map((offer) => (
          <button
            key={offer.id}
            type="button"
            className="line"
            aria-label={t("Get {{name}}", { name: offer.name })}
            disabled={busy}
            onClick={() => look(offer.source)}
          >
            <span className="line-text">
              <strong>{offer.name}</strong>
              <span>{offer.description}</span>
            </span>
            <span className="line-get">{busy && sought === offer.source ? t("Checking") : t("Get")}</span>
          </button>
        ))}
        {fresh?.length === 0 && <p className="line line-empty">{t("All plugins are installed")}</p>}
      </Group>
      {found && (
        <InstallDialog
          found={found}
          onClose={() => setFound(undefined)}
        />
      )}
    </>
  );
}
