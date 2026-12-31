/**
 * The task running now, shared by the dialogs that start one and the progress above the editor
 * that shows it.
 */

import {
  cancelTask,
  type Phase,
  type PipelineProgress,
} from "#/ipc/progress.ts";
import { t } from "#/i18n.ts";
import { failureCode } from "#/ui/failure.ts";
import { notify, notifyFailure } from "#/state/notification.svelte.ts";
import { progressLine, progressSummary, type TaskKind } from "#/ui/progress.ts";

/** Where each task's messages are kept: under the dialog that starts it. */
const MESSAGES_BY_TASK: Record<TaskKind, string> = {
  transcription: "transcribe",
  translation: "translate",
  diarization: "diarize",
  script: "script",
};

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
  async perform(
    task: TaskKind,
    body: () => Promise<void>,
    label: string | null = null,
  ): Promise<void> {
    this.begin(task, label);
    try {
      await body();
      this.#end();
    } catch (error) {
      this.fail(error);
    }
  }

  /** Ends the run, saying the task running when it failed did not finish, and why; one given up says only that. */
  fail(error: unknown): void {
    const messages = MESSAGES_BY_TASK[this.task ?? "transcription"];
    this.#end();
    if (failureCode(error) === "mode-cancelled")
      notify({ title: t(`${messages}.cancelled`), kind: "warning" });
    else notifyFailure(t(`${messages}.failed`), error);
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
