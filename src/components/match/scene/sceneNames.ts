import type { Picture } from "./scenePlayback";

/** The size of the names under the men, and how far below them they are, in metres of pitch. */
export const NAME = { size: 1.5, below: 2.5 };

/** The width of a letter and the height of a line, as shares of the size: near enough to tell. */
const LETTER = 0.56;
const LINE = 1.05;

/** The name on the pitch, short enough to stand under a man: "J. Smith" is "Smith". */
export function nameOnPitch(name: string): string {
  return name.replace(/^(?:\S{1,2}\.\s*)+(?=\S)/u, "");
}

/**
 * Which names are read in full. Where two would lie on each other, the one of the man nearer the
 * ball is; whoever has it always comes first. The others are dimmed by the pitch.
 */
export function readableNames(picture: Picture, names: readonly string[]): boolean[] {
  const { ball, carrier, players } = picture;
  const away = players.map(([x, y], i) =>
    i === carrier ? -1 : Math.hypot(x - ball[0], y - ball[1]),
  );
  const nearestFirst = players.map((_, i) => i).sort((a, b) => away[a] - away[b]);
  const readable = players.map(() => false);
  const kept: number[] = [];
  for (const i of nearestFirst) {
    const isFree = kept.every((other) => {
      const apart = Math.abs(players[i][0] - players[other][0]);
      const reach = ((names[i].length + names[other].length) / 2) * LETTER * NAME.size;
      return apart >= reach || Math.abs(players[i][1] - players[other][1]) >= LINE * NAME.size;
    });
    if (!isFree) continue;
    readable[i] = true;
    kept.push(i);
  }
  return readable;
}
