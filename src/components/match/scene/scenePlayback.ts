import type { ClipFrame } from "../../../store/generated/ClipFrame";
import type { ClipMoment } from "../../../store/generated/ClipMoment";
import type { SceneClip } from "../../../store/generated/SceneClip";
import type { SceneHeadline } from "../../../store/generated/SceneHeadline";
import type { SceneDetail } from "../../../store/generated/SceneDetail";
import { contrastRatio, parseColor } from "../../../lib/colorContrast";
import type { AppSettings } from "../../../store/settingsStore";
import type { MatchPace } from "../MatchSpeedControl";
import type { MatchEvent } from "../types";

/** How much of a match is shown: the player's setting. */
export type MatchHighlights = AppSettings["match_highlights"];

export const HIGHLIGHT_LEVELS: readonly { value: MatchHighlights; labelKey: string }[] = [
  { value: "goals", labelKey: "match.scene.showGoals" },
  { value: "chances", labelKey: "match.scene.showChances" },
  { value: "attacks", labelKey: "match.scene.showAttacks" },
];

/** What each setting asks the backend for; every level takes in the ones before it. */
export const DETAIL_OF: Record<MatchHighlights, SceneDetail> = {
  goals: "Goals",
  chances: "Chances",
  attacks: "Promising",
};

const DETAILS: readonly SceneDetail[] = ["Goals", "BigChances", "Chances", "Promising"];

/** Whether a scene of this detail is shown to somebody who asks for `wanted`. */
export function isShownAt(wanted: MatchHighlights, detail: SceneDetail): boolean {
  return DETAILS.indexOf(detail) <= DETAILS.indexOf(DETAIL_OF[wanted]);
}

/** A scene in a few words: how it began, how it ended, and what else came of it. */
export function sceneInWords(scene: SceneHeadline, t: (key: string) => string): string {
  return [
    t(`match.scene.began.${scene.began}`),
    t(`match.scene.outcome.${scene.outcome}`),
    scene.sent_off && t("match.scene.sentOff"),
    scene.hurt && t("match.scene.injury"),
  ]
    .filter(Boolean)
    .join(" · ");
}

/** The scene that tells of an event of the report, if it was one worth keeping. */
export function sceneOf(
  event: Pick<MatchEvent, "minute" | "event_type" | "player_id">,
  scenes: readonly SceneHeadline[],
): SceneHeadline | undefined {
  return scenes.find(
    (scene) =>
      scene.minute === event.minute &&
      scene.tells.some(
        ({ kind, player_id }) => kind === event.event_type && player_id === event.player_id,
      ),
  );
}

/** Seconds of the scene that go by in one, at each speed of the match. Max shows no scenes. */
export const SCENE_SPEED: Record<Exclude<MatchPace, "instant">, number> = {
  slow: 0.5,
  normal: 1,
  fast: 2,
};

/** Seconds the last picture stays, so a goal is seen going in. */
export const HOLD_SECONDS = 1.2;

type Place = [number, number];

export interface Picture {
  ball: Place;
  players: Place[];
  carrier: number | null;
}

/** Where everybody comes from when a scene follows straight on from the one before. */
export interface Lead {
  ball: Place;
  players: Place[];
  seconds: number;
}

/** The shortest a lead lasts, and the fastest anybody covers it, in metres a second. */
const LEAD = { atLeast: 1, run: 14 };

export function lastTime(clip: SceneClip): number {
  return clip.frames[clip.frames.length - 1]?.time ?? 0;
}

/**
 * The way from where `before` left everybody to where `clip` starts, when the ball never went dead
 * between the two: without it they would jump. A man who was not there is where he starts.
 */
export function leadInto(before: SceneClip | null, clip: SceneClip): Lead | null {
  const end = before?.frames[before.frames.length - 1];
  const start = clip.frames[0];
  if (!before || !end || !start) return null;
  if (!clip.follows_on || clip.scene.index !== before.scene.index + 1) return null;
  const were = new Map(before.players.map((player, i) => [player.id, end.players[i]]));
  const players = clip.players.map((player, i) => were.get(player.id) ?? start.players[i]);
  const furthest = Math.max(
    ...players.map(([x, y], i) => Math.hypot(x - start.players[i][0], y - start.players[i][1])),
  );
  return { ball: end.ball, players, seconds: Math.max(LEAD.atLeast, furthest / LEAD.run) };
}

function between(from: Place, to: Place, share: number): Place {
  return [from[0] + (to[0] - from[0]) * share, from[1] + (to[1] - from[1]) * share];
}

function mix(from: Picture, to: Picture, share: number): Picture {
  return {
    ball: between(from.ball, to.ball, share),
    players: from.players.map((place, i) => between(place, to.players[i], share)),
    carrier: from.carrier,
  };
}

/** The frame playing at `time`: the last one that has begun. */
function frameAt(frames: readonly ClipFrame[], time: number): number {
  let low = 0;
  let high = frames.length - 1;
  while (low < high) {
    const middle = Math.ceil((low + high) / 2);
    if (frames[middle].time <= time) low = middle;
    else high = middle - 1;
  }
  return low;
}

/** Everybody's place `time` seconds into the scene; before nought, on the way in from the last. */
export function pictureAt(clip: SceneClip, time: number, lead: Lead | null): Picture {
  const { frames } = clip;
  if (time < 0 && lead) {
    const gone = Math.min(1, Math.max(0, 1 + time / lead.seconds));
    const eased = gone * gone * (3 - 2 * gone);
    return mix({ ...lead, carrier: null }, frames[0], eased);
  }
  const index = frameAt(frames, time);
  const next = frames[index + 1];
  if (!next) return frames[index];
  const share = Math.max(0, (time - frames[index].time) / (next.time - frames[index].time));
  return mix(frames[index], next, Math.min(1, share));
}

/** What has just happened, for the line under the pitch. */
export function momentAt(clip: SceneClip, time: number): ClipMoment | null {
  return clip.moments.reduce<ClipMoment | null>(
    (latest, moment) => (moment.time <= time ? moment : latest),
    null,
  );
}

interface KitColors {
  primary?: string;
  secondary?: string;
}

const FALLBACK_KITS = { home: "#10b981", away: "#6366f1" };
const CHANGE_KITS = ["#ffffff", "#111827"];

/** How far apart two colours are, 0 to 1. */
function distance(first: string, second: string): number {
  const [a, b] = [parseColor(first), parseColor(second)];
  if (!a || !b) return 0;
  const channels = Math.hypot(a.r - b.r, a.g - b.g, a.b - b.b) / 442;
  return Math.max(channels, (contrastRatio(a, b) - 1) / 20);
}

/** Closer than this, two kits are the same to somebody following the ball. */
const TELL_APART = 0.35;

/** The colour each side plays in: the visitors change theirs when the two would look alike. */
export function kitsFor(home?: KitColors, away?: KitColors): { home: string; away: string } {
  const homeKit = home?.primary && parseColor(home.primary) ? home.primary : FALLBACK_KITS.home;
  const theirs = [away?.primary, away?.secondary, FALLBACK_KITS.away, ...CHANGE_KITS];
  const awayKit = theirs.find(
    (kit): kit is string => Boolean(kit) && distance(kit as string, homeKit) >= TELL_APART,
  );
  return { home: homeKit, away: awayKit ?? FALLBACK_KITS.away };
}
