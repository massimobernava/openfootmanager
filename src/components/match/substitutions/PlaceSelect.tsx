import { useTranslation } from "react-i18next";

import { Select } from "../../ui";
import type { EnginePlayerData } from "../types";

/**
 * Has a starter trade places with another man on the pitch. Not a value but an action: it takes
 * effect at once, like a formation, and the select goes back to its prompt.
 */
export function PlaceSelect({
  player,
  others,
  disabled,
  onSwap,
}: {
  player: EnginePlayerData;
  /** The men he may trade places with. */
  others: readonly EnginePlayerData[];
  disabled: boolean;
  onSwap: (otherId: string) => void;
}) {
  const { t } = useTranslation();
  return (
    <Select
      selectSize="xs"
      value=""
      disabled={disabled || others.length === 0}
      title={t("substitutions.appliesNow")}
      onChange={(event) => {
        if (event.target.value !== "") onSwap(event.target.value);
      }}
      aria-label={t("substitutions.swapPlacesFor", { player: player.name })}
    >
      <option value="">{t("substitutions.swapPlaces")}</option>
      {others.map((other) => (
        <option key={other.id} value={other.id}>
          {other.name}
        </option>
      ))}
    </Select>
  );
}
