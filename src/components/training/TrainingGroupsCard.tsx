import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { Plus } from "lucide-react";

import type { GameStateData, PlayerData, TeamData } from "../../store/gameStore";
import {
  setPlayerTrainingFocus,
  setTrainingGroups,
  type TrainingGroupData,
} from "../../services/trainingService";
import { translatePositionAbbreviation } from "../squad/SquadTab.helpers";
import { condColor } from "../../lib/playerConditionDisplay";
import { Card, CardBody, CardHeader, Select } from "../ui";
import TrainingGroupEditor from "./TrainingGroupEditor";
import {
  buildPlayerGroupMap,
  reassignPlayerTrainingGroup,
  sortTrainingRoster,
} from "./trainingGroupsModel";
import { naturalPositionOf } from "../../lib/positions";
import { usePositionTable } from "../../hooks/usePositionGroups";

type TrainingGroup = TrainingGroupData;

/** The group names offered, in the order a new group takes the first one free. */
const SUGGESTED_NAMES = ["5", "6", "3", "4", "0", "1", "2"] as const;

interface TrainingGroupsCardProps {
  team: TeamData | null;
  onGameUpdate?: (state: GameStateData) => void;
  roster: PlayerData[];
  isSaving: boolean;
  setIsSaving: (value: boolean) => void;
  trainingFocusIds: readonly string[];
  trainingFocusIcons: Record<string, React.ReactNode>;
}

