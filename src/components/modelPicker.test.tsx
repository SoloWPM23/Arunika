// Tes komponen ModelPicker.
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { runtimeModel } from "../lib/tauriApi";
import { ModelPicker } from "./modelPicker";

// Membuat model LLM contoh.
const model = (key: string, extra: Partial<runtimeModel> = {}): runtimeModel => ({
  key,
  displayName: key,
  kind: "llm",
  sizeBytes: 4_414_806_160,
  maxContextLength: 131072,
  loadedContextLength: null,
  loadedParallel: null,
  quantization: "Q4_K_M",
  paramsString: null,
  fit: null,
  tested: false,
  ...extra,
});

// Dua model contoh dengan penanda berbeda.
const models = [
  model("google/gemma-4-e2b", { displayName: "Gemma 4 E2B", fit: "fits", tested: true, loadedContextLength: 131072 }),
  model("meta-llama-3.1-8b-instruct", { displayName: "Llama 3.1 8B", fit: "tight", sizeBytes: 5_732_992_352 }),
];

describe("ModelPicker", () => {
  it("shows the selected model and opens a listbox with fit and tested labels", () => {
    render(<ModelPicker label="Chat model" models={models} value="google/gemma-4-e2b" onChange={vi.fn()} />);
    const trigger = screen.getByRole("button", { name: /Chat model/ });
    expect(trigger).toHaveTextContent("Gemma 4 E2B");
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    fireEvent.click(trigger);
    const options = screen.getAllByRole("option");
    expect(options).toHaveLength(2);
    expect(options[0]).toHaveAttribute("aria-selected", "true");
    expect(options[0]).toHaveTextContent("Fits");
    expect(options[0]).toHaveTextContent("Tested with Arunika");
    expect(options[1]).toHaveTextContent("Tight");
    expect(options[1]).toHaveTextContent("5.7 GB · Q4_K_M");
  });

  it("selects with the keyboard and closes", () => {
    const onChange = vi.fn();
    render(<ModelPicker label="Chat model" models={models} value="google/gemma-4-e2b" onChange={onChange} />);
    const trigger = screen.getByRole("button", { name: /Chat model/ });
    fireEvent.keyDown(trigger, { key: "ArrowDown" });
    const listbox = screen.getByRole("listbox");
    fireEvent.keyDown(listbox, { key: "ArrowDown" });
    fireEvent.keyDown(listbox, { key: "Enter" });
    expect(onChange).toHaveBeenCalledWith("meta-llama-3.1-8b-instruct");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
  });

  it("closes on Escape without changing the value", () => {
    const onChange = vi.fn();
    render(<ModelPicker label="Chat model" models={models} value="google/gemma-4-e2b" onChange={onChange} />);
    fireEvent.click(screen.getByRole("button", { name: /Chat model/ }));
    fireEvent.keyDown(screen.getByRole("listbox"), { key: "Escape" });
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(onChange).not.toHaveBeenCalled();
  });

  it("keeps showing the saved model while the runtime is offline", () => {
    render(<ModelPicker label="Chat model" models={[]} value="google/gemma-4-e2b" onChange={vi.fn()} disabled />);
    expect(screen.getByRole("button", { name: /Chat model/ })).toHaveTextContent("google/gemma-4-e2b");
  });

  it("shows a placeholder and stays closed when disabled", () => {
    render(<ModelPicker label="Chat model" models={[]} value={null} onChange={vi.fn()} disabled />);
    const trigger = screen.getByRole("button", { name: /Chat model/ });
    expect(trigger).toHaveTextContent("Select a model");
    expect(trigger).toBeDisabled();
  });
});
