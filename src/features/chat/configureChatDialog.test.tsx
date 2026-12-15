// Tes dialog Configure chat.
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ConfigureChatDialog } from "./configureChatDialog";

// Tiruan tauriApi untuk dialog Configure chat.
const api = vi.hoisted(() => ({ getChatConfig: vi.fn(), saveChatConfig: vi.fn() }));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

beforeEach(() => {
  vi.clearAllMocks();
  api.getChatConfig.mockResolvedValue({ style: "default", customPrompt: null, responseLength: "default", outputLanguage: "en" });
  api.saveChatConfig.mockImplementation(async (_id: string, config: unknown) => config);
});

describe("ConfigureChatDialog", () => {
  it("saves style, length, and output language per notebook (CHT-13)", async () => {
    const onClose = vi.fn();
    render(<ConfigureChatDialog notebookId="n1" onClose={onClose} />);
    fireEvent.click(await screen.findByRole("radio", { name: /Learning guide/ }));
    fireEvent.click(screen.getByRole("radio", { name: "Longer" }));
    fireEvent.click(screen.getByRole("button", { name: "Output language" }));
    fireEvent.click(screen.getByRole("option", { name: /Bahasa Indonesia/ }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Save" }));
    });
    expect(api.saveChatConfig).toHaveBeenCalledWith("n1", {
      style: "learningGuide",
      customPrompt: null,
      responseLength: "longer",
      outputLanguage: "id",
    });
    expect(onClose).toHaveBeenCalled();
  });

  it("asks for the role text when Custom is chosen", async () => {
    render(<ConfigureChatDialog notebookId="n1" onClose={vi.fn()} />);
    fireEvent.click(await screen.findByRole("radio", { name: /Custom/ }));
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Role and goal"), { target: { value: "Act as a thesis supervisor" } });
    expect(screen.getByRole("button", { name: "Save" })).toBeEnabled();
  });
});
