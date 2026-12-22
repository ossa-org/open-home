import { ECDH, createHash, createPublicKey, generateKeyPairSync, randomBytes, sign, verify, type KeyObject } from "node:crypto";
import type { APIRequestContext } from "@playwright/test";

const ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const SPKI = "3059301306072a8648ce3d020106082a8648ce3d030107034200";
const sha = (text: string) => createHash("sha256").update(text).digest("hex");
const joined = (...parts: string[]) => parts.join("\n");

type Begun = { home: string; certificates: string; nonce: string; ticket: string; signature: string };
type Greeting = { home: string; certificates: string; pass: string; signature: string };

/** A small client of docs/devices.md: a device with a key of its own that pairs, signs in and acts. */
export class Pocket {
  private readonly keys = generateKeyPairSync("ec", { namedCurve: "P-256" });
  private readonly nonce = randomBytes(32).toString("hex");
  home = "";
  code = "";
  token = "";

  constructor(
    private readonly address: string,
    private readonly requests: APIRequestContext,
    readonly name = "Pocket",
  ) {}

  get key(): string {
    const { x, y } = this.keys.publicKey.export({ format: "jwk" });
    const bytes = (part?: string) => Buffer.from(part ?? "", "base64url");
    return Buffer.concat([Buffer.from([bytes(y).at(-1)! % 2 ? 3 : 2]), bytes(x)]).toString("hex");
  }

  private signed(parts: string[]): string {
    return sign("sha256", Buffer.from(joined(...parts)), { key: this.keys.privateKey, dsaEncoding: "ieee-p1363" }).toString("hex");
  }

  private homeSigned(signature: string, parts: string[]): boolean {
    const point = ECDH.convertKey(this.home, "prime256v1", "hex", "hex", "uncompressed") as string;
    const key: KeyObject = createPublicKey({ key: Buffer.from(SPKI + point, "hex"), format: "der", type: "spki" });
    return verify("sha256", Buffer.from(joined(...parts)), { key, dsaEncoding: "ieee-p1363" }, Buffer.from(signature, "hex"));
  }

  private async post<T>(path: string, body: unknown): Promise<T> {
    const answer = await this.requests.post(`${this.address}/api/${path}`, { data: body });
    if (!answer.ok()) {
      throw new Error(`${path}: ${answer.status()} ${await answer.text()}`);
    }
    return (await answer.json()) as T;
  }

  /** Steps 1 and 2 of pairing: the commitment, then the join. The code is what the screen of the device would show. */
  async pair(): Promise<void> {
    const key = this.key;
    const begun = await this.post<Begun>("device/pair", { commitment: sha(joined("open-home commit 1", key, this.nonce)) });
    this.home = begun.home;
    const commitment = sha(joined("open-home commit 1", key, this.nonce));
    if (!this.homeSigned(begun.signature, ["open-home pair 1", commitment, begun.nonce, begun.certificates, sha(begun.ticket)])) {
      throw new Error("the home did not sign what it answered");
    }
    const joinSignature = this.signed(["open-home join 1", this.home, sha(begun.ticket), sha(this.name)]);
    const joining = await this.requests.put(`${this.address}/api/device/pair`, {
      data: { ticket: begun.ticket, key, nonce: this.nonce, name: this.name, signature: joinSignature },
    });
    if (joining.status() !== 204) {
      throw new Error(`join: ${joining.status()} ${await joining.text()}`);
    }
    const first = createHash("sha256").update(joined("open-home code 1", key, this.home, this.nonce, begun.nonce)).digest().readUInt32BE(0) >>> 2;
    this.code = Array.from({ length: 6 }, (_, at) => ALPHABET[(first >>> ((5 - at) * 5)) & 31]).join("");
  }

  /** Gets in: a hello, a signature over its pass, and a token. */
  async signIn(): Promise<number> {
    const nonce = randomBytes(32).toString("hex");
    const greeting = await this.post<Greeting>("device/hello", { nonce });
    if (greeting.home !== this.home || !this.homeSigned(greeting.signature, ["open-home hello 1", nonce, greeting.certificates, sha(greeting.pass)])) {
      throw new Error("this is not the home that was paired");
    }
    const answer = await this.requests.post(`${this.address}/api/device/session`, {
      data: { key: this.key, pass: greeting.pass, signature: this.signed(["open-home session 1", this.home, sha(greeting.pass)]) },
    });
    if (answer.ok()) {
      this.token = ((await answer.json()) as { token: string }).token;
    }
    return answer.status();
  }

  private headers() {
    return { authorization: `Bearer ${this.token}` };
  }

  things() {
    return this.requests.get(`${this.address}/api/things`, { headers: this.headers() });
  }

  switchOn(thing: string) {
    return this.requests.post(`${this.address}/api/act`, {
      headers: this.headers(),
      data: { plugin: "lamps", thing, do: { write: { property: "on", value: true } } },
    });
  }
}