export default function TrainingGroupsCard({
  team,
  onGameUpdate,
  roster,
  isSaving,
  setIsSaving,
  trainingFocusIds,
  trainingFocusIcons,
}: TrainingGroupsCardProps) {
  const { t } = useTranslation();
  const positions = usePositionTable();
  const groups: TrainingGroup[] = team?.training_groups ?? [];
  const teamFocus = team?.training_focus || "Physical";

  const saveGroups = useCallback(
    async (nextGroups: TrainingGroup[]) => {
      setIsSaving(true);
      try {
        const updated = await setTrainingGroups(nextGroups);
        onGameUpdate?.(updated);
      } catch (error) {
        console.error("Failed to save training groups:", error);
      } finally {
        setIsSaving(false);
      }
    },
    [onGameUpdate, setIsSaving],
  );

  const suggestedNames = SUGGESTED_NAMES.map((id) => t(`training.groups.defaultGroupNames.${id}`));

  const addGroup = () => {
    if (groups.length >= 5) {
      return;
    }

    const taken = new Set(groups.map((group) => group.name));
    const defaultName = suggestedNames.find((name) => !taken.has(name)) ?? suggestedNames[0];

    saveGroups([
      ...groups,
      {
        id: `grp_${Date.now()}`,
        name: defaultName,
        focus: "Physical",
        player_ids: [],
      },
    ]);
  };

  const removeGroup = (groupId: string) => {
    saveGroups(groups.filter((group) => group.id !== groupId));
  };

  const updateGroup = (groupId: string, change: Partial<TrainingGroup>) => {
    saveGroups(groups.map((group) => (group.id === groupId ? { ...group, ...change } : group)));
  };

  const setPlayerFocus = async (playerId: string, focus: string) => {
    setIsSaving(true);
    try {
      const updated = await setPlayerTrainingFocus(playerId, focus || null);
      onGameUpdate?.(updated);
    } catch (error) {
      console.error("Failed to set player training focus:", error);
    } finally {
      setIsSaving(false);
    }
  };

  const setPlayerGroup = (playerId: string, groupId: string) => {
    saveGroups(reassignPlayerTrainingGroup(groups, playerId, groupId));
  };

  const playerGroupMap = buildPlayerGroupMap(groups);
  const sortedRoster = sortTrainingRoster(roster, positions);

  return (
    <Card>
      <CardHeader
        action={
          groups.length < 5 ? (
            <button
              type="button"
              onClick={addGroup}
              disabled={isSaving}
              className="flex items-center gap-1.5 text-xs font-heading font-bold uppercase tracking-wider text-primary-500 hover:text-primary-400 transition-colors disabled:opacity-50"
            >
              <Plus className="w-4 h-4" /> {t("training.groups.addGroup")}
            </button>
          ) : null
        }
      >
        {t("training.groups.trainingGroups")}
      </CardHeader>
      <CardBody>
        {groups.length > 0 && (
          <div className="flex flex-wrap gap-2 mb-4">
            {groups.map((group) => (
              <TrainingGroupEditor
                key={group.id}
                group={group}
                suggestedNames={suggestedNames}
                teamIntensity={team?.training_intensity || "Medium"}
                isSaving={isSaving}
                trainingFocusIds={trainingFocusIds}
                icon={trainingFocusIcons[group.focus]}
                onChange={(change) => updateGroup(group.id, change)}
                onRemove={() => removeGroup(group.id)}
              />
            ))}
          </div>
        )}

        {groups.length === 0 ? (
          <p className="text-sm text-gray-500 dark:text-gray-400 mb-3">
            {t("training.groups.noGroups")}
          </p>
        ) : (
          <div className="overflow-x-auto rounded-lg border border-gray-200 dark:border-navy-600">
            <table className="w-full text-left text-sm">
              <thead>
                <tr className="bg-gray-50 dark:bg-navy-700/50">
                  <th className="py-2 px-3 text-[10px] font-heading font-bold uppercase tracking-widest text-gray-500 dark:text-gray-400">
                    {t("common.player")}
                  </th>
                  <th className="py-2 px-3 text-[10px] font-heading font-bold uppercase tracking-widest text-gray-500 dark:text-gray-400">
                    {t("common.position")}
                  </th>
                  <th className="py-2 px-3 text-[10px] font-heading font-bold uppercase tracking-widest text-gray-500 dark:text-gray-400">
                    {t("common.condition")}
                  </th>
                  <th className="py-2 px-3 text-[10px] font-heading font-bold uppercase tracking-widest text-gray-500 dark:text-gray-400">
                    {t("training.groups.group")}
                  </th>
                  <th className="py-2 px-3 text-[10px] font-heading font-bold uppercase tracking-widest text-gray-500 dark:text-gray-400">
                    {t("training.effectiveFocus")}
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-gray-100 dark:divide-navy-600">
                {sortedRoster.map((player) => {
                  const playerGroup = playerGroupMap.get(player.id);
                  const hasIndividualFocus = !!player.training_focus;
                  const fallbackFocus = playerGroup ? playerGroup.focus : teamFocus;

                  return (
                    <tr
                      key={player.id}
                      className="hover:bg-gray-50 dark:hover:bg-navy-700/30 transition-colors"
                    >
                      <td className="py-1.5 px-3 text-sm font-medium text-gray-800 dark:text-gray-200 truncate max-w-[160px]">
                        {player.match_name}
                        {player.jersey_number != null ? ` (#${player.jersey_number})` : ""}
                      </td>
                      <td className="py-1.5 px-3 text-xs text-gray-500 dark:text-gray-400">
                        {translatePositionAbbreviation(t, naturalPositionOf(player))}
                      </td>
                      <td
                        className={`py-1.5 px-3 text-xs font-heading font-bold tabular-nums ${condColor(player.condition)}`}
                      >
                        {Math.round(player.condition)}%
                      </td>
                      <td className="py-1.5 px-3">
                        <Select
                          value={playerGroup?.id || ""}
                          onChange={(event) => setPlayerGroup(player.id, event.target.value)}
                          disabled={isSaving}
                          variant="muted"
                          selectSize="xs"
                          fullWidth
                          wrapperClassName="w-full max-w-[120px]"
                        >
                          <option value="">{t("training.groups.teamDefault")}</option>
                          {groups.map((group) => (
                            <option key={group.id} value={group.id}>
                              {group.name}
                            </option>
                          ))}
                        </Select>
                      </td>
                      <td className="py-1.5 px-3">
                        <Select
                          value={player.training_focus || ""}
                          onChange={(event) => setPlayerFocus(player.id, event.target.value)}
                          disabled={isSaving}
                          variant={hasIndividualFocus ? "highlighted" : "placeholder"}
                          selectSize="xs"
                          fullWidth
                          wrapperClassName="w-full max-w-[110px]"
                        >
                          <option value="">{t(`training.focuses.${fallbackFocus}.label`)} ↩</option>
                          {trainingFocusIds.map((focusId) => (
                            <option key={focusId} value={focusId}>
                              {t(`training.focuses.${focusId}.label`)}
                            </option>
                          ))}
                        </Select>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
        <p className="text-xs text-gray-400 dark:text-gray-500 mt-3">
          {t("training.groups.trainingGroupsDesc")}
        </p>
      </CardBody>
    </Card>
  );
}
