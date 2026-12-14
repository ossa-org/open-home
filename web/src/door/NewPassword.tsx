import { t } from "../i18n";
import { BARS, isEnough, LEAST_CHARS, useStrength } from "./strength";

type NewPasswordProps = {
  label: string;
  name: string;
  value: string;
  required?: boolean;
  onChange: (password: string) => void;
};

/** A field for a password that does not exist yet, with how hard it is to guess below it. */
export function NewPassword({ label, name, value, required = true, onChange }: NewPasswordProps) {
  const bars = useStrength(value, name);
  const word = bars === 0 ? "" : !isEnough(bars) ? t("Easy to guess") : bars === BARS ? t("Strong") : t("Good");

  return (
    <div className="new-password">
      <input
        className="field"
        name="new-password"
        type="password"
        aria-label={label}
        placeholder={label}
        autoComplete="new-password"
        required={required}
        minLength={LEAST_CHARS}
        maxLength={200}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
      <div
        className="strength"
        role="meter"
        aria-label={t("Password strength")}
        aria-valuemin={0}
        aria-valuemax={BARS}
        aria-valuenow={bars}
        aria-valuetext={word || undefined}
        title={word || undefined}
        data-enough={isEnough(bars)}
      >
        {Array.from({ length: BARS }, (_, at) => (
          <i key={at} data-full={at < bars} />
        ))}
      </div>
    </div>
  );
}
