import { useState, type FormEvent } from "react";
import { toast } from "sonner";
import { ask } from "../api";
import { Confirm, Dialog } from "../Dialog";
import { useLoad, useWork } from "../hooks";
import { t } from "../i18n";
import { Skeleton } from "../Skeleton";
import { tellProblem } from "../Toasts";
import type { Certificate } from "../types";
import { FileButton } from "./FileButton";
import { Group } from "./Group";
import { dayOf } from "./words";
import { ending, form, plate, problemText, push } from "../styles";

const SOON_MS = 14 * 24 * 60 * 60 * 1000;

/** The certificate that the portal shows: the one it made, or the one an administrator brought. */
export function CertificateGroup() {
  const { value, problem } = useLoad<Certificate>("certificate");
  const [open, setOpen] = useState<"renew" | "replace">();
  const { busy, run } = useWork(tellProblem);
  const close = () => setOpen(undefined);
  const endsSoon = value !== undefined && value.until * 1000 < Date.now() + SOON_MS;

  const renew = () =>
    void run(() => ask("POST", "certificate")).then((done) => {
      close();
      if (done) {
        toast.success(t("Certificate renewed"));
      }
    });

  return (
    <Group title={t("Certificate")}>
      {!value && <Skeleton problem={problem} rows={3} />}
      {value && (
        <>
          <div className="line">
            <strong>{t("Issued by")}</strong>
            <span>{value.own ? t("You") : "Open Home"}</span>
          </div>
          <div className="line">
            <strong>{t("Key")}</strong>
            <span>{value.keys.join(", ")}</span>
          </div>
          <div className="line">
            <strong>{t("Valid until")}</strong>
            {endsSoon ? (
              <span className="status" data-tone="warning">
                {dayOf(value.until)}
              </span>
            ) : (
              <span>{dayOf(value.until)}</span>
            )}
          </div>
        </>
      )}
      <div className="line-pair">
        <button type="button" className="line line-action" disabled={!value || busy} onClick={() => setOpen("renew")}>
          {t("Renew")}
        </button>
        <button type="button" className="line line-action" disabled={!value} onClick={() => setOpen("replace")}>
          {t("Use your own")}
        </button>
      </div>
      {open === "renew" && (
        <Confirm
          title={t("Renew the certificate?")}
          text={value?.own ? t("Open Home makes one in place of yours.") : t("Open Home makes one with new keys.")}
          action={t("Renew")}
          busy={busy}
          onClose={close}
          onConfirm={renew}
        />
      )}
      {open === "replace" && <OwnCertificate onClose={close} />}
    </Group>
  );
}

function OwnCertificate({ onClose }: { onClose: () => void }) {
  const [chain, setChain] = useState<File>();
  const [key, setKey] = useState<File>();
  const { busy, problem, run, clear } = useWork();

  const replace = async (event: FormEvent) => {
    event.preventDefault();
    const work = async () => ask("PUT", "certificate", { chain: await chain?.text(), key: await key?.text() });
    if (await run(work)) {
      onClose();
      toast.success(t("Certificate replaced"));
    }
  };

  return (
    <Dialog label={t("Your certificate")} onClose={onClose}>
      <form className={form} onSubmit={(event) => void replace(event)} onChange={clear}>
        <h2>{t("Your certificate")}</h2>
        <div className={plate}>
          <FileButton className="flex min-h-11 cursor-pointer items-center justify-between gap-3 border-line px-3.5 py-2 not-first:border-t-[0.5px] *:[output]:min-w-0 *:[output]:truncate *:[output]:text-soft" accept=".pem,.crt,.cer" onFile={setChain}>
            {t("Certificate")}
            <output>{chain?.name ?? t("Choose a file")}</output>
          </FileButton>
          <FileButton className="flex min-h-11 cursor-pointer items-center justify-between gap-3 border-line px-3.5 py-2 not-first:border-t-[0.5px] *:[output]:min-w-0 *:[output]:truncate *:[output]:text-soft" accept=".pem,.key" onFile={setKey}>
            {t("Key")}
            <output>{key?.name ?? t("Choose a file")}</output>
          </FileButton>
        </div>
        <p className={problemText} role="alert">
          {problem}
        </p>
        <div className={ending}>
          <button type="button" className={push()} onClick={onClose}>
            {t("Cancel")}
          </button>
          <button type="submit" className={push("main")} disabled={busy || !chain || !key}>
            {t("Use")}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
