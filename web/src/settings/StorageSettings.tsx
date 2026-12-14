import { useState, type FormEvent } from "react";
import { ask, upload } from "../api";
import { Confirm, Dialog } from "../Dialog";
import { useLoad, useWork } from "../hooks";
import { Toast } from "../Toast";
import type { Place, Places } from "../types";
import { FileButton } from "./FileButton";
import { Group } from "./Group";

const OWN = "open-home";

const KINDS: Record<string, { name: string; example: string }> = {
  sqlite: { name: "SQLite", example: "/data/plugins.sqlite3" },
  postgres: { name: "Postgres", example: "postgres://user:password@host/database" },
  folder: { name: "Folder", example: "/backups" },
};

type Shelf = {
  path: "databases" | "backup-places";
  title: string;
  add: string;
  places: Place[];
  kinds: string[];
};

const kindOf = (place: Place) => KINDS[place.kind]?.name ?? place.kind;

/** Where data and backups can go. Each plugin chooses one of each. */
export function StorageSettings() {
  const { value: places, reload } = useLoad<Places>("places");
  const [adding, setAdding] = useState<Shelf>();
  const [removing, setRemoving] = useState<{ shelf: Shelf; place: Place }>();
  const [note, setNote] = useState<string>();
  const { busy, problem, run } = useWork();
  const shelves: Shelf[] = places
    ? [
        {
          path: "databases",
          title: "Databases",
          add: "Add database",
          places: places.databases,
          kinds: places.kindsOfDatabases,
        },
        {
          path: "backup-places",
          title: "Backup locations",
          add: "Add location",
          places: places.backupPlaces,
          kinds: places.kindsOfBackupPlaces,
        },
      ]
    : [];

  return (
    <>
      {shelves.map((shelf) => (
        <Group key={shelf.path} title={shelf.title}>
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
          <button type="button" className="line line-action" onClick={() => setAdding(shelf)}>
            {shelf.add}
          </button>
        </Group>
      ))}
      <Group title="People and dashboards">
        <div className="line-pair">
          <FileButton
            className="line line-action"
            accept=".openhome,application/json"
            disabled={busy}
            onFile={(file) => {
              setNote(undefined);
              void run(() => upload("archive", file)).then((done) => setNote(done ? "Imported" : undefined));
            }}
          >
            Import
          </FileButton>
          <a className="line line-action" href="/api/archive" download>
            Export
          </a>
        </div>
      </Group>
      <Toast text={problem ?? note} isProblem={problem !== undefined} />
      {removing && (
        <Confirm
          title={removing.place.name}
          text="Stored data is not deleted."
          action="Remove"
          busy={busy}
          onClose={() => setRemoving(undefined)}
          onConfirm={() =>
            void run(() => ask("DELETE", `${removing.shelf.path}/${removing.place.id}`)).then(() => {
              setRemoving(undefined);
              void reload();
            })
          }
        />
      )}
      {adding && (
        <AddPlace
          shelf={adding}
          onClose={() => {
            setAdding(undefined);
            void reload();
          }}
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
      <form className="dialog-form" onSubmit={(event) => void add(event)}>
        <h2>{shelf.add}</h2>
        {shelf.kinds.length > 1 && (
          <div className="tabs" role="group" aria-label="Kind">
            {shelf.kinds.map((one) => (
              <button key={one} type="button" aria-pressed={one === kind} onClick={() => setKind(one)}>
                {KINDS[one]?.name ?? one}
              </button>
            ))}
          </div>
        )}
        <input
          className="field"
          aria-label="Name"
          placeholder="Name"
          autoComplete="off"
          required
          maxLength={40}
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
        <input
          className="field"
          aria-label="Address"
          placeholder={KINDS[kind]?.example}
          autoComplete="off"
          autoCapitalize="none"
          autoCorrect="off"
          spellCheck={false}
          required
          value={address}
          onChange={(event) => setAddress(event.target.value)}
        />
        <p className="problem" role="alert">
          {problem}
        </p>
        <div className="dialog-actions">
          <button type="button" className="push" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="push push-main" disabled={busy}>
            {busy ? "Trying" : "Add"}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
