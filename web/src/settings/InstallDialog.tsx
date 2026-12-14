import { useState } from "react";
import { Dialog } from "../Dialog";
import { useLoad, useWork } from "../hooks";
import { go } from "../router";
import { labelOf } from "../things/describe";
import type { Choices, Found, Places } from "../types";
import { ChoiceRows } from "./ChoiceRows";
import { install } from "./install";
import { LEVEL } from "./words";

const FIRST: Choices = {
  database: "open-home",
  backupPlace: "open-home",
  backupEvery: "day",
  backupsKept: 14,
};

/** What a package holds and asks for, before anything of it runs. */
export function InstallDialog({ found, onClose }: { found: Found; onClose: () => void }) {
  const { manifest, installed } = found;
  const { value: places } = useLoad<Places>("places");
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
      <p>{installed ? `Version ${installed} to ${manifest.version}` : `Version ${manifest.version}`}</p>
      {manifest.description && <p>{manifest.description}</p>}
      {!installed && places && <ChoiceRows places={places} choices={choices} onChange={setChoices} disabled={busy} />}
      {manifest.uses.length > 0 && (
        <div className="rows">
          {manifest.uses.map(({ is, level }) => (
            <div key={is} className="row">
              <span>Every {labelOf(is).toLowerCase()}</span>
              <output>{LEVEL.find(([id]) => id === level)?.[1]}</output>
            </div>
          ))}
        </div>
      )}
      <p>Plugins run on this machine and can reach your network.</p>
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-actions">
        <button type="button" className="push" disabled={busy} onClick={onClose}>
          Cancel
        </button>
        <button type="button" className="push push-main" disabled={busy} onClick={() => void start()}>
          {busy ? (installed ? "Updating" : "Installing") : installed ? "Update" : "Install"}
        </button>
      </div>
    </Dialog>
  );
}
