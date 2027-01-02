/**
 * The task running now, shared by the dialogs that start one and the progress above the editor
 * that shows it.
 */

import {
  cancelTask,
  type Phase,
  type PipelineProgress,
} from "#/ipc/progress.ts";
import {
  hasScriptOutput,
  openScriptOutput,
  type ScriptFile,
  type ScriptMacro,
} from "#/ipc/scripts.ts";
import { scriptLabel } from "#/ui/scripts.ts";
import { t } from "#/i18n.ts";
import { failureCode } from "#/ui/failure.ts";
import {
  attempt,
  notify,
  notifyFailure,
  type NotificationAction,
} from "#/state/notification.svelte.ts";
import { progressLine, progressSummary, type TaskKind } from "#/ui/progress.ts";

/** Where each task's messages are kept: under the dialog that starts it. */
const MESSAGES_BY_TASK: Record<TaskKind, string> = {
  transcription: "transcribe",
  translation: "translate",
  diarization: "diarize",
  script: "script",
};

/** Opening what `script` just printed in the Project at `directory`, or none when it printed nothing. */
async function outputAction(
  directory: string,
  script: ScriptFile,
): Promise<NotificationAction | undefined> {
  if (!(await hasScriptOutput(directory, script))) return undefined;
  return {
    label: t("script.openOutput"),
    run: () =>
      void attempt(t("script.outputNotOpened"), () =>
        openScriptOutput(directory, script),
      ),
  };
}

/** The task running and how far it has come, from its first Phase reported to its end. */
export class TaskRun {
  /** The task running, or none. */
  task = $state<TaskKind | null>(null);
  /** The line reported last, in full. */
  status = $state("");
  /** The Phase and percentage, short enough for a button. */
  summary = $state("");
  /** The Phase reported last within the task, none before the first. */
  reachedPhase = $state<Phase | null>(null);
  /** Every Phase reported within the task. */
  enteredPhases = $state<Phase[]>([]);
  /** The percentage reported last, none for a Phase that cannot tell. */
  percent = $state<number | null>(null);
  /** Whether a Phase has been reported since the run began, so a bar has something to show. */
  hasBar = $state(false);
  /** What the badge names the task by before its Phase, as a Macro by its label; none for a built-in task. */
  label = $state<string | null>(null);

  /** Whether a task is running, so no second one starts. */
  get isBusy(): boolean {
    return this.task !== null;
  }

  /** Starts showing `task`, or moves on to it within the same run, its badge naming it `label` when given. */
  begin(task: TaskKind, label: string | null = null): void {
    this.task = task;
    this.label = label;
    this.status = t("work.preparing");
    this.summary = t("work.preparing");
    this.reachedPhase = null;
    this.enteredPhases = [];
  }

  /** Runs `body` as `task`, ending the run once it has, or saying why it failed. */
  async perform(task: TaskKind, body: () => Promise<void>): Promise<void> {
    this.begin(task);
    try {
      await body();
      this.#end();
    } catch (error) {
      this.fail(error);
    }
  }

  /**
   * Runs `body`, a run of a Script in the Project at `directory`, as `perform` does, offering to
   * open what the Script printed however it ended.
   */
  async runScript(
    { script, label }: ScriptMacro,
    directory: string,
    body: () => Promise<void>,
  ): Promise<void> {
    this.begin("script", label);
    try {
      await body();
    } catch (error) {
      this.fail(error, await outputAction(directory, script));
      return;
    }
    const action = await outputAction(directory, script);
    this.#end();
    if (action)
      notify({
        title: t("script.printed", { script: scriptLabel(script) }),
        kind: "success",
        action,
      });
  }

  /** Ends the run, saying the task running when it failed did not finish, and why; one given up says only that. Either offers `action` when given. */
  fail(error: unknown, action?: NotificationAction): void {
    const messages = MESSAGES_BY_TASK[this.task ?? "transcription"];
    this.#end();
    if (failureCode(error) === "mode-cancelled")
      notify({ title: t(`${messages}.cancelled`), kind: "warning", action });
    else notifyFailure(t(`${messages}.failed`), error, action);
  }

  /** Asks the running task to stop; it ends through `fail` once it has. */
  async cancel(): Promise<void> {
    await cancelTask();
  }

  /** Shows the Phase just reported as the one running. */
  show(progress: PipelineProgress): void {
    if (!this.isBusy) return;
    this.status = progressLine(progress);
    const summary = progressSummary(progress);
    this.summary = this.label === null ? summary : `${this.label} · ${summary}`;
    this.reachedPhase = progress.phase;
    if (!this.enteredPhases.includes(progress.phase))
      this.enteredPhases.push(progress.phase);
    this.percent = progress.percent;
    this.hasBar = true;
  }

  #end(): void {
    this.task = null;
    this.label = null;
    this.hasBar = false;
  }
}
