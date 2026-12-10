// Tes komponen LockedFeature.
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { LockedFeature } from "./lockedFeature";

describe("LockedFeature", () => {
  it("is focusable, announced as disabled and labelled Under development", () => {
    render(
      <LockedFeature>
        <span>Audio Overview</span>
      </LockedFeature>,
    );
    const locked = screen.getByRole("button", { name: /Audio Overview/ });
    expect(locked).toHaveAttribute("aria-disabled", "true");
    expect(locked).toHaveAttribute("tabindex", "0");
    expect(locked).toHaveAccessibleName(/Under development/);
    const tooltip = screen.getByRole("tooltip");
    expect(tooltip).toHaveTextContent("Under development");
    expect(locked).toHaveAttribute("aria-describedby", tooltip.id);
  });

  it("keeps the wrapped content visible instead of covering it", () => {
    render(
      <LockedFeature>
        <span>Audio Overview</span>
      </LockedFeature>,
    );
    expect(screen.getByText("Audio Overview")).toBeVisible();
  });

  it("does not let clicks reach the wrapped control", () => {
    const onClick = vi.fn();
    render(
      <LockedFeature>
        <button type="button" onClick={onClick}>
          Discover
        </button>
      </LockedFeature>,
    );
    fireEvent.click(screen.getByText("Discover"));
    expect(onClick).not.toHaveBeenCalled();
  });
});
