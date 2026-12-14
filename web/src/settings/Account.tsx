import { ask } from "../api";
import { LanguageSelect } from "../LanguageSelect";
import { useWork } from "../hooks";
import { go } from "../router";
import type { Me } from "../types";
import { tellProblem } from "../Toasts";
import { Appearance } from "./Appearance";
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
          <strong>Open Home</strong>
          <span>{version}</span>
        </div>
        <button type="button" className="line line-action" disabled={busy} onClick={() => void leave()}>
          {t("Sign out")}
        </button>
      </Group>
      <Protection me={me} />
      <Appearance />
    </>
  );
}
