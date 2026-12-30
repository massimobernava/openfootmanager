import { describe, expect, it } from "vitest";

import { nameOnPitch, readableNames } from "./sceneNames";

describe("sceneNames", () => {
  /**
   * Given names with initials, without, and of one word
   * When they are written on the pitch
   * Then the initials are left out and nothing else.
   */
  it.each([
    ["J. Smith", "Smith"],
    ["J. P. van Dijk", "van Dijk"],
    ["Marco Rossi", "Marco Rossi"],
    ["Pelé", "Pelé"],
    ["J.", "J."],
  ])("writes %s as %s", (name, written) => {
    expect(nameOnPitch(name)).toBe(written);
  });

  /**
   * Given three men close together and one far from them
   * When the ball is near the second, and then the third has it
   * Then of the three only the nearest to the ball is read, or whoever has it, and the far one is
   *   always read.
   */
  it("reads the man nearer the ball where names lie on each other", () => {
    const players: [number, number][] = [
      [50, 30],
      [51, 30.5],
      [52, 30],
      [80, 30],
    ];
    const names = ["Bianchi", "Verdi", "Rossi", "Neri"];
    const ball: [number, number] = [51, 31];
    expect(readableNames({ players, ball, carrier: null }, names)).toEqual([
      false,
      true,
      false,
      true,
    ]);
    expect(readableNames({ players, ball, carrier: 2 }, names)).toEqual([false, false, true, true]);
  });
});
