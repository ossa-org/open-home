import { heard, t } from "./i18n";
/** An answer that says what went wrong, in words that can be shown. */
export class Problem extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
  }
}

async function send(method: string, path: string, body?: BodyInit, type?: string) {
  let answer: Response;
  try {
    answer = await fetch(`/api/${path}`, {
      method,
      body,
      headers: type ? { "content-type": type } : undefined,
    });
  } catch {
    throw new Problem(0, t("Can’t reach Open Home"));
  }
  if (answer.ok) {
    return answer;
  }
  const text = await answer.text();
  let message = t("Something went wrong");
  try {
    message = (JSON.parse(text) as { message: string }).message;
  } catch {
    if (answer.status === 403) {
      message = t("You don’t have permission");
    }
  }
  throw new Problem(answer.status, message);
}

async function read<T>(answer: Promise<Response>): Promise<T> {
  const text = await (await answer).text();
  return (text ? JSON.parse(text) : undefined) as T;
}

export const get = <T>(path: string) => read<T>(send("GET", path));

export const ask = <T = void>(method: "POST" | "PUT" | "DELETE", path: string, body?: unknown) =>
  read<T>(send(method, path, body === undefined ? undefined : JSON.stringify(body), "application/json"));

export const upload = <T = void>(path: string, file: Blob) =>
  read<T>(send("POST", path, file, "application/octet-stream"));

const RETURN_MS = 120_000;
const KNOCK_MS = 1500;

export const isAway = (error: unknown) =>
  error instanceof Problem && (error.status === 0 || error.status === 502 || error.status === 503);

/** Waits for a portal that is being started again. */
export async function untilBack(): Promise<void> {
  const until = Date.now() + RETURN_MS;
  for (;;) {
    await new Promise((next) => window.setTimeout(next, KNOCK_MS));
    try {
      await get("state");
      return;
    } catch (error) {
      if (!isAway(error) || Date.now() > until) {
        throw error;
      }
    }
  }
}

/** Words for something that was thrown. */
export function wordsOf(error: unknown): string {
  const text = error instanceof Error ? error.message : String(error);
  return heard(text.charAt(0).toUpperCase() + text.slice(1));
}
