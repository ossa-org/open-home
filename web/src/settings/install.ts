import { ask, get, isAway, untilBack } from "../api";
import type { Choices, Found, Plugin } from "../types";

async function isThere({ manifest }: Found): Promise<boolean> {
  try {
    const plugin = await get<Plugin>(`plugins/${manifest.id}`);
    return plugin.manifest.version === manifest.version;
  } catch {
    return false;
  }
}

/** Installs a package. The portal finishes what a restart cut off, so this only asks again when it did not. */
export async function install(found: Found, choices: Choices): Promise<void> {
  const send = () => ask("POST", "plugins", { ticket: found.ticket, choices });
  try {
    await send();
  } catch (error) {
    if (!isAway(error)) {
      throw error;
    }
    await untilBack();
    if (await isThere(found)) {
      return;
    }
    try {
      await send();
    } catch (again) {
      if (!(await isThere(found))) {
        throw again;
      }
    }
  }
}
