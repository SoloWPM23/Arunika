// Tes switch kendali otomatis LM Studio.
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RuntimeControlSetting } from "./runtimeControlSetting";

// Tiruan tauriApi untuk kendali otomatis.
const api = vi.hoisted(() => ({ getRuntimeControl: vi.fn(), setRuntimeAutoManage: vi.fn() }));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

beforeEach(() => vi.clearAllMocks());

describe("RuntimeControlSetting", () => {
  it("turns automatic management off and on", async () => {
    api.getRuntimeControl.mockResolvedValue({ availability: "available", enabled: true, issue: null });
    api.setRuntimeAutoManage.mockResolvedValue({ availability: "available", enabled: false, issue: null });
    render(<RuntimeControlSetting />);
    const toggle = await screen.findByRole("switch", { name: "Manage LM Studio automatically" });
    expect(toggle).toHaveAttribute("aria-checked", "true");
    await act(async () => {
      fireEvent.click(toggle);
    });
    expect(api.setRuntimeAutoManage).toHaveBeenCalledWith(false);
    expect(toggle).toHaveAttribute("aria-checked", "false");
  });

  it.each([
    ["noLms", "LM Studio was not found on this computer. Arunika uses the server you start yourself."],
    ["remoteRuntime", "LM Studio runs on another computer, so Arunika cannot start or stop it."],
  ])("explains why the switch is unavailable (%s)", async (availability, message) => {
    api.getRuntimeControl.mockResolvedValue({ availability, enabled: true, issue: null });
    render(<RuntimeControlSetting />);
    const toggle = await screen.findByRole("switch", { name: "Manage LM Studio automatically" });
    expect(toggle).toBeDisabled();
    expect(toggle).toHaveAttribute("aria-checked", "false");
    expect(screen.getByText(message)).toBeInTheDocument();
  });
});
