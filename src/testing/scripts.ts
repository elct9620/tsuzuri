import type { ScannedScript } from "#/ipc/scripts.ts";

/** A Script of the user's own registering nothing, apart from what `script` sets. */
export function scannedScriptOf(script: Partial<ScannedScript>): ScannedScript {
  return {
    file: { origin: "user", name: "interview.rb" },
    digest: "00",
    is_trusted: true,
    registrations: [],
    failure: null,
    ...script,
  };
}
