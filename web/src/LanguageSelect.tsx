import { LANGUAGES, language, t, type Language } from "./i18n";

type LanguageSelectProps = { disabled?: boolean; onChange: (next: Language) => void };

/** Every language by its own name, so it is found also by who does not read the current one. */
export function LanguageSelect({ disabled, onChange }: LanguageSelectProps) {
  return (
    <select
      aria-label={t("Language")}
      value={language()}
      disabled={disabled}
      onChange={(event) => onChange(event.target.value as Language)}
    >
      {Object.entries(LANGUAGES).map(([tag, name]) => (
        <option key={tag} value={tag} lang={tag}>
          {name}
        </option>
      ))}
    </select>
  );
}
