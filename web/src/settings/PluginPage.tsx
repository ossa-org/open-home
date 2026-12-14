import { useState } from "react";
import { toast } from "sonner";
import { ask, upload } from "../api";
import { Bar } from "../Bar";
import { Confirm, Dialog } from "../Dialog";
import { useLoad, useWork } from "../hooks";
import { go } from "../router";
import { Skeleton } from "../Skeleton";
import { labelOf, wordsFor } from "../things/describe";
import type { BackupFile, Choices, Found, LogEntry, Places, Plugin, Span } from "../types";
import { ChoiceRows } from "./ChoiceRows";
import { FileButton, PackageButton } from "./FileButton";
import { FileDrop } from "./FileDrop";
import { tellProblem } from "../Toasts";
import { Group } from "./Group";
import { InstallDialog } from "./InstallDialog";
import { backupTime, healthOf, sizeOf, timeOf } from "./words";
import { heard, t } from "../i18n";
import { ending, page, push, screen, welcome } from "../styles";

const REFRESH_MS = 3000;
const BACKUPS_SHOWN = 5;

/** One plugin: how it is doing, where its data is, and the way out. */
export function PluginPage({ id }: { id: string }) {
  const path = `plugins/${id}`;
  const { value: plugin, problem: missing } = useLoad<Plugin>(path, REFRESH_MS);
  const { value: places, problem: noPlaces } = useLoad<Places>("places");
  const { value: backups, problem: noBackups } = useLoad<BackupFile[]>(`${path}/backups`);
  const [update, setUpdate] = useState<Found>();
  const [asking, setAsking] = useState<"remove" | "lose" | BackupFile>();
  const [allBackups, setAllBackups] = useState(false);
  const { busy, problem, run } = useWork(tellProblem);

  const work = async (done: string | undefined, task: () => Promise<unknown>) => {
    if ((await run(task)) && done) {
      toast.success(done);
    }
  };

  const lookForUpdate = () =>
    work(undefined, async () => {
      const found = await ask<Found | null>("POST", `${path}/update`);
      if (found) {
        setUpdate(found);
      } else {
        toast.success(t("Up to date"));
      }
    });

  const takePackage = (file: File) =>
    void work(undefined, async () => setUpdate(await upload<Found>("packages/file", file)));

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
      <div className={screen}>
        <Bar title="" back="/settings/plugins" />
        {missing ? (
          <main className={welcome}>
            <p>{missing}</p>
          </main>
        ) : (
          <main className={page}>
            <Group>
              <Skeleton rows={3} />
            </Group>
            <Group title={t("Storage")}>
              <Skeleton rows={4} />
            </Group>
            <Group title={t("Backups")}>
              <Skeleton rows={3} />
            </Group>
          </main>
        )}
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
    <div className={screen}>
      <Bar
        title={manifest.name}
        back="/settings/plugins"
        right={
          <input
            type="checkbox"
            role="switch"
            className="switch -mr-0.75"
            aria-label={t("{{name}} is on", { name: manifest.name })}
            checked={plugin.enabled}
            disabled={busy}
            onChange={(event) => {
              const enabled = event.target.checked;
              void work(undefined, () => ask("PUT", `${path}/switch`, { enabled }));
            }}
          />
        }
      />
      <FileDrop disabled={busy || update !== undefined} onFile={takePackage} />
      <main className={page}>
        <Group>
          <div className="line">
            <strong>{t("Status")}</strong>
            <span className="status" data-tone={health.tone}>
              {health.text}
            </span>
          </div>
          {plugin.health.reason && <p className="line line-empty">{heard(plugin.health.reason)}</p>}
          <div className="line">
            <strong>{t("Version")}</strong>
            <span>{manifest.version}</span>
          </div>
          {plugin.source ? (
            <button type="button" className="line line-action" disabled={busy} onClick={() => void lookForUpdate()}>
              {plugin.update ? t("Update to {{version}}", { version: plugin.update }) : t("Check for updates")}
            </button>
          ) : (
            <PackageButton disabled={busy} onFile={takePackage}>
              {t("Update from a file")}
            </PackageButton>
          )}
        </Group>

        <Group title={t("Storage")}>
          {places ? (
            <ChoiceRows
              places={places}
              choices={choices}
              disabled={busy}
              onChange={(next) =>
                void work(next.database === choices.database ? undefined : t("Data moved"), () => ask("PUT", path, next))
              }
            />
          ) : (
            <Skeleton problem={noPlaces} rows={4} />
          )}
        </Group>

        <Group title={t("Backups")}>
          {!backups && <Skeleton problem={noBackups} rows={2} />}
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
              {t("Show all {{count}}", { count: backups?.length ?? 0 })}
            </button>
          )}
          <button
            type="button"
            className="line line-action"
            disabled={busy}
            onClick={() => void work(t("Backed up"), () => ask("POST", `${path}/backups`))}
          >
            {t("Back up now")}
          </button>
        </Group>

        <Group title={t("Transfer")}>
          <div className="line-pair">
            <FileButton
              className="line line-action"
              accept=".openhome,application/json"
              disabled={busy}
              onFile={(file) => void work(t("Imported"), () => upload(`${path}/archive`, file))}
            >
              {t("Import")}
            </FileButton>
            <a className="line line-action" href={`/api/${path}/archive`} download>
              {t("Export")}
            </a>
          </div>
        </Group>

        <Group title={t("Diagnostics")}>
          <Numbers plugin={plugin} />
          <Lines path={path} />
          <Spans path={path} />
        </Group>

        <Group>
          <button
            type="button"
            className="line line-action text-danger"
            disabled={busy}
            onClick={() => setAsking("remove")}
          >
            {t("Remove {{name}}", { name: manifest.name })}
          </button>
        </Group>
      </main>
      {update && (
        <InstallDialog
          found={update}
          onClose={() => setUpdate(undefined)}
        />
      )}
      {typeof asking === "object" && (
        <Dialog label={t("Backup")} onClose={() => setAsking(undefined)}>
          <h2>{backupTime(asking.name)}</h2>
          <p>{t("Restoring overwrites changed data. Newer entries stay.")}</p>
          <div className={ending}>
            <a className={push()} href={`/api/${path}/backups/${asking.name}`} download>
              {t("Download")}
            </a>
            <button
              type="button"
              className={push("main")}
              onClick={() => {
                const { name } = asking;
                setAsking(undefined);
                void work(t("Restored"), () => ask("POST", `${path}/backups/${name}`));
              }}
            >
              {t("Restore")}
            </button>
          </div>
        </Dialog>
      )}
      {asking === "remove" && (
        <Confirm
          title={t("Remove {{name}}?", { name: manifest.name })}
          text={t("Its data is deleted. A final backup is kept.")}
          action={t("Remove")}
          isDanger
          busy={busy}
          onClose={() => setAsking(undefined)}
          onConfirm={() => void remove()}
        />
      )}
      {asking === "lose" && (
        <Confirm
          title={t("Remove without backup?")}
          text={t("The final backup failed. The data will be lost.")}
          action={t("Remove anyway")}
          isDanger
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
    [t("Memory"), numbers.memory ? sizeOf(numbers.memory) : "–"],
    [t("Processor"), wordsFor(numbers.processor * 100, { unit: "%" })],
    [t("Requests"), wordsFor(numbers.acts)],
    [t("Failed"), wordsFor(failed)],
    [t("Average answer"), numbers.acts ? wordsFor((numbers.seconds / numbers.acts) * 1000, { unit: "ms" }) : "–"],
    [t("Changes"), wordsFor(numbers.changes)],
    [t("Events"), wordsFor(numbers.events)],
    [t("Starts"), wordsFor(numbers.starts)],
    ...Object.entries(numbers.own).map(([name, value]): [string, string] => [labelOf(name), wordsFor(value)]),
  ];
  return (
    <details>
      <summary className="line">{t("Numbers")}</summary>
      <dl className="px-4 pb-2.5 text-sm *:flex *:justify-between *:gap-4 *:py-1.5 *:text-left">
        {facts.map(([name, value]) => (
          <div key={name}>
            <dt className="text-soft">{name}</dt>
            <dd className="flex-none tabular-nums">{value}</dd>
          </div>
        ))}
      </dl>
    </details>
  );
}

