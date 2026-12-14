import { useState } from "react";
import { ask, upload } from "../api";
import { Bar } from "../Bar";
import { Confirm, Dialog } from "../Dialog";
import { useLoad, useWork } from "../hooks";
import { go } from "../router";
import { labelOf, wordsFor } from "../things/describe";
import { Toast } from "../Toast";
import type { BackupFile, Choices, Found, LogEntry, Places, Plugin, Span } from "../types";
import { ChoiceRows } from "./ChoiceRows";
import { FileButton } from "./FileButton";
import { Group } from "./Group";
import { InstallDialog } from "./InstallDialog";
import { backupTime, healthOf, sizeOf, timeOf } from "./words";

const REFRESH_MS = 3000;
const BACKUPS_SHOWN = 5;

/** One plugin: how it is doing, where its data is, and the way out. */
export function PluginPage({ id }: { id: string }) {
  const path = `plugins/${id}`;
  const { value: plugin, problem: missing, reload } = useLoad<Plugin>(path, REFRESH_MS);
  const { value: places } = useLoad<Places>("places");
  const { value: backups, reload: reloadBackups } = useLoad<BackupFile[]>(`${path}/backups`);
  const [update, setUpdate] = useState<Found>();
  const [note, setNote] = useState<string>();
  const [asking, setAsking] = useState<"remove" | "lose" | BackupFile>();
  const [allBackups, setAllBackups] = useState(false);
  const { busy, problem, run } = useWork();

  const work = async (done: string | undefined, task: () => Promise<unknown>) => {
    setNote(undefined);
    if (await run(task)) {
      setNote(done);
    }
    await Promise.all([reload(), reloadBackups()]);
  };

  const lookForUpdate = () =>
    work(undefined, async () => {
      const found = await ask<Found | null>("POST", `${path}/update`);
      if (found) {
        setUpdate(found);
      } else {
        setNote("Up to date");
      }
    });

  const remove = async () => {
    const query = asking === "lose" ? "?withoutBackup=true" : "";
    if (await run(() => ask("DELETE", path + query))) {
      go("/settings/plugins", true);
    } else if (asking === "remove") {
      setAsking("lose");
    }
  };

  if (!plugin) {
    return (
      <div className="screen">
        <Bar title="" back="/settings/plugins" />
        <main className="welcome">{missing && <p>{missing}</p>}</main>
      </div>
    );
  }
  const { manifest } = plugin;
  const health = healthOf(plugin.health);
  const choices: Choices = {
    database: plugin.database,
    backupPlace: plugin.backupPlace,
    backupEvery: plugin.backupEvery,
    backupsKept: plugin.backupsKept,
  };

  return (
    <div className="screen">
      <Bar
        title={manifest.name}
        back="/settings/plugins"
        right={
          <input
            type="checkbox"
            role="switch"
            className="switch"
            aria-label={`${manifest.name} is on`}
            checked={plugin.enabled}
            disabled={busy}
            onChange={(event) => {
              const enabled = event.target.checked;
              void work(undefined, () => ask("PUT", `${path}/switch`, { enabled }));
            }}
          />
        }
      />
      <main className="page">
        <Group>
          <div className="line">
            <strong>Status</strong>
            <span className="status" data-tone={health.tone}>
              {health.text}
            </span>
          </div>
          {plugin.health.reason && <p className="line line-empty">{plugin.health.reason}</p>}
          <div className="line">
            <strong>Version</strong>
            <span>{manifest.version}</span>
          </div>
          {plugin.source && (
            <button type="button" className="line line-action" disabled={busy} onClick={() => void lookForUpdate()}>
              Check for updates
            </button>
          )}
        </Group>

        <section className="group">
          <h2>Storage</h2>
          {places && (
            <ChoiceRows
              places={places}
              choices={choices}
              disabled={busy}
              onChange={(next) =>
                void work(next.database === choices.database ? undefined : "Data moved", () => ask("PUT", path, next))
              }
            />
          )}
        </section>

        <Group title="Backups">
          {backups?.slice(0, allBackups ? undefined : BACKUPS_SHOWN).map((backup) => (
            <button
              key={backup.name}
              type="button"
              className="line line-open"
              disabled={busy}
              onClick={() => setAsking(backup)}
            >
              <strong>{backupTime(backup.name)}</strong>
              <span>{sizeOf(backup.bytes)}</span>
            </button>
          ))}
          {!allBackups && (backups?.length ?? 0) > BACKUPS_SHOWN && (
            <button type="button" className="line line-action" onClick={() => setAllBackups(true)}>
              Show all {backups?.length}
            </button>
          )}
          <button
            type="button"
            className="line line-action"
            disabled={busy}
            onClick={() => void work("Backed up", () => ask("POST", `${path}/backups`))}
          >
            Back up now
          </button>
        </Group>

        <Group title="Transfer">
          <div className="line-pair">
            <FileButton
              className="line line-action"
              accept=".openhome,application/json"
              disabled={busy}
              onFile={(file) => void work("Imported", () => upload(`${path}/archive`, file))}
            >
              Import
            </FileButton>
            <a className="line line-action" href={`/api/${path}/archive`} download>
              Export
            </a>
          </div>
        </Group>

        <Group title="Diagnostics">
          <Numbers plugin={plugin} />
          <Lines path={path} />
          <Spans path={path} />
        </Group>

        <Group>
          <button
            type="button"
            className="line line-action problem"
            disabled={busy}
            onClick={() => setAsking("remove")}
          >
            Remove {manifest.name}
          </button>
        </Group>
      </main>
      <Toast text={problem ?? note} isProblem={problem !== undefined} />
      {update && (
        <InstallDialog
          found={update}
          onClose={() => {
            setUpdate(undefined);
            void reload();
            void reloadBackups();
          }}
        />
      )}
      {typeof asking === "object" && (
        <Dialog label="Backup" onClose={() => setAsking(undefined)}>
          <h2>{backupTime(asking.name)}</h2>
          <p>Restoring overwrites changed data. Newer entries stay.</p>
          <div className="dialog-actions">
            <a className="push" href={`/api/${path}/backups/${asking.name}`} download>
              Download
            </a>
            <button
              type="button"
              className="push push-main"
              onClick={() => {
                const { name } = asking;
                setAsking(undefined);
                void work("Restored", () => ask("POST", `${path}/backups/${name}`));
              }}
            >
              Restore
            </button>
          </div>
        </Dialog>
      )}
      {asking === "remove" && (
        <Confirm
          title={`Remove ${manifest.name}?`}
          text="Its data is deleted. A final backup is kept."
          action="Remove"
          busy={busy}
          onClose={() => setAsking(undefined)}
          onConfirm={() => void remove()}
        />
      )}
      {asking === "lose" && (
        <Confirm
          title="Remove without backup?"
          text="The final backup failed. The data will be lost."
          action="Remove anyway"
          busy={busy}
          problem={problem}
          onClose={() => setAsking(undefined)}
          onConfirm={() => void remove()}
        />
      )}
    </div>
  );
}

