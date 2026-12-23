import { render, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it } from "vitest";
import { Dialog } from "./Dialog";

function Opener({ label, inner }: { label: string; inner?: boolean }) {
  const [isOpen, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        {label}
      </button>
      {isOpen && (
        <Dialog label={label} onClose={() => setOpen(false)}>
          <button type="button" onClick={() => setOpen(false)}>
            Close {label}
          </button>
          {inner && <Opener label="Inner" />}
          <p>{"x".repeat(80)}</p>
        </Dialog>
      )}
    </>
  );
}

it("returns the focus to the opener of each dialog, also when one opens from another", async () => {
  const user = userEvent.setup();
  const screen = render(<Opener label="Outer" inner />);
  const outer = screen.getByRole("button", { name: "Outer" });
  await user.click(outer);
  const inside = within(screen.getByRole("dialog"));
  const inner = inside.getByRole("button", { name: "Inner" });
  await user.click(inner);
  await user.click(screen.getByRole("button", { name: "Close Inner" }));
  await waitFor(() => expect(document.activeElement).toBe(inner));
  await user.click(screen.getByRole("button", { name: "Close Outer" }));
  await waitFor(() => expect(document.activeElement).toBe(outer));
});

function Swapping() {
  const [step, setStep] = useState(0);
  return (
    <>
      <button type="button" onClick={() => setStep(1)}>
        Tile
      </button>
      {step > 0 && (
        <Dialog key={step} label={`Step ${step}`} onClose={() => setStep(0)}>
          <button type="button" onClick={() => setStep(step + 1)}>
            Next
          </button>
        </Dialog>
      )}
    </>
  );
}

it("returns the focus to the first opener after dialogs that took each other's place", async () => {
  const user = userEvent.setup();
  const screen = render(<Swapping />);
  const tile = screen.getByRole("button", { name: "Tile" });
  await user.click(tile);
  await user.click(screen.getByRole("button", { name: "Next" }));
  await user.click(screen.getByRole("button", { name: "Next" }));
  expect(screen.getByRole("dialog", { name: "Step 3" })).toBeTruthy();
  screen.getByRole("dialog").dispatchEvent(new Event("cancel", { cancelable: true }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await waitFor(() => expect(document.activeElement).toBe(tile));
});
