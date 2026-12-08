import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { LevelMeter, levelFraction } from "./level-meter";

describe("LevelMeter", () => {
  it("maps dBFS to 0..1 and clamps", () => {
    expect(levelFraction(-90)).toBe(0);
    expect(levelFraction(0)).toBe(1);
    expect(levelFraction(-45)).toBe(0.5);
    expect(levelFraction(-200)).toBe(0);
    expect(levelFraction(12)).toBe(1);
    expect(levelFraction(Number.NaN)).toBe(0);
    expect(levelFraction(-Infinity)).toBe(0);
  });

  it("meter_uses_text_and_value_not_color_only", () => {
    render(<LevelMeter dbfs={-30} label="Level" />);
    expect(screen.getByText("-30 dBFS")).toBeInTheDocument();
    const m = screen.getByRole("meter", { name: "Level" });
    expect([m.getAttribute("aria-valuemin"), m.getAttribute("aria-valuemax"), m.getAttribute("aria-valuenow")]).toEqual(["-90", "0", "-30"]);
  });

  it("never shows values outside the scale", () => {
    render(<LevelMeter dbfs={Number.NEGATIVE_INFINITY} label="Level" />);
    expect(screen.getByText("-90 dBFS")).toBeInTheDocument();
  });
});
