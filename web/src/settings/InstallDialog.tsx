import { useState } from "react";
import { Dialog } from "../Dialog";
import { useLoad, useWork } from "../hooks";
import { go } from "../router";
import { Skeleton } from "../Skeleton";
import type { Choices, Found, Places } from "../types";
import { ChoiceRows } from "./ChoiceRows";
import { everyOf } from "./grants";
import { install } from "./install";
import { LEVEL } from "./words";
import { t } from "../i18n";
import { ending, plate, problemText, push } from "../styles";

const FIRST: Choices = {
  database: "open-home",
  backupPlace: "open-home",
  backupEvery: "day",
  backupsKept: 14,
};

/** What a package holds and asks for, before anything of it runs. */
export function InstallDialog({ found, onClose }: { found: Found; onClose: () => void }) {
  const { manifest, installed } = found;
  const { value: places, problem: missing } = useLoad<Places>("places");
  const [choices, setChoices] = useState(FIRST);
  const { busy, problem, run } = useWork();

  const start = () =>
    run(async () => {
      await install(found, choices);
      onClose();
      go(`/settings/plugins/${manifest.id}`);
    });

  return (
    <Dialog label={manifest.name} onClose={busy ? () => {} : onClose}>
      <h2>{manifest.name}</h2>
      <p>{installed && installed !== manifest.version ? `${installed} → ${manifest.version}` : t("Version {{version}}", { version: manifest.version })}</p>
      {manifest.description && <p>{manifest.description}</p>}
      {!installed &&
        (places ? (
          <ChoiceRows places={places} choices={choices} onChange={setChoices} disabled={busy} />
        ) : (
          <div className={plate}>
            <Skeleton problem={missing} rows={4} />
          </div>
        ))}
      {manifest.uses.length > 0 && (
        <div className={plate}>
          {manifest.uses.map(({ is, level }) => (
            <div key={is} className="row">
              <span>{everyOf(is)}</span>
              <output>{t(LEVEL.find(([id]) => id === level)?.[1] ?? "")}</output>
            </div>
          ))}
        </div>
      )}
      <p>{t("Plugins run on this machine and can reach your network.")}</p>
      <p className={problemText} role="alert">
        {problem}
      </p>
      <div className={ending}>
        <button type="button" className={push()} disabled={busy} onClick={onClose}>
          {t("Cancel")}
        </button>
        <button type="button" className={push("main")} disabled={busy} onClick={() => void start()}>
          {busy ? (installed ? t("Updating") : t("Installing")) : installed ? t("Update") : t("Install")}
        </button>
      </div>
    </Dialog>
  );
}
