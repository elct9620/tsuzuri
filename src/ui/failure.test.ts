// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";
import { failureMessage } from "#/ui/failure.ts";

describe("failureMessage", () => {
  // @behavior SR-024
  it("names the Segment a Script returned that breaks a rule", () => {
    const message = failureMessage({
      code: "script",
      failure: { kind: "unordered-times", number: 2 },
    });

    expect(message).toBe("腳本回傳的第 2 段開始早於前一段，沒有寫入");
  });

  it("carries the message a Script raised", () => {
    const message = failureMessage({
      code: "script",
      failure: { kind: "raised", message: "boom" },
    });

    expect(message).toBe("腳本執行失敗：boom");
  });

  // @behavior SR-145
  it("says where to trust the Project's Script that did not run", () => {
    const message = failureMessage({
      code: "script",
      failure: {
        kind: "untrusted-script",
        script: { origin: "project", name: "lab.rb" },
      },
    });

    expect(message).toBe(
      "lab.rb（專案）還沒信任，或信任後改過內容，請先到設定的「腳本」信任它",
    );
  });

  // @behavior SR-123
  it("names the Scripts that register the Macro asked to run", () => {
    const message = failureMessage({
      code: "script",
      failure: {
        kind: "ambiguous-macro",
        id: "shorten",
        scripts: [
          { origin: "user", name: "lab.rb" },
          { origin: "project", name: "lab.rb" },
        ],
      },
    });

    expect(message).toBe(
      "lab.rb、lab.rb（專案） 都註冊了巨集 shorten，無法決定要執行哪一個",
    );
  });
});
