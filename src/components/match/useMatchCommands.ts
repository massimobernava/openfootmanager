import { useState } from "react";

import type { MatchSnapshot } from "./types";
import { useShapeChanges } from "./useShapeChanges";

interface UseMatchCommandsArgs {
  userSide: "Home" | "Away" | null;
  isSpectator: boolean;
  onSnapshotUpdate: (snap: MatchSnapshot) => void;
}

/**
 * The in-match commands a manager can send from the live screen at once (formation and play style),
 * and the visibility of the substitutions dialog. Swaps and roles are staged and sent by the
 * dialog itself. Kept out of `MatchLive` so the screen carries only the match's lifecycle.
 */
export function useMatchCommands({
  userSide,
  isSpectator,
  onSnapshotUpdate,
}: UseMatchCommandsArgs) {
  const [showSubPanel, setShowSubPanel] = useState(false);
  // The player whose name opened the dialog, if one did.
  const [subPanelPlayerId, setSubPanelPlayerId] = useState<string | null>(null);
  const shape = useShapeChanges(isSpectator ? null : userSide, onSnapshotUpdate);

  return {
    showSubPanel,
    subPanelPlayerId,
    toggleSubPanel: () => {
      setSubPanelPlayerId(null);
      setShowSubPanel((shown) => !shown);
    },
    openSubPanelOn: (playerId: string) => {
      setSubPanelPlayerId(playerId);
      setShowSubPanel(true);
    },
    handleFormationChange: shape.changeFormation,
    handlePlayStyleChange: shape.changePlayStyle,
    swapPlaces: shape.swapPlaces,
    shapeFailure: shape.failure,
    formationPending: shape.formationPending,
  };
}
