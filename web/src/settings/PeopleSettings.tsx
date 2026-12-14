import { useState, type FormEvent } from "react";
import { ask } from "../api";
import { Confirm, Dialog } from "../Dialog";
import { NewPassword } from "../door/NewPassword";
import { useLoad, useWork } from "../hooks";
import { Skeleton } from "../Skeleton";
import type { Me, Person, Role } from "../types";
import { Group } from "./Group";
import { RoleDialog } from "./RoleDialog";
import { roleName } from "./words";
import { t } from "../i18n";
import { ending, field, form, plate, problemText, push } from "../styles";

const ADMINISTRATOR = "administrator";

export function PeopleSettings({ me }: { me: Me }) {
  const { value: people, problem: noPeople } = useLoad<Person[]>("people");
  const { value: roles, problem: noRoles } = useLoad<Role[]>("roles");
  const [isAdding, setAdding] = useState(false);
  const [person, setPerson] = useState<Person>();
  const [role, setRole] = useState<Role | "new">();
  const nameOf = (id: string) => roles?.filter((one) => one.id === id).map(roleName)[0] ?? "";

  return (
    <>
      <Group title={t("People")}>
        {!people && <Skeleton problem={noPeople} />}
        {people?.map((one) => (
          <button key={one.id} type="button" className="line line-open" onClick={() => setPerson(one)}>
            <strong>{one.name}</strong>
            <span>{nameOf(one.role)}</span>
          </button>
        ))}
        <button type="button" className="line line-action" onClick={() => setAdding(true)}>
          {t("Add person")}
        </button>
      </Group>
      <Group title={t("Roles")}>
        {!roles && <Skeleton problem={noRoles} rows={3} />}
        {roles?.map((one) =>
          one.id === ADMINISTRATOR ? (
            <div key={one.id} className="line">
              <strong>{roleName(one)}</strong>
              <span>{t("Full access")}</span>
            </div>
          ) : (
            <button key={one.id} type="button" className="line line-open" onClick={() => setRole(one)}>
              <strong>{roleName(one)}</strong>
              <span>{t("{{count}} rules", { count: one.grants.length })}</span>
            </button>
          ),
        )}
        <button type="button" className="line line-action" onClick={() => setRole("new")}>
          {t("Add role")}
        </button>
      </Group>
      {isAdding && roles && (
        <AddPerson
          roles={roles}
          onClose={() => setAdding(false)}
        />
      )}
      {person && roles && (
        <PersonDialog
          person={person}
          roles={roles}
          isMe={person.id === me.id}
          onClose={() => setPerson(undefined)}
        />
      )}
      {role && (
        <RoleDialog
          role={role === "new" ? undefined : role}
          onClose={() => setRole(undefined)}
        />
      )}
    </>
  );
}

function AddPerson({ roles, onClose }: { roles: Role[]; onClose: () => void }) {
  const [name, setName] = useState("");
  const [password, setPassword] = useState("");
  const [role, setRole] = useState(roles.find((one) => one.id !== ADMINISTRATOR)?.id ?? ADMINISTRATOR);
  const { busy, problem, run, clear } = useWork();

  const add = async (event: FormEvent) => {
    event.preventDefault();
    if (await run(() => ask("POST", "people", { name, password, role }))) {
      onClose();
    }
  };

  return (
    <Dialog label={t("Add person")} onClose={onClose}>
      <form className={form} onSubmit={(event) => void add(event)} onChange={clear}>
        <h2>{t("Add person")}</h2>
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
        <NewPassword label={t("Password")} name={name} value={password} onChange={setPassword} />
        <div className={plate}>
          <label className="row">
            <span>{t("Role")}</span>
            <select value={role} onChange={(event) => setRole(event.target.value)}>
              {roles.map((one) => (
                <option key={one.id} value={one.id}>
                  {roleName(one)}
                </option>
              ))}
            </select>
          </label>
        </div>
        <p className={problemText} role="alert">
          {problem}
        </p>
        <div className={ending}>
          <button type="button" className={push()} onClick={onClose}>
            {t("Cancel")}
          </button>
          <button type="submit" className={push("main")} disabled={busy}>
            {t("Add")}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

type PersonDialogProps = { person: Person; roles: Role[]; isMe: boolean; onClose: () => void };

function PersonDialog({ person, roles, isMe, onClose }: PersonDialogProps) {
  const [password, setPassword] = useState("");
  const [role, setRole] = useState(person.role);
  const [isRemoving, setRemoving] = useState(false);
  const { busy, problem, run, clear } = useWork();

  const save = async (event: FormEvent) => {
    event.preventDefault();
    const done = await run(async () => {
      if (role !== person.role) {
        await ask("PUT", `people/${person.id}/role`, { role });
      }
      if (password) {
        await ask("PUT", `people/${person.id}/password`, { password });
      }
    });
    if (done) {
      onClose();
    }
  };

  const reset = async () => {
    if (await run(() => ask("DELETE", `people/${person.id}/protection`))) {
      onClose();
    }
  };

  if (isRemoving) {
    return (
      <Confirm
        title={t("Remove {{name}}?", { name: person.name })}
        text={t("This account and its dashboards are deleted.")}
        action={t("Remove")}
        isDanger
        busy={busy}
        problem={problem}
        onClose={() => setRemoving(false)}
        onConfirm={() =>
          void run(() => ask("DELETE", `people/${person.id}`)).then((done) => done && onClose())
        }
      />
    );
  }
  return (
    <Dialog label={person.name} onClose={onClose}>
      <form className={form} onSubmit={(event) => void save(event)} onChange={clear}>
        <h2>{person.name}</h2>
        <div className={plate}>
          <label className="row">
            <span>{t("Role")}</span>
            <select value={role} onChange={(event) => setRole(event.target.value)}>
              {roles.map((one) => (
                <option key={one.id} value={one.id}>
                  {roleName(one)}
                </option>
              ))}
            </select>
          </label>
          {person.guarded && (
            <div className="row">
              <span>{t("Two-step sign-in and passkeys")}</span>
              <button type="button" className="line-get" disabled={busy} onClick={() => void reset()}>
                {t("Reset")}
              </button>
            </div>
          )}
        </div>
        <NewPassword label={t("New password")} name={person.name} value={password} required={false} onChange={setPassword} />
        <p className={problemText} role="alert">
          {problem}
        </p>
        <div className={ending}>
          <button type="button" className={push("remove")} disabled={isMe} onClick={() => setRemoving(true)}>
            {t("Remove")}
          </button>
          <button type="submit" className={push("main")} disabled={busy}>
            {t("Save")}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
