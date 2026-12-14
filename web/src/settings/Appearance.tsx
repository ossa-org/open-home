import { ask } from "../api";
import { useWork } from "../hooks";
import { t, word } from "../i18n";
import { change, MODES, paint, THEMES, useLook, type Look } from "../look";
import { tellProblem } from "../Toasts";
import { Group } from "./Group";

const NAMES = { system: word("System"), light: word("Light|mode"), dark: word("Dark") };

/** Light or dark, and the colours. A choice is worn at once and kept with the person. */
export function Appearance() {
  const look = useLook();
  const { run } = useWork(tellProblem);

  const choose = async (next: Look) => {
    change(next);
    if (!(await run(() => ask("PUT", "look", next)))) {
      change(look);
    }
  };

  return (
    <Group title={t("Appearance")}>
      <div className="tabs" role="group" aria-label={t("Appearance")}>
        {MODES.map((mode) => (
          <button
            key={mode}
            type="button"
            aria-pressed={look.mode === mode}
            onClick={() => void choose({ ...look, mode })}
          >
            {t(NAMES[mode])}
          </button>
        ))}
      </div>
      <div className="themes">
        {Object.entries(THEMES).map(([id, theme]) => (
          <button
            key={id}
            type="button"
            className="theme"
            aria-pressed={look.theme === id}
            onClick={() => void choose({ ...look, theme: id })}
          >
            <span className="theme-sample" style={paint(theme)}>
              <span className="theme-page">
                <span />
                <span />
                <span />
                <span className="theme-main" />
              </span>
            </span>
            {theme.name}
          </button>
        ))}
      </div>
    </Group>
  );
}
