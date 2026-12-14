import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { ColumnsBar } from "./ColumnsBar";

const button = (name: string | RegExp) => screen.getByRole<HTMLButtonElement>("button", { name });

it("begins from the columns that are shown", async () => {
  const onChange = vi.fn();
  render(<ColumnsBar columns={undefined} shown={12} most={12} onChange={onChange} />);
  expect(button(/^Automatic/).disabled).toBe(true);
  expect(button("More columns").disabled).toBe(true);
  await userEvent.click(button("Fewer columns"));
  expect(onChange).toHaveBeenCalledExactlyOnceWith(10);
});

it("gives the places back to the portal", async () => {
  const onChange = vi.fn();
  render(<ColumnsBar columns={6} shown={6} most={12} onChange={onChange} />);
  expect(button("Fewer columns").disabled).toBe(true);
  await userEvent.click(button(/^Columns: 6/));
  expect(onChange).toHaveBeenCalledExactlyOnceWith(undefined);
});

it("goes straight to a grid that fits a narrower screen", async () => {
  const onChange = vi.fn();
  render(<ColumnsBar columns={12} shown={8} most={8} onChange={onChange} />);
  await userEvent.click(button("Fewer columns"));
  expect(onChange).toHaveBeenCalledExactlyOnceWith(8);
});
