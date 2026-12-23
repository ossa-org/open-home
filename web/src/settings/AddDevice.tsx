import { useEffect, useLayoutEffect, useRef, useState, type ChangeEvent, type FormEvent } from "react";
import { ask } from "../api";
import { Dialog } from "../Dialog";
import { useWork } from "../hooks";
import { heard, t } from "../i18n";
import { tellProblem } from "../Toasts";
import type { Device, Level } from "../types";
import { ending, field, form, push, tabs } from "../styles";
import { LEVEL } from "./words";

const SYMBOLS = 6;
const GROUP = 3;
const RENEW_MS = 60_000;

const LEVELS = LEVEL.filter(([level]) => level !== "manage");

const symbolsOf = (text: string) => text.replace(/[^0-9a-z]/gi, "").toUpperCase().slice(0, SYMBOLS);
const groupsOf = (symbols: string) => `${symbols.slice(0, GROUP)} ${symbols.slice(GROUP)}`.trim();
const caretOf = (symbols: number) => symbols + (symbols > GROUP ? 1 : 0);

/** Keeps adding open on the portal while the dialog is, and closes it when the dialog or the page goes. */
function useWindow() {
  const { run } = useWork(tellProblem);
  const quiet = useWork();
  const hold = useRef({ run, quiet });
  hold.current = { run, quiet };

  useEffect(() => {
    const open = () => void hold.current.run(() => ask("POST", "devices/window"));
    const leave = () => void fetch("/api/devices/window", { method: "DELETE", keepalive: true });
    open();
    const timer = window.setInterval(open, RENEW_MS);
    window.addEventListener("pagehide", leave);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("pagehide", leave);
      void hold.current.quiet.run(() => ask("DELETE", "devices/window"));
    };
  }, []);
}

type AddDeviceProps = { name: string; onClose: () => void; onDone: (name: string) => void };

/** Takes the six symbols that a device shows, and joins it to this person with the password. */
export function AddDevice({ name, onClose, onDone }: AddDeviceProps) {
  const [code, setCode] = useState("");
  const [level, setLevel] = useState<Level>("view");
  const [password, setPassword] = useState("");
  const { busy, problem, run, clear } = useWork();
  const codeField = useRef<HTMLInputElement>(null);
  const passwordField = useRef<HTMLInputElement>(null);
  const caret = useRef<number | undefined>(undefined);
  useWindow();

  useLayoutEffect(() => {
    if (caret.current !== undefined) {
      codeField.current?.setSelectionRange(caret.current, caret.current);
      caret.current = undefined;
    }
  }, [code]);

  useEffect(() => {
    if (problem) {
      (problem === heard("Wrong current password") ? passwordField : codeField).current?.focus();
    }
  }, [problem]);

  const type = (event: ChangeEvent<HTMLInputElement>) => {
    const { value, selectionStart } = event.target;
    caret.current = caretOf(symbolsOf(value.slice(0, selectionStart ?? value.length)).length);
    setCode(symbolsOf(value));
  };

  const add = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => {
      const added = await ask<Device>("POST", "devices", { code, level, password });
      onDone(added.name);
    });
  };

  return (
    <Dialog label={t("Add device")} onClose={onClose}>
      <form className={form} onSubmit={add} onChange={clear}>
        <h2>{t("Add device")}</h2>
        <input
          ref={codeField}
          className={`${field} h-14 placeholder:text-md not-placeholder-shown:font-mono not-placeholder-shown:text-4xl! not-placeholder-shown:font-semibold not-placeholder-shown:tracking-widest not-placeholder-shown:indent-[0.1em] not-placeholder-shown:uppercase`}
          aria-label={t("Code")}
          placeholder={t("Code on the device screen")}
          inputMode="text"
          autoComplete="off"
          autoCapitalize="characters"
          autoCorrect="off"
          spellCheck={false}
          autoFocus
          required
          value={groupsOf(code)}
          onChange={type}
        />
        <div className={`${tabs} w-full max-[421px]:*:flex-1!`} role="group" aria-label={t("Level")}>
          {LEVELS.map(([one, words]) => (
            <button key={one} type="button" aria-pressed={one === level} onClick={() => setLevel(one)}>
              {t(words)}
            </button>
          ))}
        </div>
        <input type="text" className="file" name="username" autoComplete="username" defaultValue={name} tabIndex={-1} aria-hidden="true" />
        <input
          ref={passwordField}
          className={field}
          type="password"
          aria-label={t("Current password")}
          placeholder={t("Current password")}
          autoComplete="current-password"
          required
          value={password}
          onChange={(event) => setPassword(event.target.value)}
        />
        <p className="min-h-6 text-balance text-signal" role="alert">
          {problem}
        </p>
        <div className={ending}>
          <button type="button" className={push()} onClick={onClose}>
            {t("Cancel")}
          </button>
          <button type="submit" className={push("main")} disabled={busy || code.length < SYMBOLS}>
            {t("Add")}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
