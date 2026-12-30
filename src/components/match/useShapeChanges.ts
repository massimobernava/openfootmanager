// Formation, play style and place changes a manager makes in a live match, and the engine's refusal of one.
import { useState } from "react";

import { extractErrorMessage } from "../../utils/errorText";
import { sendMatchCommand } from "./matchCommands";
import type { MatchSnapshot } from "./types";

/**
 * The changes that take effect at once, for the manager's side (`null`: a spectator, so
 * nothing is sent). A refusal is kept as the engine's translation key, for `ShapeFailure` to say in
 * words, until the next change goes through; the screen's snapshot is passed on only for a change
 * the engine took.
 *
 * `formationPending` is true until every formation or place request has been answered and its snapshot
 * passed on: until then the screen does not yet know which slot each starter will stand in, so
 * nothing that depends on the slots may be sent behind it.
 */
export function useShapeChanges(
  side: "Home" | "Away" | null,
  onSnapshot: (snapshot: MatchSnapshot) => void,
) {
  const [failure, setFailure] = useState<string | null>(null);
  const [formationRequests, setFormationRequests] = useState(0);

  async function send(command: Record<string, unknown>) {
    if (!side) return;
    try {
      onSnapshot(await sendMatchCommand(command));
      setFailure(null);
    } catch (error) {
      console.error("Shape change failed:", error);
      setFailure(extractErrorMessage(error, String(error)));
    }
  }

  /** Sends a change that moves starters to other slots. */
  async function sendMoving(command: Record<string, unknown>) {
    if (!side) return;
    setFormationRequests((pending) => pending + 1);
    try {
      await send(command);
    } finally {
      setFormationRequests((pending) => pending - 1);
    }
  }

  return {
    failure,
    formationPending: formationRequests > 0,
    changeFormation: (formation: string) => sendMoving({ ChangeFormation: { side, formation } }),
    /** Two men on the pitch take each other's place. */
    swapPlaces: (playerId: string, otherPlayerId: string) =>
      sendMoving({
        SwapPlaces: { side, player_id: playerId, other_player_id: otherPlayerId },
      }),
    changePlayStyle: (playStyle: string) =>
      send({ ChangePlayStyle: { side, play_style: playStyle } }),
  };
}
