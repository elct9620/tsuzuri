import type { ScriptFile } from "#/ipc/scripts.ts";
import { t } from "#/i18n.ts";

/** `script` as the user reads it: its file name, marked when it is the Project's rather than the user's own. */
export function scriptLabel({ origin, name }: ScriptFile): string {
  return origin === "project" ? t("script.ofProject", { name }) : name;
}
