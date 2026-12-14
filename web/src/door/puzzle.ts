import { solveChallengeWorkers, type Challenge, type Solution } from "altcha/lib";
import Solver from "altcha/workers/argon2id?worker";
import { get } from "../api";
import { t } from "../i18n";

export type Answer = { challenge: Challenge; solution: Solution };

const MOST_WORKERS = 4;
const SPARE_MS = 30_000;

let waiting: Promise<Answer> | undefined;

async function solve(): Promise<Answer> {
  const challenge = await get<Challenge>("puzzle");
  const solution = await solveChallengeWorkers({
    challenge,
    concurrency: Math.min(MOST_WORKERS, navigator.hardwareConcurrency || 1),
    createWorker: () => new Solver(),
  });
  if (!solution) {
    throw new Error(t("Something went wrong"));
  }
  return { challenge, solution };
}

/**
 * Starts on the puzzle of ALTCHA that the portal wants solved before it looks at a password. The
 * solver is WebAssembly, so it also works over plain HTTP at home.
 */
export function prepare(): Promise<Answer> {
  waiting ??= solve();
  return waiting;
}

/** A solved puzzle. Each one is good for one try, and for a while. */
export async function solved(): Promise<Answer> {
  const answer = await prepare().catch(() => undefined);
  waiting = undefined;
  const until = Number(answer?.challenge.parameters.expiresAt) * 1000;
  return answer && until > Date.now() + SPARE_MS ? answer : solve();
}
