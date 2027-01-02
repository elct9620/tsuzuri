<!--
  @component
  The Macros menu: each Macro the Scripts register, run on the Current Resource with the Checked
  Segments. It reads the Scripts as it appears, as another Project opens, as it opens, as the window
  comes back into focus, as after adding a Script in the file manager, and as a scan elsewhere finds
  them changed, so a Script added or edited since shows as it is now. Below them it tells how many of
  the Project's Scripts are not trusted yet, and opens where they are. It stays out of the way while
  it has nothing to list.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import WandSparkles from "@lucide/svelte/icons/wand-sparkles";

  import { currentResource, type ProjectView } from "#/ipc/project.ts";
  import {
    runMacro,
    scanScripts,
    scriptMacros,
    type ScannedScript,
    type ScriptMacro,
  } from "#/ipc/scripts.ts";
  import { t } from "#/i18n.ts";
  import { closeMenu } from "#/ui/menu.ts";
  import { scriptLabel } from "#/ui/scripts.ts";
  import { attempt } from "#/state/notification.svelte.ts";
  import { editingSession, editingState, taskRun } from "#/state/context.ts";
  import ScriptMenuItem from "#/components/ScriptMenuItem.svelte";

  interface Props {
    project: ProjectView | null;
    /** Opens the settings where a Project's Scripts are trusted. */
    openScriptSettings: () => void;
  }

  let { project, openScriptSettings }: Props = $props();

  const run = taskRun();
  const session = editingSession();
  const editing = editingState();
  let scripts = $state.raw<ScannedScript[]>([]);

  const macros = $derived(scriptMacros(scripts));
  /** The user's own Macros, then the Project's. */
  const macroGroups = $derived(
    (["user", "project"] as const)
      .map((origin) => macros.filter(({ script }) => script.origin === origin))
      .filter((group) => group.length > 0),
  );
  const untrustedCount = $derived(
    scripts.filter(({ is_trusted }) => !is_trusted).length,
  );

  /** Whether a Macro has something to start from: a subtitle, or a media file to transcribe. */
  const isOffered = $derived.by(() => {
    const resource = currentResource(project);
    return resource?.has_subtitle || resource?.has_media;
  });

  async function readScripts(): Promise<void> {
    await attempt(t("script.unscanned"), async () => {
      scripts = await scanScripts(false);
    });
  }

  const directory = $derived(project?.directory);

  // Each Project has Scripts of its own.
  $effect(() => {
    void directory;
    untrack(readScripts);
  });

  async function start(
    macro: ScriptMacro,
    item: EventTarget | null,
  ): Promise<void> {
    closeMenu(item);
    if (run.isBusy || !project) return;
    await run.runScript(macro, project.directory, async () => {
      await runMacro(macro, editing.checkedIndexes);
      // The Segments it wrote have moved, so the positions checked no longer point at them.
      session.uncheckAll();
    });
  }
</script>

<svelte:window onfocus={readScripts} onrust:scripts-changed={readScripts} />

{#if macros.length > 0 || untrustedCount > 0}
  <div class="dropdown dropdown-end">
    <div
      tabindex="0"
      role="button"
      class="btn btn-sm"
      aria-label={t("toolbar.macros")}
      data-tooltip={t("toolbar.macros")}
      onfocus={readScripts}
    >
      <WandSparkles class="size-4" aria-hidden="true" /><span
        class="hidden @5xl:inline">{t("toolbar.macros")}</span
      >
      <ChevronDown class="size-4" aria-hidden="true" />
    </div>
    <ul
      tabindex="-1"
      class="menu dropdown-content z-10 w-max min-w-52 rounded-box bg-base-100 shadow-md"
    >
      {#each macroGroups as group, index (index)}
        {#if index > 0}<li></li>{/if}
        {#each group as macro (`${scriptLabel(macro.script)}:${macro.id}`)}
          <ScriptMenuItem
            label={macro.label}
            script={scriptLabel(macro.script)}
            disabled={!isOffered || run.isBusy}
            choose={(item) => start(macro, item)}
          />
        {/each}
      {/each}
      {#if untrustedCount > 0}
        {#if macros.length > 0}<li></li>{/if}
        <li>
          <button
            type="button"
            onclick={({ currentTarget }) => {
              closeMenu(currentTarget);
              openScriptSettings();
            }}>{t("script.untrusted", { count: untrustedCount })}</button
          >
        </li>
      {/if}
    </ul>
  </div>
{/if}
