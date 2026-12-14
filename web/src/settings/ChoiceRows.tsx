import type { Choices, Every, Places } from "../types";
import { EVERY } from "./words";

type ChoiceRowsProps = {
  places: Places;
  choices: Choices;
  disabled?: boolean;
  onChange: (choices: Choices) => void;
};

/** Where a plugin keeps its data and its backups. */
export function ChoiceRows({ places, choices, disabled, onChange }: ChoiceRowsProps) {
  return (
    <div className="rows">
      <label className="row">
        <span>Database</span>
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
        <span>Backup location</span>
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
        <span>Schedule</span>
        <select
          disabled={disabled}
          value={choices.backupEvery}
          onChange={(event) => onChange({ ...choices, backupEvery: event.target.value as Every })}
        >
          {EVERY.map(([every, name]) => (
            <option key={every} value={every}>
              {name}
            </option>
          ))}
        </select>
      </label>
      <label className="row">
        <span>Keep</span>
        <select
          disabled={disabled}
          value={choices.backupsKept}
          onChange={(event) => onChange({ ...choices, backupsKept: Number(event.target.value) })}
        >
          {[...new Set([3, 7, 14, 30, 90, 365, choices.backupsKept])]
            .sort((left, right) => left - right)
            .map((count) => (
              <option key={count} value={count}>
                {count} backups
              </option>
            ))}
        </select>
      </label>
    </div>
  );
}
