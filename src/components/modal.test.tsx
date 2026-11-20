import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { Modal } from "./modal";

// Pemakai Modal biasanya mengirim onClose sebagai arrow function baru di setiap render.
function RenameDialog({ onClose }: { onClose: () => void }) {
  const [value, setValue] = useState("");
  return (
    <Modal title="Rename" onClose={() => onClose()} actions={<button type="button">Save</button>}>
      <input aria-label="Title" value={value} onChange={(event) => setValue(event.target.value)} />
    </Modal>
  );
}

describe("Modal", () => {
  it("focuses the first input when opened", () => {
    render(<RenameDialog onClose={vi.fn()} />);
    expect(screen.getByLabelText("Title")).toHaveFocus();
  });

  it("keeps focus in the input while typing", () => {
    render(<RenameDialog onClose={vi.fn()} />);
    const input = screen.getByLabelText("Title");
    for (const text of ["T", "Th", "The"]) {
      fireEvent.change(input, { target: { value: text } });
      expect(input).toHaveFocus();
    }
    expect(input).toHaveValue("The");
  });

  it("closes on Escape with the latest onClose", () => {
    const onClose = vi.fn();
    render(<RenameDialog onClose={onClose} />);
    fireEvent.change(screen.getByLabelText("Title"), { target: { value: "x" } });
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("returns focus to the element that opened it", () => {
    const opener = document.createElement("button");
    document.body.appendChild(opener);
    opener.focus();
    const { unmount } = render(<RenameDialog onClose={vi.fn()} />);
    unmount();
    expect(opener).toHaveFocus();
    opener.remove();
  });
});
