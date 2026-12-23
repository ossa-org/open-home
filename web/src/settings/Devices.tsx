import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { ask } from "../api";
import { Confirm } from "../Dialog";
import { useLoad, useWork } from "../hooks";
import { heard, t } from "../i18n";
import { Skeleton } from "../Skeleton";
import type { Device, Me } from "../types";
import { AddDevice } from "./AddDevice";
import { Group } from "./Group";
import { LEVEL, sinceOf } from "./words";

const MOST = 20;

const levelOf = (device: Device) => t(LEVEL.find(([level]) => level === device.level)?.[1] ?? device.level);

/** The devices of a person, which are not browsers: when they were last used, and a way to remove them. */
export function Devices({ me }: { me: Me }) {
  const { value, problem } = useLoad<Device[]>("devices");
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<Device>();
  const { busy, problem: refused, run, clear } = useWork();
  const action = useRef<HTMLButtonElement>(null);
  const removed = useRef<string | undefined>(undefined);

  useEffect(() => {
    if (removed.current && !value?.some((one) => one.id === removed.current)) {
      removed.current = undefined;
      action.current?.focus();
    }
  }, [value]);

  const close = () => {
    setRemoving(undefined);
    clear();
  };

  return (
    <Group title={t("Devices")}>
      {!value && <Skeleton problem={problem} rows={2} isTall />}
      {value?.map((device) => (
        <button key={device.id} type="button" className="line line-open" onClick={() => setRemoving(device)}>
          <span className="line-text">
            <strong className="truncate" title={device.name}>{device.name}</strong>
            <span>{levelOf(device)}</span>
          </span>
          <span>{sinceOf(device.used)}</span>
        </button>
      ))}
      {value && value.length < MOST && (
        <button ref={action} type="button" className="line line-action" onClick={() => setAdding(true)}>
          {t("Add device")}
        </button>
      )}
      {value && value.length >= MOST && (
        <p className="line justify-center text-center text-soft">{heard("A person can have 20 devices")}</p>
      )}
      {adding && (
        <AddDevice
          name={me.name}
          onClose={() => setAdding(false)}
          onDone={(added) => {
            setAdding(false);
            toast.success(t("{{name}} added", { name: added }));
          }}
        />
      )}
      {removing && (
        <Confirm
          title={t("Remove {{name}}?", { name: removing.name })}
          text={t("It can no longer connect.")}
          action={t("Remove")}
          isDanger
          busy={busy}
          problem={refused}
          onClose={close}
          onConfirm={() =>
            void run(async () => {
              await ask("DELETE", `devices/${removing.id}`);
              removed.current = removing.id;
              close();
            })
          }
        />
      )}
    </Group>
  );
}
