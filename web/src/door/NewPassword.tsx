import { t } from "../i18n";
import { BARS, isEnough, LEAST_CHARS, useStrength } from "./strength";
import { field } from "../styles";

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
    <div className="grid w-full gap-2">
      <input
        className={field}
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
        className="group grid auto-cols-[1fr] grid-flow-col gap-1 px-3.5"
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
          <i
            key={at}
            className="h-1 rounded-[2px] bg-press transition-[background-color] data-[full=true]:bg-signal group-data-[enough=true]:data-[full=true]:bg-energy"
            data-full={at < bars}
          />
        ))}
      </div>
    </div>
  );
}
