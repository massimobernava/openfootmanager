import type { SceneClip } from "../../../store/generated/SceneClip";

/** A scene of two men, two seconds long: the first shoots at one, the ball is in at two. */
export function sceneClip(
  scene: Partial<SceneClip["scene"]> = {},
  clip: Partial<SceneClip> = {},
): SceneClip {
  const man = (id: string, at_home: boolean) => ({
    id,
    name: id,
    at_home,
    keeper: false,
    captain: false,
    booked: false,
  });
  const frame = (time: number, ball: [number, number], carrier: number | null) => ({
    time,
    ball,
    carrier,
    players: [
      [80 + time, 30],
      [100, 34],
    ] as [number, number][],
  });
  return {
    scene: {
      index: 0,
      minute: 45,
      at_home: true,
      began: "corner",
      outcome: "Goal",
      home_goals: 1,
      away_goals: 0,
      detail: "Goals",
      sent_off: false,
      hurt: false,
      tells: [{ kind: "Goal", player_id: "Bruno" }],
      ...scene,
    },
    follows_on: false,
    players: [man("Bruno", true), man("Carlo", false)],
    frames: [frame(0, [80, 30], 0), frame(1, [81, 30], null), frame(2, [105, 34], null)],
    moments: [
      { time: 1, kind: "Shot", player: 0 },
      { time: 2, kind: "Goal", player: 0 },
    ],
    ...clip,
  };
}
