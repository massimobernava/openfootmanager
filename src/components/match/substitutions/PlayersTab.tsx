// The Players tab: the two tables side by side, and the pitch beside them where there is room (the
// container is the dialog's content, so the choice follows the dialog's width, not the window's).
import { useState } from "react";

import type { ConditionStatus, PlayerRole } from "../../../store/types";
import { ShapeFailure } from "../ShapeFailure";
import type { EnginePlayerData } from "../types";
import { PlaceSelect } from "./PlaceSelect";
import { PlayerSheet } from "./PlayerSheet";
import { BenchTable, XiTable } from "./PlayerTables";
import type { SideView } from "./sideView";
import { SubsPitch } from "./SubsPitch";
import { SwapPreview } from "./SwapPreview";

export interface PlayersTabProps {
  view: SideView;
  sentOff: string[];
  conditionOf: (playerId: string) => ConditionStatus | undefined;
  moraleOf: (playerId: string) => number | undefined;
  numberOf: (playerId: string) => number | null | undefined;
  /** The bench player each starter lined up to come off is replaced by, by the starter's id. */
  comingOn: Record<string, { name: string; number: number | null | undefined }>;
  stagedOnIds: ReadonlySet<string>;
  substitutedOffIds: ReadonlySet<string>;
  selectedId: string | null;
  onSelect: (playerId: string) => void;
  canChoose: boolean;
  blockedReason: string | undefined;
  onChoose: (playerId: string) => void;
  onPreview: (playerId: string | null) => void;
  /** The starter chosen, with what the preview shows of him and the bench player under the pointer. */
  selected: EnginePlayerData | undefined;
  incoming: EnginePlayerData | undefined;
  roleAfter: PlayerRole | undefined;
  otherLine: boolean;
  selectedRole: string;
  selectedComingOff: boolean;
  /** A confirmation is in flight: nothing can be staged until the engine has answered. */
  locked: boolean;
  /** A change that moves starters is not answered yet: nobody else can trade places until it is. */
  moving: boolean;
  /** The engine's refusal of the last change that takes effect at once, if it refused. */
  shapeFailure: string | null;
  revision: string;
  onRole: (role: PlayerRole) => void;
  onSwapPlaces: (playerId: string, otherPlayerId: string) => void;
}

export function PlayersTab(props: PlayersTabProps) {
  const { view, sentOff, conditionOf, moraleOf, numberOf, comingOn, selectedId } = props;
  const { selected, incoming } = props;
  // A refused formation is told on the Shape tab, where it was asked for; a refused trade here.
  const [hasTraded, setHasTraded] = useState(false);
  // The keeper stays in goal: his gloves are not a place an outfielder trades for.
  const othersToTrade = view.team.players.filter(
    (player) =>
      player.id !== selected?.id &&
      player.position !== "Goalkeeper" &&
      selected?.position !== "Goalkeeper" &&
      !sentOff.includes(player.id),
  );
  const sheetOf = [selected, incoming].filter((player) => player !== undefined);
  // Two columns (the eleven; the bench) and, where the container is 64rem wide or
  // more, the pitch as a third beside them. Below that the pitch is left out: it only repeats the
  // eleven, and its tokens cannot be told apart in less than 14rem. The sheet of the chosen
  // man and the preview are strips under all of them; the tables take the rest of the height (`minmax(0, 1fr)`) and each scrolls inside itself.
  return (
    <div className="grid min-h-0 min-w-0 flex-1 grid-cols-[minmax(0,1fr)_minmax(0,1fr)] auto-rows-auto grid-rows-[minmax(0,1fr)] gap-3 @5xl:grid-cols-[16rem_minmax(0,1fr)_minmax(0,1fr)]">
      <div className="hidden min-h-0 @5xl:block">
        <SubsPitch
          formation={view.team.formation}
          players={view.team.players}
          sentOff={sentOff}
          conditionOf={conditionOf}
          yellows={view.yellows}
          knocks={view.knocks}
          numberOf={numberOf}
          comingOn={comingOn}
          selectedId={selectedId}
          onSelect={props.onSelect}
        />
      </div>
      <XiTable
        formation={view.team.formation}
        players={view.team.players}
        sentOff={sentOff}
        conditionOf={conditionOf}
        moraleOf={moraleOf}
        yellows={view.yellows}
        knocks={view.knocks}
        numberOf={numberOf}
        comingOn={comingOn}
        selectedId={selectedId}
        onSelect={props.onSelect}
      />
      <BenchTable
        players={view.bench}
        conditionOf={conditionOf}
        moraleOf={moraleOf}
        numberOf={numberOf}
        stagedOnIds={props.stagedOnIds}
        substitutedOffIds={props.substitutedOffIds}
        canChoose={props.canChoose}
        blockedReason={props.blockedReason}
        onChoose={props.onChoose}
        onPreview={props.onPreview}
      />
      {sheetOf.length > 0 ? <PlayerSheet players={sheetOf} revision={props.revision} /> : null}
      {selected ? (
        <SwapPreview
          selected={selected}
          admittedRoles={view.admittedRoles[selected.id] ?? []}
          incoming={incoming}
          sources={{ view, conditionOf, moraleOf, numberOf }}
          roleAfter={props.roleAfter}
          otherLine={props.otherLine}
          role={props.selectedRole}
          comingOff={props.selectedComingOff}
          locked={props.locked}
          onRole={props.onRole}
          places={
            <PlaceSelect
              player={selected}
              others={othersToTrade}
              disabled={props.locked || props.moving}
              onSwap={(otherId) => {
                setHasTraded(true);
                props.onSwapPlaces(selected.id, otherId);
              }}
            />
          }
        />
      ) : null}
      {hasTraded && props.shapeFailure ? (
        <div className="col-span-full">
          <ShapeFailure failure={props.shapeFailure} />
        </div>
      ) : null}
    </div>
  );
}
