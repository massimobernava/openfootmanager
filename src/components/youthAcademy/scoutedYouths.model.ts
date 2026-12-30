import type { MessageData, PlayerData } from "../../store/gameStore";

/** A youngster in a scout's report who has been neither signed nor discarded. */
export interface ScoutedYouth {
  player: PlayerData;
  /** The message that brought him, or the shortlist's, and the choice in it that is his. */
  messageId: string;
  actionId: string;
  scout: string;
  /** The day of the scout's report. */
  date: string;
}

/** Every youngster still to be decided about, the latest report first. */
export function undecidedYouths(messages: readonly MessageData[]): ScoutedYouth[] {
  return messages
    .flatMap((message) =>
      (message.context?.youth_prospects ?? []).flatMap((player) => {
        const action = message.actions.find(({ id }) => id === `prospect:${player.id}`);
        if (!action || action.resolved) return [];
        const { id: messageId, sender: scout, date } = message;
        return [{ player, messageId, actionId: action.id, scout, date }];
      }),
    )
    .sort((a, b) => b.date.localeCompare(a.date));
}
