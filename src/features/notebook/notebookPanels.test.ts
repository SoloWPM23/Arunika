// Tes pemilihan panel samping yang diciutkan sementara saat jendela sempit.
import { describe, expect, it } from "vitest";
import { widthHiddenPanel } from "./notebookScreen";

describe("widthHiddenPanel", () => {
  it("keeps both panels when the window is wide or only one panel is open", () => {
    expect(widthHiddenPanel(false, true, true, "sources")).toBeNull();
    expect(widthHiddenPanel(true, true, false, "studio")).toBeNull();
    expect(widthHiddenPanel(true, false, true, "sources")).toBeNull();
  });

  it("hides the panel that was not opened last on a narrow window", () => {
    expect(widthHiddenPanel(true, true, true, "sources")).toBe("studio");
    expect(widthHiddenPanel(true, true, true, "studio")).toBe("sources");
  });
});
