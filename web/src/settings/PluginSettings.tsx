import { useState } from "react";
import { ask, upload } from "../api";
import { useLoad, useWork } from "../hooks";
import { to } from "../router";
import { Toast } from "../Toast";
import type { Found, Offer, Plugin } from "../types";
import { FileButton } from "./FileButton";
import { Group } from "./Group";
import { InstallDialog } from "./InstallDialog";
import { healthOf } from "./words";

const REFRESH_MS = 3000;

export function PluginSettings() {
  const { value: plugins, problem: loading, reload } = useLoad<Plugin[]>("plugins", REFRESH_MS);
  const { value: offers } = useLoad<Offer[]>("catalog");
  const [sought, setSought] = useState<string>();
  const [source, setSource] = useState("");
  const [found, setFound] = useState<Found>();
  const { busy, problem, run } = useWork();

  const fresh = plugins && offers?.filter((offer) => plugins.every(({ manifest }) => manifest.id !== offer.id));

  const look = (at: string) => {
    setSought(at);
    void run(async () => setFound(await ask<Found>("POST", "packages", { source: at })));
  };

  return (
    <>
      {plugins && plugins.length > 0 && (
        <Group title="Installed">
          {plugins.map((plugin) => {
            const health = healthOf(plugin.health);
            return (
              <a key={plugin.manifest.id} className="line line-open" {...to(`/settings/plugins/${plugin.manifest.id}`)}>
                <strong>{plugin.manifest.name}</strong>
                <span className="status" data-tone={health.tone}>
                  {health.text}
                </span>
              </a>
            );
          })}
        </Group>
      )}
      <Group title="Catalog">
        {fresh?.map((offer) => (
          <button
            key={offer.id}
            type="button"
            className="line"
            aria-label={`Get ${offer.name}`}
            disabled={busy}
            onClick={() => look(offer.source)}
          >
            <span className="line-text">
              <strong>{offer.name}</strong>
              <span>{offer.description}</span>
            </span>
            <span className="line-get">{busy && sought === offer.source ? "Checking" : "Get"}</span>
          </button>
        ))}
        {fresh?.length !== 0 || <p className="line line-empty">All plugins are installed</p>}
      </Group>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          look(source);
        }}
      >
        <Group title="Link or file">
          <input
            className="line line-field"
            type="url"
            aria-label="Address of a repository"
            placeholder="https://github.com/name/plugin"
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            required
            value={source}
            onChange={(event) => setSource(event.target.value)}
          />
          <div className="line-pair">
            <FileButton
              className="line line-action"
              accept=".gz,.tgz,application/gzip"
              disabled={busy}
              onFile={(file) => void run(async () => setFound(await upload<Found>("packages/file", file)))}
            >
              Choose file
            </FileButton>
            <button type="submit" className="line line-action" disabled={busy}>
              {busy && sought === source ? "Checking" : "Get"}
            </button>
          </div>
        </Group>
      </form>
      <Toast text={problem ?? loading} isProblem />
      {found && (
        <InstallDialog
          found={found}
          onClose={() => {
            setFound(undefined);
            void reload();
          }}
        />
      )}
    </>
  );
}
