// @vitest-environment happy-dom
import { render, screen, within } from "@testing-library/svelte";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import type { ScannedScript } from "#/ipc/scripts.ts";
import Scripts from "#/components/settings/general/Scripts.svelte";
import { scannedScriptOf } from "#/testing/scripts.ts";
import { settle } from "#/testing/settle.ts";

describe("Scripts", () => {
  let calls: { command: string; args: unknown }[];
  let scripts: ScannedScript[];

  const ownScripts: ScannedScript[] = [
    scannedScriptOf({
      registrations: [
        { kind: "macro", id: "merge_runs", label: "合併連續發言" },
        { kind: "export-format", id: "tsv", label: "TSV", extension: "tsv" },
      ],
    }),
    scannedScriptOf({
      file: { origin: "user", name: "broken.rb" },
      failure: {
        kind: "unsupported-api-version",
        declared: { major: 2, minor: 0 },
      },
    }),
  ];

  const lab = { origin: "project", name: "lab.rb" } as const;
  const untrustedLab = scannedScriptOf({
    file: lab,
    digest: "a1",
    is_trusted: false,
  });

  const argsOf = (command: string) =>
    calls.filter((call) => call.command === command).map((call) => call.args);
  const rows = () =>
    screen
      .getAllByRole("row")
      .slice(1)
      .map((row) =>
        within(row)
          .getAllByRole("cell")
          .map((cell) => cell.textContent!.trim().replace(/\s+/g, " ")),
      );

  async function openSection(): Promise<void> {
    render(Scripts);
    await settle();
  }

  beforeEach(() => {
    calls = [];
    scripts = ownScripts;
    mockIPC((command, args) => {
      calls.push({ command, args });
      if (command === "scan_scripts") return scripts;
      if (command === "script_content")
        return { text: "p 1", digest: "b2", is_trusted: false };
      if (command === "trust_script") {
        scripts = [{ ...untrustedLab, is_trusted: true }];
        return null;
      }
      if (command === "open_scripts_directory") return null;
    });
  });

  afterEach(() => {
    clearMocks();
  });

  // @behavior SR-037
  it("lists each Script with what it registers, or why it does not load", async () => {
    await openSection();

    expect(rows()).toEqual([
      ["interview.rb", "1 個巨集、1 個匯出格式", "-"],
      [
        "broken.rb",
        "腳本是為 tsuzuri-api 2.0 寫的，這個版本的 Tsuzuri 不支援",
        "-",
      ],
    ]);
  });

  it("marks a Script that does not load in red", async () => {
    await openSection();

    expect(screen.getByText(/tsuzuri-api 2.0/).classList).toContain(
      "text-error",
    );
  });

  // @behavior SR-038
  it("scans every Script again when asked", async () => {
    await openSection();

    screen.getByRole("button", { name: "重新掃描" }).click();
    await settle();

    expect(argsOf("scan_scripts")).toEqual([
      { isForced: false },
      { isForced: true },
    ]);
  });

  // @behavior SR-147
  it("trusts the Project's Script as the list shows it, then loads it", async () => {
    scripts = [untrustedLab];
    await openSection();
    const before = rows();

    screen.getByRole("button", { name: "信任" }).click();
    await settle();

    expect([before, argsOf("trust_script"), rows()]).toEqual([
      [["lab.rb（專案）", "信任後才會載入", "查看 信任"]],
      [{ digest: "a1" }],
      [["lab.rb（專案）", "0 個巨集、0 個匯出格式", "已信任 查看"]],
    ]);
  });

  // @behavior SR-148
  it("shows what a Project's Script holds, and trusts what it shows", async () => {
    scripts = [untrustedLab];
    await openSection();

    screen.getByRole("button", { name: "查看" }).click();
    await settle();
    const dialog = screen.getByRole("dialog");
    const content = within(dialog).getByRole<HTMLTextAreaElement>("textbox");
    const { value, readOnly } = content;
    within(dialog).getByRole("button", { name: "信任" }).click();
    await settle();

    expect([
      argsOf("script_content"),
      [value, readOnly],
      argsOf("trust_script"),
      screen.queryByRole("dialog"),
    ]).toEqual([[{ script: lab }], ["p 1", true], [{ digest: "b2" }], null]);
  });

  it("opens the Scripts folder", async () => {
    await openSection();

    screen.getByRole("button", { name: "開啟資料夾" }).click();
    await settle();

    expect(argsOf("open_scripts_directory")).toHaveLength(1);
  });
});
