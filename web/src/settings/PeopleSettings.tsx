import { useState, type FormEvent } from "react";
import { ask } from "../api";
import { Confirm, Dialog } from "../Dialog";
import { useLoad, useWork } from "../hooks";
import type { Me, Person, Role } from "../types";
import { Group } from "./Group";
import { RoleDialog } from "./RoleDialog";

const ADMINISTRATOR = "administrator";

export function PeopleSettings({ me }: { me: Me }) {
  const { value: people, reload } = useLoad<Person[]>("people");
  const { value: roles, reload: reloadRoles } = useLoad<Role[]>("roles");
  const [isAdding, setAdding] = useState(false);
  const [person, setPerson] = useState<Person>();
  const [role, setRole] = useState<Role | "new">();
  const nameOf = (id: string) => roles?.find((one) => one.id === id)?.name ?? "";

  return (
    <>
      <Group title="People">
        {people?.map((one) => (
          <button key={one.id} type="button" className="line line-open" onClick={() => setPerson(one)}>
            <strong>{one.name}</strong>
            <span>{nameOf(one.role)}</span>
          </button>
        ))}
        <button type="button" className="line line-action" onClick={() => setAdding(true)}>
          Add person
        </button>
      </Group>
      <Group title="Roles">
        {roles?.map((one) =>
          one.id === ADMINISTRATOR ? (
            <div key={one.id} className="line">
              <strong>{one.name}</strong>
              <span>Full access</span>
            </div>
          ) : (
            <button key={one.id} type="button" className="line line-open" onClick={() => setRole(one)}>
              <strong>{one.name}</strong>
              <span>{one.grants.length === 1 ? "1 rule" : `${one.grants.length} rules`}</span>
            </button>
          ),
        )}
        <button type="button" className="line line-action" onClick={() => setRole("new")}>
          Add role
        </button>
      </Group>
      {isAdding && roles && (
        <AddPerson
          roles={roles}
          onClose={() => {
            setAdding(false);
            void reload();
          }}
        />
      )}
      {person && roles && (
        <PersonDialog
          person={person}
          roles={roles}
          isMe={person.id === me.id}
          onClose={() => {
            setPerson(undefined);
            void reload();
          }}
        />
      )}
      {role && (
        <RoleDialog
          role={role === "new" ? undefined : role}
          onClose={() => {
            setRole(undefined);
            void reloadRoles();
          }}
        />
      )}
    </>
  );
}

function AddPerson({ roles, onClose }: { roles: Role[]; onClose: () => void }) {
  const [name, setName] = useState("");
  const [password, setPassword] = useState("");
  const [role, setRole] = useState(roles.find((one) => one.id !== ADMINISTRATOR)?.id ?? ADMINISTRATOR);
  const { busy, problem, run } = useWork();

  const add = async (event: FormEvent) => {
    event.preventDefault();
    if (await run(() => ask("POST", "people", { name, password, role }))) {
      onClose();
    }
  };

  return (
    <Dialog label="Add person" onClose={onClose}>
      <form className="dialog-form" onSubmit={(event) => void add(event)}>
        <h2>Add person</h2>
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
          type="password"
          aria-label="Password"
          placeholder="Password"
          autoComplete="new-password"
          required
          minLength={8}
          value={password}
          onChange={(event) => setPassword(event.target.value)}
        />
        <div className="rows">
          <label className="row">
            <span>Role</span>
            <select value={role} onChange={(event) => setRole(event.target.value)}>
              {roles.map((one) => (
                <option key={one.id} value={one.id}>
                  {one.name}
                </option>
              ))}
            </select>
          </label>
        </div>
        <p className="problem" role="alert">
          {problem}
        </p>
        <div className="dialog-actions">
          <button type="button" className="push" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="push push-main" disabled={busy}>
            Add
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
  const { busy, problem, run } = useWork();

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

  if (isRemoving) {
    return (
      <Confirm
        title={`Remove ${person.name}?`}
        text="This account and its dashboards are deleted."
        action="Remove"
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
      <form className="dialog-form" onSubmit={(event) => void save(event)}>
        <h2>{person.name}</h2>
        <div className="rows">
          <label className="row">
            <span>Role</span>
            <select value={role} onChange={(event) => setRole(event.target.value)}>
              {roles.map((one) => (
                <option key={one.id} value={one.id}>
                  {one.name}
                </option>
              ))}
            </select>
          </label>
        </div>
        <input
          className="field"
          type="password"
          aria-label="New password"
          placeholder="New password"
          autoComplete="new-password"
          minLength={8}
          value={password}
          onChange={(event) => setPassword(event.target.value)}
        />
        <p className="problem" role="alert">
          {problem}
        </p>
        <div className="dialog-actions">
          <button type="button" className="push" disabled={isMe} onClick={() => setRemoving(true)}>
            Remove
          </button>
          <button type="submit" className="push push-main" disabled={busy}>
            Save
          </button>
        </div>
      </form>
    </Dialog>
  );
}
