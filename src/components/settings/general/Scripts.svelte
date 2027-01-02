<!--
  @component
  The Scripts section: each Script in this machine's Scripts folder and the open Project's with what it
  registers, a Script that does not load marked with the reason, the folder to open, and a scan of
  every Script again. A Project's Script is read and trusted here before it loads.
-->
<script lang="ts">
  import { onMount } from "svelte";

  import {
    openScriptsDirectory,
    scanScripts,
    scriptContent,
    trustScript,
    type ScannedScript,
    type ScriptContentView,
    type ScriptFile,
  } from "#/ipc/scripts.ts";
  import { t } from "#/i18n.ts";
  import { scriptFailureMessage } from "#/ui/failure.ts";
  import { scriptLabel } from "#/ui/scripts.ts";
  import { attempt } from "#/state/notification.svelte.ts";
  import ScriptContentDialog from "#/components/settings/ScriptContentDialog.svelte";
  import SettingName from "#/components/settings/SettingName.svelte";

  let scripts = $state.raw<ScannedScript[]>([]);
  /** The Script the dialog shows, as it was read, or none while it is closed. */
  let shownScript = $state.raw<{
    label: string;
    content: ScriptContentView;
  } | null>(null);

  async function scan(isForced: boolean): Promise<void> {
    await attempt(t("script.unscanned"), async () => {
      scripts = await scanScripts(isForced);
    });
  }

  onMount(() => scan(false));

  async function openDirectory(): Promise<void> {
    await attempt(t("settings.scriptsNotOpened"), async () => {
      await openScriptsDirectory();
    });
  }

  async function view(file: ScriptFile): Promise<void> {
    await attempt(t("settings.scriptNotRead"), async () => {
      const content = await scriptContent(file);
      shownScript = { label: scriptLabel(file), content };
    });
  }

  /** Trusts the Script that held what `digest` tells, then loads it. */
  async function trust(digest: string): Promise<void> {
    await attempt(t("settings.scriptNotTrusted"), async () => {
      await trustScript(digest);
      await scan(false);
    });
  }

  /** What `script` registers, as counts of each kind. */
  function registrationSummary({ registrations }: ScannedScript): string {
    const macros = registrations.filter(({ kind }) => kind === "macro").length;
    const formats = registrations.length - macros;
    return t("settings.scriptRegistrations", { macros, formats });
  }
</script>

<svelte:window onrust:scripts-changed={() => scan(false)} />

<fieldset class="fieldset text-sm">
  <legend class="fieldset-legend">{t("settings.scripts")}</legend>
  <ul class="list rounded-box border border-base-300">
    <li class="list-row items-center">
      <SettingName name={t("settings.scripts")} tip="settings.scriptsHelp" />
      <span class="list-col-grow"></span>
      <button type="button" class="btn btn-sm" onclick={openDirectory}
        >{t("settings.openScripts")}</button
      >
      <button type="button" class="btn btn-sm" onclick={() => scan(true)}
        >{t("settings.scanScripts")}</button
      >
    </li>
  </ul>
  {#if scripts.length === 0}
    <p class="text-base-content/70">{t("settings.noScripts")}</p>
  {:else}
    <table class="table table-sm">
      <thead>
        <tr>
          <th>{t("settings.script")}</th>
          <th>{t("settings.scriptProvides")}</th>
          <th>{t("settings.scriptTrust")}</th>
        </tr>
      </thead>
      <tbody>
        {#each scripts as script (scriptLabel(script.file))}
          <tr>
            <td class="font-mono text-xs">{scriptLabel(script.file)}</td>
            {#if !script.is_trusted}
              <td class="text-base-content/70"
                >{t("settings.scriptUnloaded")}</td
              >
            {:else if script.failure !== null}
              <td class="text-error">{scriptFailureMessage(script.failure)}</td>
            {:else}
              <td>{registrationSummary(script)}</td>
            {/if}
            <td>
              {#if script.file.origin === "user"}
                -
              {:else}
                <div class="flex items-center gap-2">
                  {#if script.is_trusted}
                    <span class="badge badge-sm whitespace-nowrap badge-success"
                      >{t("settings.scriptTrusted")}</span
                    >
                  {/if}
                  <button
                    type="button"
                    class="btn btn-sm"
                    onclick={() => view(script.file)}
                    >{t("settings.viewScript")}</button
                  >
                  {#if !script.is_trusted}
                    <button
                      type="button"
                      class="btn btn-sm"
                      onclick={() => trust(script.digest)}
                      >{t("settings.trustScript")}</button
                    >
                  {/if}
                </div>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</fieldset>

{#if shownScript}
  {@const { label, content } = shownScript}
  <ScriptContentDialog
    {label}
    {content}
    trust={() => trust(content.digest)}
    onclose={() => (shownScript = null)}
  />
{/if}
