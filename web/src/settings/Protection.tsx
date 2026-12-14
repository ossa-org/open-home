import { useState } from "react";
import { toast } from "sonner";
import { ask } from "../api";
import { addPasskey, canUsePasskeys } from "../door/passkeys";
import { useLoad, useWork } from "../hooks";
import { t } from "../i18n";
import { Skeleton } from "../Skeleton";
import { tellProblem } from "../Toasts";
import type { Me, Passkey, Protection as State } from "../types";
import { Group } from "./Group";
import { PasswordCheck } from "./PasswordCheck";
import { PasswordDialog } from "./PasswordDialog";
import { RecoveryCodes } from "./RecoveryCodes";
import { TwoStepDialog } from "./TwoStepDialog";
import { dayOf } from "./words";

type Open = "password" | "turn on" | "turn off" | "codes" | "passkey" | Passkey;

/** How somebody signs in: the password, the second step and passkeys. */
export function Protection({ me }: { me: Me }) {
  const { value, problem } = useLoad<State>("protection");
  const [open, setOpen] = useState<Open>();
  const [codes, setCodes] = useState<string[]>();
  const { busy, run } = useWork(tellProblem);
  const close = () => setOpen(undefined);
  const finish = (words: string) => {
    close();
    toast.success(words);
  };

  return (
    <Group title={t("Sign-in")}>
      <button type="button" className="line line-open" onClick={() => setOpen("password")}>
        <strong>{t("Password")}</strong>
        {me.weak ? (
          <span className="status" data-tone="warning">
            {t("Easy to guess")}
          </span>
        ) : (
          <span />
        )}
      </button>
      {!value && <Skeleton problem={problem} rows={2} />}
      {value && (
        <button type="button" className="line line-open" onClick={() => setOpen(value.asksForCode ? "turn off" : "turn on")}>
          <strong>{t("Two-step sign-in")}</strong>
          <span className="status" data-tone={value.asksForCode ? "ready" : "off"}>
            {value.asksForCode ? t("On") : t("Off")}
          </span>
        </button>
      )}
      {value?.asksForCode && (
        <button type="button" className="line line-open" onClick={() => setOpen("codes")}>
          <strong>{t("Recovery codes")}</strong>
          <span>{value.codesLeft}</span>
        </button>
      )}
      {value?.passkeys.map((passkey) => (
        <button key={passkey.id} type="button" className="line line-open" onClick={() => setOpen(passkey)}>
          <span className="line-text">
            <strong>{t("Passkey on {{name}}", { name: passkey.name })}</strong>
            <span>{passkey.host}</span>
          </span>
          <span>{dayOf(passkey.added)}</span>
        </button>
      ))}
      {value && !canUsePasskeys() && (
        <div className="line">
          <strong>{t("Passkeys")}</strong>
          <span>{t("Need a domain")}</span>
        </div>
      )}
      {value && value.otherSessions > 0 && (
        <button
          type="button"
          className="line line-action"
          disabled={busy}
          onClick={() =>
            void run(() => ask("DELETE", "session/others")).then((done) => done && finish(t("Other devices signed out")))
          }
        >
          {t("Sign out other devices")}
        </button>
      )}
      {value && canUsePasskeys() && (
        <button type="button" className="line line-action" onClick={() => setOpen("passkey")}>
          {t("Add passkey")}
        </button>
      )}
      {open === "password" && (
        <PasswordDialog name={me.name} onClose={close} onDone={() => finish(t("Password changed"))} />
      )}
      {open === "turn on" && <TwoStepDialog name={me.name} onClose={close} />}
      {open === "turn off" && (
        <PasswordCheck
          title={t("Two-step sign-in")}
          action={t("Turn off")}
          isDanger
          name={me.name}
          onClose={close}
          onCheck={async (password) => {
            await ask("DELETE", "protection/codes", { password });
            close();
          }}
        />
      )}
      {open === "codes" && (
        <PasswordCheck
          title={t("New recovery codes")}
          action={t("Create")}
          name={me.name}
          onClose={close}
          onCheck={async (password) => {
            setCodes(await ask<string[]>("POST", "protection/recovery", { password }));
            close();
          }}
        />
      )}
      {codes && <RecoveryCodes codes={codes} onClose={() => setCodes(undefined)} />}
      {open === "passkey" && (
        <PasswordCheck
          title={t("Add passkey")}
          action={t("Continue")}
          name={me.name}
          onClose={close}
          onCheck={async (password) => {
            if (await addPasskey(password)) {
              finish(t("Passkey added"));
            }
          }}
        />
      )}
      {typeof open === "object" && (
        <PasswordCheck
          title={t("Remove {{name}}?", { name: t("Passkey on {{name}}", { name: open.name }) })}
          text={t("It no longer signs in here. Delete it on the device too.")}
          action={t("Remove")}
          isDanger
          name={me.name}
          onClose={close}
          onCheck={async (password) => {
            await ask("DELETE", `protection/passkeys/${open.id}`, { password });
            close();
          }}
        />
      )}
    </Group>
  );
}
