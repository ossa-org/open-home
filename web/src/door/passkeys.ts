import {
  browserSupportsWebAuthn,
  startAuthentication,
  startRegistration,
  type PublicKeyCredentialCreationOptionsJSON,
  type PublicKeyCredentialRequestOptionsJSON,
} from "@simplewebauthn/browser";
import { ask } from "../api";
import { t } from "../i18n";

type Question<T> = { pass: string; options: T };

/** Passkeys belong to a name. An address that is a number cannot have any. */
export const canUsePasskeys = () =>
  window.isSecureContext && /[a-z]$/i.test(window.location.hostname) && browserSupportsWebAuthn();

const DEVICES: [RegExp, string][] = [
  [/iPhone/, "iPhone"],
  [/iPad/, "iPad"],
  [/Android/, "Android"],
  [/Mac/, "Mac"],
  [/Windows/, "Windows"],
  [/Linux/, "Linux"],
];

const deviceName = () => DEVICES.find(([shape]) => shape.test(navigator.userAgent))?.[1] ?? "Passkey";

/** Somebody who closes the question of the browser changed their mind, and nothing went wrong. */
async function unlessClosed<T>(asking: Promise<T>): Promise<T | undefined> {
  try {
    return await asking;
  } catch (error) {
    if (error instanceof Error && /certificate/i.test(error.message)) {
      throw new Error(t("Passkeys need a certificate that the browser trusts"));
    }
    if (error instanceof Error && ["NotAllowedError", "AbortError"].includes(error.name)) {
      return undefined;
    }
    throw error;
  }
}

/** Signs in with a passkey. Says whether somebody came in. */
export async function enterWithPasskey(): Promise<boolean> {
  const { pass, options } = await ask<Question<PublicKeyCredentialRequestOptionsJSON>>("POST", "session/passkey");
  const answer = await unlessClosed(startAuthentication({ optionsJSON: options }));
  if (answer) {
    await ask("PUT", "session/passkey", { pass, answer });
  }
  return answer !== undefined;
}

/** Adds a passkey of this device to who is signed in. */
export async function addPasskey(password: string): Promise<boolean> {
  const { pass, options } = await ask<Question<PublicKeyCredentialCreationOptionsJSON>>(
    "POST",
    "protection/passkeys",
    { password },
  );
  const answer = await unlessClosed(startRegistration({ optionsJSON: options }));
  if (answer) {
    await ask("PUT", "protection/passkeys", { pass, name: deviceName(), answer });
  }
  return answer !== undefined;
}
