<!--
  @component
  Shows what a Script of the Project holds, for the user to read before trusting it. It trusts what
  it shows, whatever the file holds by then. It opens as soon as it is drawn.
-->
<script lang="ts">
  import { onMount } from "svelte";

  import type { ScriptContentView } from "#/ipc/scripts.ts";
  import { t } from "#/i18n.ts";
  import Modal from "#/components/Modal.svelte";

  interface Props {
    /** The Script's name, as the user reads it. */
    label: string;
    content: ScriptContentView;
    trust: () => void;
    onclose: () => void;
  }

  let { label, content, trust, onclose }: Props = $props();

  let dialog: Modal;

  onMount(() => dialog.showModal());
</script>

<Modal
  bind:this={dialog}
  title={label}
  boxClass="w-11/12 max-w-3xl"
  dismissLabel={t("work.close")}
  {onclose}
>
  <div class="flex flex-col gap-3 text-sm">
    <p>{t("settings.scriptTrustHelp")}</p>
    <textarea
      readonly
      class="textarea h-[50vh] w-full font-mono text-xs"
      wrap="off"
      aria-label={label}
      value={content.text}></textarea>
  </div>
  {#snippet actions()}
    {#if !content.is_trusted}
      <button
        type="button"
        class="btn btn-primary"
        onclick={() => {
          trust();
          dialog.close();
        }}>{t("settings.trustScript")}</button
      >
    {/if}
  {/snippet}
</Modal>
