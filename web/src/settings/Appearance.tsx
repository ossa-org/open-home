import { ask } from "../api";
import { useWork } from "../hooks";
import { t, word } from "../i18n";
import { change, MODES, paint, THEMES, useLook, type Look } from "../look";
import { tellProblem } from "../Toasts";
import { Group } from "./Group";
import { tabs } from "../styles";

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
      <div className={`${tabs} mx-auto mt-4 w-[calc(100%-32px)]`} role="group" aria-label={t("Appearance")}>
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
      <div className="grid grid-cols-[repeat(3,1fr)] gap-x-2 gap-y-3 p-4">
        {Object.entries(THEMES).map(([id, theme]) => (
          <button
            key={id}
            type="button"
            className="group grid min-w-0 justify-items-center gap-2 rounded-xl text-md text-soft aria-pressed:font-medium aria-pressed:text-normal"
            aria-pressed={look.theme === id}
            onClick={() => void choose({ ...look, theme: id })}
          >
            <span className="grid h-19 w-full grid-cols-[26%_1fr] overflow-hidden rounded-lg bg-paper outline-1 outline-line before:bg-side group-hover:outline-off group-aria-pressed:outline-2 group-aria-pressed:outline-offset-2 group-aria-pressed:outline-accent" style={paint(theme)}>
              <span className="grid grid-cols-[1fr_1fr] content-center gap-1.5 p-2.5 *:h-5.5 *:rounded-[6px] *:bg-tile *:last:bg-accent">
                <span />
                <span />
                <span />
                <span />
              </span>
            </span>
            {theme.name}
          </button>
        ))}
      </div>
    </Group>
  );
}