function Numbers({ plugin }: { plugin: Plugin }) {
  const { numbers } = plugin;
  const failed = Object.values(numbers.failures).reduce((sum, count) => sum + count, 0);
  const facts: [string, string][] = [
    ["Memory", numbers.memory ? sizeOf(numbers.memory) : "–"],
    ["Processor", `${(numbers.processor * 100).toFixed(1)}%`],
    ["Requests", wordsFor(numbers.acts)],
    ["Failed", wordsFor(failed)],
    ["Average answer", numbers.acts ? `${((numbers.seconds / numbers.acts) * 1000).toFixed(1)} ms` : "–"],
    ["Changes", wordsFor(numbers.changes)],
    ["Events", wordsFor(numbers.events)],
    ["Starts", wordsFor(numbers.starts)],
    ...Object.entries(numbers.own).map(([name, value]): [string, string] => [labelOf(name), wordsFor(value)]),
  ];
  return (
    <details>
      <summary className="line">Numbers</summary>
      <dl className="facts">
        {facts.map(([name, value]) => (
          <div key={name}>
            <dt>{name}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
    </details>
  );
}

function Lines({ path }: { path: string }) {
  const [isOpen, setOpen] = useState(false);
  const { value: lines } = useLoad<LogEntry[]>(isOpen ? `${path}/lines` : null, REFRESH_MS);
  return (
    <details onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary className="line">Log</summary>
      <ol className="log">
        {lines?.toReversed().map((line, at) => (
          <li key={`${line.at}${at}`} data-level={line.level.toLowerCase()}>
            <span>{line.text}</span>
            <time dateTime={line.at}>{timeOf(line.at)}</time>
          </li>
        ))}
      </ol>
    </details>
  );
}

function Spans({ path }: { path: string }) {
  const [isOpen, setOpen] = useState(false);
  const { value: spans } = useLoad<Span[]>(isOpen ? `${path}/spans` : null, REFRESH_MS);
  return (
    <details onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary className="line">Requests</summary>
      <ol className="log">
        {spans?.map((span, at) => (
          <li key={`${span.trace}${span.hop}${at}`} data-level={span.outcome === "done" ? "info" : "warn"}>
            <span>
              {span.by}: {span.thing}, {labelOf(span.what).toLowerCase()}. {labelOf(span.outcome)} in{" "}
              {span.millis.toFixed(1)} ms
              {span.hop > 0 && `, step ${span.hop + 1} of ${span.trace.slice(0, 6)}`}
            </span>
            <time dateTime={span.at}>{timeOf(span.at)}</time>
          </li>
        ))}
      </ol>
    </details>
  );
}
