import type { Choices, Every, Places } from "../types";
import { EVERY } from "./words";
import { t } from "../i18n";
import { plate } from "../styles";

type ChoiceRowsProps = {
  places: Places;
  choices: Choices;
  disabled?: boolean;
  onChange: (choices: Choices) => void;
};

/** Where a plugin keeps its data and its backups. */
export function ChoiceRows({ places, choices, disabled, onChange }: ChoiceRowsProps) {
  return (
    <div className={plate}>
      <label className="row">
        <span>{t("Database")}</span>
        <select
          disabled={disabled}
          value={choices.database}
          onChange={(event) => onChange({ ...choices, database: event.target.value })}
        >
          {places.databases.map((place) => (
            <option key={place.id} value={place.id}>
              {place.name}
            </option>
          ))}
        </select>
      </label>
      <label className="row">
        <span>{t("Backup location")}</span>
        <select
          disabled={disabled}
          value={choices.backupPlace}
          onChange={(event) => onChange({ ...choices, backupPlace: event.target.value })}
        >
          {places.backupPlaces.map((place) => (
            <option key={place.id} value={place.id}>
              {place.name}
            </option>
          ))}
        </select>
      </label>
      <label className="row">
        <span>{t("Schedule")}</span>
        <select
          disabled={disabled}
          value={choices.backupEvery}
          onChange={(event) => onChange({ ...choices, backupEvery: event.target.value as Every })}
        >
          {EVERY.map(([every, name]) => (
            <option key={every} value={every}>
              {t(name)}
            </option>
          ))}
        </select>
      </label>
      <label className="row">
        <span>{t("Keep")}</span>
        <select
          disabled={disabled}
          value={choices.backupsKept}
          onChange={(event) => onChange({ ...choices, backupsKept: Number(event.target.value) })}
        >
          {[...new Set([3, 7, 14, 30, 90, 365, choices.backupsKept])]
            .sort((left, right) => left - right)
            .map((count) => (
              <option key={count} value={count}>
                {t("{{count}} backups", { count })}
              </option>
            ))}
        </select>
      </label>
    </div>
  );
}
