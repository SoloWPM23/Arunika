// Tes komponen Toggle.
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { Toggle } from "./toggle";

// Menampilkan Toggle berlabel dan mengembalikan handler onChange tiruan.
const renderToggle = (checked: boolean, disabled = false) => {
  const onChange = vi.fn();
  render(
    <>
      <span id="label">Manage LM Studio</span>
      <Toggle checked={checked} onChange={onChange} disabled={disabled} labelledBy="label" />
    </>,
  );
  return onChange;
};

describe("Toggle", () => {
  it("is a named switch that reports the opposite state on click", () => {
    const onChange = renderToggle(false);
    const toggle = screen.getByRole("switch", { name: "Manage LM Studio" });
    expect(toggle).toHaveAttribute("aria-checked", "false");
    fireEvent.click(toggle);
    expect(onChange).toHaveBeenCalledWith(true);
  });

  it("does nothing while disabled", () => {
    const onChange = renderToggle(true, true);
    const toggle = screen.getByRole("switch", { name: "Manage LM Studio" });
    expect(toggle).toHaveAttribute("aria-checked", "true");
    expect(toggle).toBeDisabled();
    fireEvent.click(toggle);
    expect(onChange).not.toHaveBeenCalled();
  });
});
