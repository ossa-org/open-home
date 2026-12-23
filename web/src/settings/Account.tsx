import { ask } from "../api";
import { DEGREES, measureIn, useDegrees, type Degrees } from "../degrees";
import { LanguageSelect } from "../LanguageSelect";
import { useWork } from "../hooks";
import { go } from "../router";
import type { Me } from "../types";
import { tellProblem } from "../Toasts";
import { Appearance } from "./Appearance";
import { Devices } from "./Devices";
import { Group } from "./Group";
import { Protection } from "./Protection";
import { speak, t, type Language } from "../i18n";

type AccountProps = { me: Me; version: string };

export function Account({ me, version }: AccountProps) {
  const { busy, run } = useWork(tellProblem);

  const choose = (next: Language) =>
    void run(async () => {
      await ask("PUT", "language", { language: next });
      await speak(next);
    });

  const used = useDegrees();
  const measure = (next: Degrees) =>
    void run(async () => {
      await ask("PUT", "degrees", { degrees: next });
      measureIn(next);
    });

  const leave = () =>
    run(async () => {
      await ask("DELETE", "session");
      go("/", true);
    });

  return (
    <>
      <Group>
        <div className="line">
          <strong>{t("Name")}</strong>
          <span>{me.name}</span>
        </div>
        <div className="line">
          <strong>{t("Language")}</strong>
          <LanguageSelect disabled={busy} onChange={choose} />
        </div>
        <div className="line">
          <strong>{t("Temperature")}</strong>
          <select
            aria-label={t("Temperature")}
            value={used}
            disabled={busy}
            onChange={(event) => measure(event.target.value as Degrees)}
          >
            {Object.entries(DEGREES).map(([name, unit]) => (
              <option key={name} value={name}>
                {unit}
              </option>
            ))}
          </select>
        </div>
        <div className="line">
          <strong>Open Home</strong>
          <span>{version}</span>
        </div>
        <button type="button" className="line line-action" disabled={busy} onClick={() => void leave()}>
          {t("Sign out")}
        </button>
      </Group>
      <Protection me={me} />
      <Devices me={me} />
      <Appearance />
    </>
  );
}