const LOGGED = "data-[level=error]:*:[span]:text-signal data-[level=warn]:*:[span]:text-signal";

function Lines({ path }: { path: string }) {
  const [isOpen, setOpen] = useState(false);
  const { value: lines, problem } = useLoad<LogEntry[]>(isOpen ? `${path}/lines` : null, REFRESH_MS);
  return (
    <details onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary className="line">{t("Log")}</summary>
      {!lines && <Skeleton problem={problem} rows={3} />}
      <ol className="max-h-80 overflow-auto overscroll-contain px-4 pb-2.5 text-sm *:flex *:justify-between *:gap-4 *:py-1.5 *:text-left">
        {lines?.toReversed().map((line, at) => (
          <li className={LOGGED} key={`${line.at}${at}`} data-level={line.level.toLowerCase()}>
            <span className="wrap-anywhere">{line.text}</span>
            <time className="flex-none text-soft tabular-nums" dateTime={line.at}>{timeOf(line.at)}</time>
          </li>
        ))}
      </ol>
    </details>
  );
}

function Spans({ path }: { path: string }) {
  const [isOpen, setOpen] = useState(false);
  const { value: spans, problem } = useLoad<Span[]>(isOpen ? `${path}/spans` : null, REFRESH_MS);
  return (
    <details onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary className="line">{t("Requests")}</summary>
      {!spans && <Skeleton problem={problem} rows={3} />}
      <ol className="max-h-80 overflow-auto overscroll-contain px-4 pb-2.5 text-sm *:flex *:justify-between *:gap-4 *:py-1.5 *:text-left">
        {spans?.map((span, at) => (
          <li className={LOGGED} key={`${span.trace}${span.hop}${at}`} data-level={span.outcome === "done" ? "info" : "warn"}>
            <span className="wrap-anywhere">
              {span.by}: {span.thing}, {labelOf(span.what)}. {labelOf(span.outcome)}, {wordsFor(span.millis, { unit: "ms" })}
              {span.hop > 0 && `, ${span.hop + 1} / ${span.trace.slice(0, 6)}`}
            </span>
            <time className="flex-none text-soft tabular-nums" dateTime={span.at}>{timeOf(span.at)}</time>
          </li>
        ))}
      </ol>
    </details>
  );
}
