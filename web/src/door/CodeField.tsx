import { useState } from "react";
import { t } from "../i18n";
import { field } from "../styles";

type CodeFieldProps = { value: string; isRecovery?: boolean; onChange: (code: string) => void };

/** A field for the six digits of an app, or for a recovery code. */
export function CodeField({ value, isRecovery = false, onChange }: CodeFieldProps) {
  const label = isRecovery ? t("Recovery code") : t("Code from the app");
  return (
    <input
      key={label}
      className={`${field} tracking-[0.12em] tabular-nums`}
      name="code"
      aria-label={label}
      placeholder={isRecovery ? "xxxx-xxxx-xxxx-xxxx" : "000000"}
      autoComplete={isRecovery ? "off" : "one-time-code"}
      inputMode={isRecovery ? "text" : "numeric"}
      autoCapitalize="none"
      spellCheck={false}
      required
      autoFocus
      maxLength={isRecovery ? 24 : 7}
      value={value}
      onChange={(event) => onChange(event.target.value)}
    />
  );
}

/** Whether a recovery code is typed, with what is typed. */
export function useCode() {
  const [code, setCode] = useState("");
  const [isRecovery, setRecovery] = useState(false);
  const swap = () => {
    setCode("");
    setRecovery(!isRecovery);
  };
  return { code, setCode, isRecovery, swap };
}
