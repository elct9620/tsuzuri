// @vitest-environment happy-dom
import { cleanup, screen } from "@testing-library/svelte";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { editingPort } from "#/ipc/editing.ts";
import {
  ProjectFeed,
  type ProjectView,
  type ResourceView,
} from "#/ipc/project.ts";
import type { ScannedScript } from "#/ipc/scripts.ts";
import { EditingSession } from "#/editor/index.ts";
import { projectOf, resourceOf } from "#/testing/project.ts";
import { renderFollowingProject } from "#/testing/following-project.ts";
import { pageContext } from "#/state/context.ts";
import { TaskRun } from "#/state/task-run.svelte.ts";
import MacroMenu from "#/components/MacroMenu.svelte";
import {
  notificationAction,
  notificationDetail,
  notifications,
  showNotifications,
} from "#/testing/notifications.ts";
import { scannedScriptOf } from "#/testing/scripts.ts";
import { settle } from "#/testing/settle.ts";

describe("MacroMenu", () => {
  let feed: ProjectFeed;
  let session: EditingSession;
  let run: TaskRun;
  let scripts: ScannedScript[];
  /** Why the Macro fails, if it does. */
  let macroFailure: unknown;
  let hasOutput: boolean;
  let calls: { command: string; args: unknown }[];
  let unfollow: () => void;
  let settingsOpened: number;

  const greeting = projectOf({
    segments: [
      { start_ms: 0, end_ms: 1000, text: "你好" },
      { start_ms: 1000, end_ms: 2000, text: "世界" },
    ],
  });
  let project: ProjectView;
  const interview = scannedScriptOf({
    registrations: [
      { kind: "macro", id: "merge_runs", label: "合併連續發言" },
      { kind: "export-format", id: "tsv", label: "TSV", extension: "tsv" },
    ],
  });

  const sent = (command: string) =>
    calls.find((call) => call.command === command)?.args;
  const macrosButton = () =>
    screen.queryByRole("button", { hidden: true, name: "巨集" });

  async function show(): Promise<void> {
    renderFollowingProject(MacroMenu, feed, {
      context: pageContext(feed, session, run),
      props: { openScriptSettings: () => (settingsOpened += 1) },
    });
    await emit("project-changed");
    await settle();
  }

  beforeEach(async () => {
    project = greeting;
    scripts = [interview];
    calls = [];
    settingsOpened = 0;
    macroFailure = null;
    hasOutput = false;
    mockIPC(
      (command, args) => {
        calls.push({ command, args });
        if (command === "current_project") return project;
        if (command === "scan_scripts") return scripts;
        if (command === "run_macro") {
          if (macroFailure) throw macroFailure;
          return null;
        }
        if (command === "has_script_output") return hasOutput;
        if (command === "open_script_output") return null;
      },
      { shouldMockEvents: true },
    );
    feed = new ProjectFeed();
    session = new EditingSession(editingPort);
    run = new TaskRun();
    unfollow = await feed.start();
  });

  afterEach(() => {
    unfollow();
    clearMocks();
  });

  // @behavior SR-033
  it("lists each Macro by its label beside the Script it is in", async () => {
    await show();

    const item = screen.getByRole("button", {
      hidden: true,
      name: /合併連續發言/,
    });

    expect(item.textContent).toBe("合併連續發言interview.rb");
  });

  // @behavior SR-135
  it("tells a Project's Script from the user's own of the same name", async () => {
    scripts = [
      interview,
      { ...interview, file: { origin: "project", name: "interview.rb" } },
    ];
    await show();
    const items = screen.getAllByRole("button", {
      hidden: true,
      name: /合併連續發言/,
    });

    items[1].click();
    await settle();

    expect([items.map((item) => item.textContent), sent("run_macro")]).toEqual([
      ["合併連續發言interview.rb", "合併連續發言interview.rb（專案）"],
      {
        script: { origin: "project", name: "interview.rb" },
        id: "merge_runs",
        checkedSegments: [],
      },
    ]);
  });

  // @behavior SR-149
  it("tells how many of the Project's Scripts are to be trusted, and opens where", async () => {
    const untrustedScripts = ["a.rb", "b.rb"].map((name) =>
      scannedScriptOf({
        file: { origin: "project", name },
        is_trusted: false,
      }),
    );
    scripts = untrustedScripts;
    await show();

    screen
      .getByRole("button", { hidden: true, name: "2 個專案腳本待信任" })
      .click();

    expect([macrosButton() !== null, settingsOpened]).toEqual([true, 1]);
  });

  // @behavior SR-034
  it("stays out of the way while no Script registers a Macro", async () => {
    scripts = [{ ...interview, registrations: [interview.registrations[1]] }];

    await show();

    expect(macrosButton()).toBeNull();
  });

  // @behavior SR-035
  it("runs a Macro with the Checked Segments, then unchecks them", async () => {
    await show();
    session.check(1, true);

    screen.getByRole("button", { hidden: true, name: /合併連續發言/ }).click();
    await settle();

    expect([sent("run_macro"), session.checkedIndexes]).toEqual([
      {
        script: { origin: "user", name: "interview.rb" },
        id: "merge_runs",
        checkedSegments: [1],
      },
      [],
    ]);
  });

  // @behavior SR-090
  it("offers a Macro with a media file or a subtitle to start from", async () => {
    const isOffered = async (resource: Partial<ResourceView>) => {
      project = projectOf({ resources: [resourceOf(resource)] });
      await show();
      const [item] = screen.getAllByRole("button", {
        hidden: true,
        name: /合併連續發言/,
      });
      cleanup();
      return !(item as HTMLButtonElement).disabled;
    };

    expect([
      await isOffered({ has_media: true, has_subtitle: false }),
      await isOffered({ has_media: false, has_subtitle: true }),
      await isOffered({ has_media: false, has_subtitle: false }),
    ]).toEqual([true, true, false]);
  });

  async function runMergeRuns(): Promise<void> {
    showNotifications();
    await show();
    screen.getByRole("button", { hidden: true, name: /合併連續發言/ }).click();
    await settle();
  }

  // @behavior SR-082
  it("offers to open what a Macro printed", async () => {
    hasOutput = true;
    await runMergeRuns();
    const titles = notifications();

    notificationAction(0)!.click();
    await settle();

    expect([titles, sent("open_script_output")]).toEqual([
      ["interview.rb 有輸出"],
      {
        directory: project.directory,
        script: { origin: "user", name: "interview.rb" },
      },
    ]);
  });

  // @behavior SR-083
  it("offers to open what a Macro printed before it failed, under why it did", async () => {
    hasOutput = true;
    macroFailure = {
      code: "script",
      failure: { kind: "raised", message: "interview.rb:2: boom" },
    };

    await runMergeRuns();

    expect([
      notifications(),
      notificationDetail(0),
      notificationAction(0)?.textContent?.trim(),
    ]).toEqual([
      ["腳本沒有完成"],
      "腳本執行失敗：interview.rb:2: boom",
      "開啟輸出",
    ]);
  });

  // @behavior SR-084
  it("offers to open what a Macro printed before it was cancelled", async () => {
    hasOutput = true;
    macroFailure = { code: "mode-cancelled" };

    await runMergeRuns();

    expect([
      notifications(),
      notificationAction(0)?.textContent?.trim(),
    ]).toEqual([["腳本已取消"], "開啟輸出"]);
  });

  // @behavior SR-085
  it("says nothing of a Macro that printed nothing", async () => {
    await runMergeRuns();

    expect(notifications()).toEqual([]);
  });

  // @behavior SR-041
  it("shows a Macro added while the app was open once the window is back in focus", async () => {
    scripts = [];
    await show();
    scripts = [interview];

    window.dispatchEvent(new FocusEvent("focus"));
    await settle();

    expect(macrosButton()).not.toBeNull();
  });

  // @behavior SR-144
  it("reads the Scripts again once another Project opens", async () => {
    await show();
    scripts = [];
    project = { ...greeting, directory: "/lectures" };

    await emit("project-changed");
    await settle();

    expect(macrosButton()).toBeNull();
  });

  // @behavior SR-042
  it("shows a Macro a scan elsewhere found", async () => {
    scripts = [];
    await show();
    scripts = [interview];

    window.dispatchEvent(new CustomEvent("rust:scripts-changed"));
    await settle();

    expect(macrosButton()).not.toBeNull();
  });

  it("names a running Macro by its label on the task's badge", async () => {
    run.begin("script", "合併連續發言");

    run.show({ phase: "script", percent: null });

    expect(run.summary).toBe("合併連續發言 · 執行腳本");
  });

  it("reads the Scripts again as the menu opens", async () => {
    await show();
    scripts = [];

    macrosButton()!.focus();
    await settle();

    expect(macrosButton()).toBeNull();
  });
});
