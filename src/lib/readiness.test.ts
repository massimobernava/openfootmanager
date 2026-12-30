import { describe, expect, it } from "vitest";

import { ratingWhenPicked } from "./readiness";

describe("ratingWhenPicked", () => {
  it("picks a far better man who is somewhat tired before a fresh reserve", () => {
    const star = { ovr: 80, condition: 75 };
    const reserve = { ovr: 70, condition: 100 };
    expect(ratingWhenPicked(star)).toBeGreaterThan(ratingWhenPicked(reserve));
  });

  it("picks the fresh man of two who are close", () => {
    const tired = { ovr: 80, condition: 75 };
    const fresh = { ovr: 77, condition: 100 };
    expect(ratingWhenPicked(fresh)).toBeGreaterThan(ratingWhenPicked(tired));
  });

  it("gives the same figure as the backend", () => {
    expect(ratingWhenPicked({ ovr: 80, condition: 75 })).toBeCloseTo(74, 9);
  });
});
