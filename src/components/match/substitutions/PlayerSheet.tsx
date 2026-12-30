// What the chosen men are good at: the starter's attributes and, beside them, those of the bench
// player under the pointer, so a change is not made from memory. The figures are the match's own;
// the bands and what each man is worth by position are the backend's.
import { useTranslation } from "react-i18next";

import { usePositionRatings } from "../../../hooks/usePositionRatings";
import { useRatingTiers } from "../../../hooks/useRatingTiers";
import { ratingTierClass } from "../../../lib/ratingTier";
import { attributeColumns } from "../../playerProfile/attributes/attributesTabModel";
import { translatePositionAbbreviation } from "../../squad/SquadTab.helpers";
import type { EnginePlayerData } from "../types";

/** What he is worth at the positions he plays: "RB 71 · CB 64"; nothing until it is known. */
function PositionsOf({ player, revision }: { player: EnginePlayerData; revision: string }) {
  const { t } = useTranslation();
  const answer = usePositionRatings(player.id, revision);
  const rows = answer.status === "answered" ? (answer.value?.rows ?? []) : [];
  return (
    <span className="truncate text-caption text-fg-muted">
      {rows
        .map((row) => `${translatePositionAbbreviation(t, row.position)} ${Math.round(row.rating)}`)
        .join(" · ")}
    </span>
  );
}

export interface PlayerSheetProps {
  /** One man, or the starter and the bench player he is compared with. */
  players: readonly EnginePlayerData[];
  revision: string;
}

export function PlayerSheet({ players, revision }: PlayerSheetProps) {
  const { t } = useTranslation();
  const tierOf = useRatingTiers();
  const [first] = players;
  if (!first) return null;
  // Two keepers are read as keepers; a keeper beside an outfielder has nothing of his to compare.
  const asKeepers = players.every((player) => player.position === "Goalkeeper");
  const sheets = players.map((player) => attributeColumns(player, asKeepers, t));
  return (
    <section
      aria-label={t("playerProfile.attributes")}
      className="col-span-full max-h-56 shrink-0 overflow-y-auto rounded-xl border border-line bg-panel px-3 py-2"
    >
      <div className="flex flex-wrap gap-x-6 gap-y-1 pb-1">
        {players.map((player) => (
          <span key={player.id} className="flex min-w-0 items-baseline gap-2 text-body">
            <span className="font-semibold">{player.name}</span>
            <PositionsOf player={player} revision={revision} />
          </span>
        ))}
      </div>
      <div className="grid grid-cols-3 gap-x-6">
        {sheets[0].map((column, group) => (
          <table key={column.label} className="w-full table-fixed self-start text-caption">
            <caption className="text-left font-heading font-bold uppercase tracking-label text-fg-muted">
              {column.label}
            </caption>
            <colgroup>
              <col />
              {players.map((player) => (
                <col key={player.id} className="w-10" />
              ))}
            </colgroup>
            <thead className="sr-only">
              <tr>
                <th scope="col">{t("playerProfile.attributes")}</th>
                {players.map((player) => (
                  <th key={player.id} scope="col">
                    {player.name}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {column.attrs.map((attribute, row) => (
                <tr key={attribute.key} className="border-t border-line">
                  <th scope="row" className="truncate text-left font-normal text-fg">
                    {attribute.name}
                  </th>
                  {players.map((player, index) => {
                    const value = Math.round(sheets[index][group].attrs[row].value);
                    return (
                      <td
                        key={player.id}
                        className={`text-right font-bold tabular-nums ${ratingTierClass(tierOf(value), "text")}`}
                      >
                        {value}
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
        ))}
      </div>
    </section>
  );
}
