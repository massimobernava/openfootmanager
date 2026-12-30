import { describe, expect, it } from "vitest";

import { sceneClip } from "./sceneFixtures";
import { isShownAt, kitsFor, leadInto, momentAt, pictureAt } from "./scenePlayback";

describe("scenePlayback", () => {
  /**
   * Given a scene
   * When it is looked at between two of its pictures, and past its end
   * Then everybody is on the way from one to the other, and stays where the last leaves him.
   */
  it("draws the way between two pictures and holds the last", () => {
    const clip = sceneClip();
    const halfway = pictureAt(clip, 1.5, null);
    expect(halfway.ball).toEqual([93, 32]);
    expect(halfway.players[0]).toEqual([81.5, 30]);
    expect(pictureAt(clip, 9, null).ball).toEqual([105, 34]);
  });

  /**
   * Given a scene that begins with the ball still in play
   * When it comes right after the one before, and when a scene between the two was not shown
   * Then the men move from where they were in the first case and start afresh in the second.
   */
  it("moves on from the scene before only when nothing was left out between them", () => {
    const before = sceneClip({ index: 4 });
    const after = sceneClip({ index: 5 }, { follows_on: true });
    const lead = leadInto(before, after);
    expect(lead?.ball).toEqual([105, 34]);
    expect(pictureAt(after, -(lead?.seconds ?? 0), lead).ball).toEqual([105, 34]);
    expect(pictureAt(after, 0, lead).ball).toEqual([80, 30]);
    expect(leadInto(before, sceneClip({ index: 6 }, { follows_on: true }))).toBeNull();
    expect(leadInto(before, sceneClip({ index: 5 }))).toBeNull();
  });

  /**
   * Given a scene with a shot and a goal
   * When its line is asked for before, between and after them
   * Then it is the last thing that happened.
   */
  it("tells the last thing that happened", () => {
    const clip = sceneClip();
    expect(momentAt(clip, 0.5)).toBeNull();
    expect(momentAt(clip, 1.5)?.kind).toBe("Shot");
    expect(momentAt(clip, 3)?.kind).toBe("Goal");
  });

  /**
   * Given a big chance and a promising attack
   * When only the goals, then the chances, then the main attacks are asked for
   * Then each level takes in the ones before it.
   */
  it("shows at each level what the ones before it show", () => {
    expect(isShownAt("goals", "BigChances")).toBe(false);
    expect(isShownAt("chances", "BigChances")).toBe(true);
    expect(isShownAt("chances", "Promising")).toBe(false);
    expect(isShownAt("attacks", "Promising")).toBe(true);
  });

  /**
   * Given two clubs in nearly the same red
   * When their kits are chosen
   * Then the visitors play in their second colour, or in another when that is alike too.
   */
  it("tells two sides of the same colour apart", () => {
    const red = { primary: "#cc0000", secondary: "#ffffff" };
    expect(kitsFor(red, { primary: "#d01010", secondary: "#0000aa" })).toEqual({
      home: "#cc0000",
      away: "#0000aa",
    });
    const away = kitsFor(red, { primary: "#d01010", secondary: "#c00000" }).away;
    expect(["#d01010", "#c00000"]).not.toContain(away);
    expect(kitsFor(red, { primary: "#0000aa" }).away).toBe("#0000aa");
  });
});
