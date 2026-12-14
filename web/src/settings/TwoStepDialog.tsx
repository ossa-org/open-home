import { useState, type FormEvent } from "react";
import { encode } from "uqr";
import { ask } from "../api";
import { Dialog } from "../Dialog";
import { CodeField } from "../door/CodeField";
import { useWork } from "../hooks";
import { t } from "../i18n";
import { PasswordCheck } from "./PasswordCheck";
import { RecoveryCodes } from "./RecoveryCodes";
import { ending, form, problemText, push } from "../styles";

type Setup = { pass: string; secret: string; address: string };

/** Switches two-step sign-in on: the password, a code from the app, and the codes to keep. */
export function TwoStepDialog({ name, onClose }: { name: string; onClose: () => void }) {
  const [setup, setSetup] = useState<Setup>();
  const [codes, setCodes] = useState<string[]>();

  if (codes) {
    return <RecoveryCodes codes={codes} onClose={onClose} />;
  }
  if (!setup) {
    return (
      <PasswordCheck
        title={t("Two-step sign-in")}
        action={t("Continue")}
        name={name}
        onCheck={async (password) => setSetup(await ask<Setup>("POST", "protection/codes", { password }))}
        onClose={onClose}
      />
    );
  }
  return <FirstCode setup={setup} onDone={setCodes} onClose={onClose} />;
}

type FirstCodeProps = { setup: Setup; onDone: (codes: string[]) => void; onClose: () => void };

function FirstCode({ setup, onDone, onClose }: FirstCodeProps) {
  const [code, setCode] = useState("");
  const { busy, problem, run, clear } = useWork();

  const check = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => onDone(await ask<string[]>("PUT", "protection/codes", { pass: setup.pass, code })));
  };

  return (
    <Dialog label={t("Two-step sign-in")} onClose={onClose}>
      <form className={form} onSubmit={check} onChange={clear}>
        <h2>{t("Two-step sign-in")}</h2>
        <p>{t("Scan this with an authenticator app")}</p>
        <Picture text={setup.address} />
        <code className="font-mono text-sm/normal select-all">{setup.secret.match(/.{1,4}/g)?.join(" ")}</code>
        <CodeField value={code} onChange={setCode} />
        <p className={problemText} role="alert">
          {problem}
        </p>
        <div className={ending}>
          <button type="button" className={push()} onClick={onClose}>
            {t("Cancel")}
          </button>
          <button type="submit" className={push("main")} disabled={busy}>
            {t("Turn on")}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

/** A QR code. It is dark on light in every theme, because cameras expect that. */
function Picture({ text }: { text: string }) {
  const { data, size } = encode(text, { ecc: "M", border: 3 });
  const path = data.flatMap((row, y) => row.map((isDark, x) => (isDark ? `M${x} ${y}h1v1h-1z` : ""))).join("");
  return (
    <svg className="w-49 rounded-lg bg-[#ffffff] fill-[#000000]" viewBox={`0 0 ${size} ${size}`} role="img" aria-label={t("QR code")} shapeRendering="crispEdges">
      <path d={path} />
    </svg>
  );
}
