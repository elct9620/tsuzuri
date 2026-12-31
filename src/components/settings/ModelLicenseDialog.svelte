<!--
  @component
  Asks the user to accept the licence a Model is downloaded under: its main points in the interface's
  language, and the whole text it is bound by. It opens as soon as it is drawn and answers once,
  however it is closed.
-->
<script lang="ts">
  import { onMount } from "svelte";

  import {
    openLicenseRegistration,
    type ModelLicense,
  } from "#/ipc/toolchain.ts";
  import { t } from "#/i18n.ts";
  import { attempt } from "#/state/notification.svelte.ts";
  import Modal from "#/components/Modal.svelte";

  interface Props {
    license: ModelLicense;
    onanswer: (isAccepted: boolean) => void;
  }

  let { license, onanswer }: Props = $props();

  let dialog: Modal;
  let isAccepted = false;
  let isJapaneseShown = $state(false);

  onMount(() => dialog.showModal());

  function accept(): void {
    isAccepted = true;
    dialog.close();
  }

  async function openRegistration(): Promise<void> {
    await attempt(t("modelLicense.registrationNotOpened"), async () => {
      await openLicenseRegistration(license.id);
    });
  }
</script>

<Modal
  bind:this={dialog}
  title={license.name}
  boxClass="w-11/12 max-w-3xl"
  dismissLabel={t("work.cancel")}
  onclose={() => onanswer(isAccepted)}
>
  <div class="flex flex-col gap-3 text-sm">
    <p>{t("modelLicense.intro")}</p>
    <ul class="list-disc space-y-1 pl-5">
      <li>
        <p>{t(`modelLicense.registration.${license.id}`)}</p>
        <button type="button" class="btn btn-sm my-1" onclick={openRegistration}
          >{t("modelLicense.openRegistration")}</button
        >
      </li>
      {#each t(`modelLicense.points.${license.id}`).split("\n") as point (point)}
        <li>{point}</li>
      {/each}
    </ul>
    <p>{t("modelLicense.fullText")}</p>
    <div class="join">
      <button
        type="button"
        class="btn btn-sm join-item"
        lang="en"
        aria-pressed={!isJapaneseShown}
        class:btn-active={!isJapaneseShown}
        onclick={() => (isJapaneseShown = false)}>English</button
      >
      <button
        type="button"
        class="btn btn-sm join-item"
        lang="ja"
        aria-pressed={isJapaneseShown}
        class:btn-active={isJapaneseShown}
        onclick={() => (isJapaneseShown = true)}>日本語</button
      >
    </div>
    <textarea
      readonly
      class="textarea h-[35vh] w-full text-xs"
      aria-label={license.name}
      lang={isJapaneseShown ? "ja" : "en"}
      value={isJapaneseShown ? license.japanese_text : license.english_text}
    ></textarea>
    <p class="text-base-content/70">{license.attribution}</p>
  </div>
  {#snippet actions()}
    <button type="button" class="btn btn-primary" onclick={accept}
      >{t("modelLicense.accept")}</button
    >
  {/snippet}
</Modal>
