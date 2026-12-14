import { useState, type FormEvent } from "react";
import { toast } from "sonner";
import { ask, upload } from "../api";
import { Confirm, Dialog } from "../Dialog";
import { useLoad, useWork } from "../hooks";
import { Skeleton } from "../Skeleton";
import type { Place, Places } from "../types";
import { CertificateGroup } from "./CertificateGroup";
import { FileButton } from "./FileButton";
import { tellProblem } from "../Toasts";
import { Group } from "./Group";
import { t, word } from "../i18n";
import { ending, field, form, problemText, push, tabs } from "../styles";

const OWN = "open-home";

const KINDS: Record<string, { name: string; example: string }> = {
  sqlite: { name: "SQLite", example: "/data/plugins.sqlite3" },
  postgres: { name: "Postgres", example: "postgres://user:password@host/database" },
  folder: { name: word("Folder"), example: "/backups" },
};

type Shelf = {
  path: "databases" | "backup-places";
  title: string;
  add: string;
  places: Place[];
  kinds: string[];
};

const kindOf = (place: Place) => t(KINDS[place.kind]?.name ?? place.kind);

/** Where data and backups can go. Each plugin chooses one of each. */
export function StorageSettings() {
  const { value: places, problem: missing } = useLoad<Places>("places");
  const [adding, setAdding] = useState<Shelf>();
  const [removing, setRemoving] = useState<{ shelf: Shelf; place: Place }>();
  const { busy, run } = useWork(tellProblem);
  const shelves: Shelf[] = [
    {
      path: "databases",
      title: t("Databases"),
      add: t("Add database"),
      places: places?.databases ?? [],
      kinds: places?.kindsOfDatabases ?? [],
    },
    {
      path: "backup-places",
      title: t("Backup locations"),
      add: t("Add location"),
      places: places?.backupPlaces ?? [],
      kinds: places?.kindsOfBackupPlaces ?? [],
    },
  ];

  return (
    <>
      {shelves.map((shelf) => (
        <Group key={shelf.path} title={shelf.title}>
          {!places && <Skeleton problem={missing} />}
          {shelf.places.map((place) =>
            place.id === OWN ? (
              <div key={place.id} className="line">
                <strong>{place.name}</strong>
                <span>{kindOf(place)}</span>
              </div>
            ) : (
              <button
                key={place.id}
                type="button"
                className="line line-open"
                disabled={busy}
                onClick={() => setRemoving({ shelf, place })}
              >
                <strong>{place.name}</strong>
                <span>{kindOf(place)}</span>
              </button>
            ),
          )}
          <button type="button" className="line line-action" disabled={!places} onClick={() => setAdding(shelf)}>
            {shelf.add}
          </button>
        </Group>
      ))}
      <CertificateGroup />
      <Group title={t("People and dashboards")}>
        <div className="line-pair">
          <FileButton
            className="line line-action"
            accept=".openhome,application/json"
            disabled={busy}
            onFile={(file) => {
              void run(() => upload("archive", file)).then((done) => done && toast.success(t("Imported")));
            }}
          >
            {t("Import")}
          </FileButton>
          <a className="line line-action" href="/api/archive" download>
            {t("Export")}
          </a>
        </div>
      </Group>
      {removing && (
        <Confirm
          title={removing.place.name}
          text={t("Stored data is not deleted.")}
          action={t("Remove")}
          isDanger
          busy={busy}
          onClose={() => setRemoving(undefined)}
          onConfirm={() =>
            void run(() => ask("DELETE", `${removing.shelf.path}/${removing.place.id}`)).then(() =>
              setRemoving(undefined),
            )
          }
        />
      )}
      {adding && (
        <AddPlace
          shelf={adding}
          onClose={() => setAdding(undefined)}
        />
      )}
    </>
  );
}

function AddPlace({ shelf, onClose }: { shelf: Shelf; onClose: () => void }) {
  const [name, setName] = useState("");
  const [kind, setKind] = useState(shelf.kinds.at(-1) ?? "");
  const [address, setAddress] = useState("");
  const { busy, problem, run } = useWork();

  const add = async (event: FormEvent) => {
    event.preventDefault();
    if (await run(() => ask("POST", shelf.path, { name, kind, address }))) {
      onClose();
    }
  };

  return (
    <Dialog label={shelf.add} onClose={onClose}>
      <form className={form} onSubmit={(event) => void add(event)}>
        <h2>{shelf.add}</h2>
        {shelf.kinds.length > 1 && (
          <div className={`${tabs} w-full`} role="group" aria-label={t("Kind")}>
            {shelf.kinds.map((one) => (
              <button key={one} type="button" aria-pressed={one === kind} onClick={() => setKind(one)}>
                {t(KINDS[one]?.name ?? one)}
              </button>
            ))}
          </div>
        )}
        <input
          className={field}
          aria-label={t("Name")}
          placeholder={t("Name")}
          autoComplete="off"
          required
          maxLength={40}
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
        <input
          className={field}
          aria-label={t("Address")}
          placeholder={KINDS[kind]?.example}
          autoComplete="off"
          autoCapitalize="none"
          autoCorrect="off"
          spellCheck={false}
          required
          value={address}
          onChange={(event) => setAddress(event.target.value)}
        />
        <p className={problemText} role="alert">
          {problem}
        </p>
        <div className={ending}>
          <button type="button" className={push()} onClick={onClose}>
            {t("Cancel")}
          </button>
          <button type="submit" className={push("main")} disabled={busy}>
            {busy ? t("Trying") : t("Add")}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
