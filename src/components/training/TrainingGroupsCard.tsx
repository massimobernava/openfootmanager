import { useTranslation } from "react-i18next";
import { Plus, Trash2, Users } from "lucide-react";

import type { TrainingFocus } from "../../store/generated/TrainingFocus";
import type { TrainingIntensity } from "../../store/generated/TrainingIntensity";
import { useGameStore, type PlayerData, type TeamData } from "../../store/gameStore";
import {
  setPlayerTrainingFocus,
  setTrainingGroups,
  type TrainingGroupData,
} from "../../services/trainingService";
import { translatePositionAbbreviation } from "../squad/SquadTab.helpers";
import { useConditionBands } from "../../hooks/useConditionBands";
import { Card, CardBody, CardHeader, Select, toneTextClass } from "../ui";
import {
  buildPlayerGroupMap,
  reassignPlayerTrainingGroup,
  sortTrainingRoster,
} from "./trainingGroupsModel";
import { naturalPositionOf } from "../../lib/positions";
import { usePositionTable } from "../../hooks/usePositionGroups";
import GroupNameInput from "./GroupNameInput";
import type { TrainingChange, TrainingSaveKind } from "./useTrainingSave";

type TrainingGroup = TrainingGroupData;
const MAX_TRAINING_GROUPS = 5;

/** The intensities a group can train at, from the lightest. */
const INTENSITIES: readonly TrainingIntensity[] = ["Low", "Medium", "High"];

/** The group names offered, in the order a new group takes the first one free. */
const SUGGESTED_NAMES = ["5", "6", "3", "4", "0", "1", "2"] as const;

interface TrainingGroupsCardProps {
  team: TeamData | null;
  save: (change: TrainingChange, kind?: TrainingSaveKind) => Promise<void>;
  roster: PlayerData[];
  isSaving: boolean;
  trainingFocusIds: readonly TrainingFocus[];
  trainingFocusIcons: Record<string, React.ReactNode>;
}

type EditGroups = (
  edit: (saved: TrainingGroup[]) => TrainingGroup[] | undefined,
  kind?: TrainingSaveKind,
) => Promise<void>;

interface TrainingGroupEditorProps {
  group: TrainingGroup;
  suggestedNames: readonly string[];
  /** What the group trains at while it sets no intensity of its own. */
  teamIntensity: TrainingIntensity;
  icon: React.ReactNode;
  trainingFocusIds: readonly TrainingFocus[];
  isSaving: boolean;
  editGroups: EditGroups;
}

function TrainingGroupEditor({
  group,
  suggestedNames,
  teamIntensity,
  icon,
  trainingFocusIds,
  isSaving,
  editGroups,
}: TrainingGroupEditorProps) {
  const { t } = useTranslation();
  const updateGroup = (change: Partial<Pick<TrainingGroup, "name" | "focus" | "intensity">>) =>
    editGroups(
      (saved) => saved.map((item) => (item.id === group.id ? { ...item, ...change } : item)),
      "name" in change ? "rename" : "edit",
    );

  return (
    <div className="flex flex-wrap items-center gap-2 bg-sunken border border-line rounded-lg px-3 py-1.5">
      <div className="text-fg-muted">
        {icon ? (
          <span className="[&>svg]:w-4 [&>svg]:h-4">{icon}</span>
        ) : (
          <Users className="w-4 h-4" />
        )}
      </div>
      <GroupNameInput name={group.name} onRename={(name) => updateGroup({ name })} />
      <Select
        aria-label={`${t("training.groups.chooseName")} — ${group.name}`}
        value=""
        onChange={(event) => {
          const name = event.target.value;
          if (name && name !== group.name) void updateGroup({ name });
        }}
        disabled={isSaving}
        variant="muted"
        selectSize="xs"
        className="w-36"
      >
        <option value="">{t("training.groups.chooseName")}</option>
        {suggestedNames.map((name) => (
          <option key={name} value={name}>
            {name}
          </option>
        ))}
      </Select>
      <Select
        aria-label={`${t("training.groups.groupFocus")} — ${group.name}`}
        value={group.focus}
        onChange={(event) => updateGroup({ focus: event.target.value as TrainingFocus })}
        disabled={isSaving}
        variant="muted"
        selectSize="xs"
        className="w-28"
      >
        {trainingFocusIds.map((focusId) => (
          <option key={focusId} value={focusId}>
            {t(`training.focuses.${focusId}.label`)}
          </option>
        ))}
      </Select>
      <Select
        aria-label={`${t("training.intensity")} — ${group.name}`}
        value={group.intensity ?? ""}
        onChange={(event) =>
          updateGroup({ intensity: (event.target.value as TrainingIntensity | "") || null })
        }
        disabled={isSaving}
        variant="muted"
        selectSize="xs"
        className="w-52"
      >
        <option value="">
          {t("training.groups.teamIntensity", {
            intensity: t(`training.intensities.${teamIntensity}.label`),
          })}
        </option>
        {INTENSITIES.map((intensity) => (
          <option key={intensity} value={intensity}>
            {t(`training.intensities.${intensity}.label`)}
          </option>
        ))}
      </Select>
      <span className="text-caption text-fg-muted tabular-nums">{group.player_ids.length}</span>
      <button
        type="button"
        onClick={() => editGroups((saved) => saved.filter((item) => item.id !== group.id))}
        disabled={isSaving}
        className="text-danger hover:bg-danger-tint rounded disabled:opacity-50 focus:outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-page"
        aria-label={t("training.groups.removeGroup")}
        title={t("training.groups.removeGroup")}
      >
        <Trash2 className="w-3 h-3" />
      </button>
    </div>
  );
}

export default function TrainingGroupsCard({
  team,
  save,
  roster,
  isSaving,
  trainingFocusIds,
  trainingFocusIcons,
}: TrainingGroupsCardProps) {
  const { t } = useTranslation();
  const positions = usePositionTable();
  const conditionOf = useConditionBands();
  const careerEpoch = useGameStore((state) => state.careerEpoch);
  const groups: TrainingGroup[] = team?.training_groups ?? [];
  const canAddGroup = groups.length < MAX_TRAINING_GROUPS;
  const teamFocus = team?.training_focus || "Physical";

  const editGroups: EditGroups = (edit, kind) =>
    save((previous) => {
      // The command replaces every group. Apply a waiting edit to the list the last save returned.
      const saved = previous?.teams.find((club) => club.id === team?.id)?.training_groups ?? groups;
      const updated = edit(saved);
      return updated && setTrainingGroups(updated);
    }, kind);

  const suggestedNames = SUGGESTED_NAMES.map((id) => t(`training.groups.defaultGroupNames.${id}`));

  const addGroup = () =>
    editGroups((saved) => {
      if (saved.length >= MAX_TRAINING_GROUPS) return;
      const taken = new Set(saved.map((group) => group.name));
      return [
        ...saved,
        {
          id: `grp_${Date.now()}`,
          name: suggestedNames.find((name) => !taken.has(name)) ?? suggestedNames[0],
          focus: "Physical",
          player_ids: [],
        },
      ];
    });

  const setPlayerFocus = (playerId: string, focus: TrainingFocus | "") =>
    save(() => setPlayerTrainingFocus(playerId, focus || null));

  const setPlayerGroup = (playerId: string, groupId: string) => {
    editGroups((saved) => reassignPlayerTrainingGroup(saved, playerId, groupId));
  };

  const playerGroupMap = buildPlayerGroupMap(groups);
  const sortedRoster = sortTrainingRoster(roster, positions);

  return (
    <Card>
      <CardHeader
        action={
          canAddGroup ? (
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
        <p role="status" className="text-xs text-fg-muted">
          {!canAddGroup && t("training.groups.maxGroups")}
        </p>
        {groups.length > 0 && (
          <div className="flex flex-wrap gap-2 mb-4">
            {groups.map((group) => (
              <TrainingGroupEditor
                key={`${careerEpoch}/${team?.id}/${group.id}`}
                group={group}
                suggestedNames={suggestedNames}
                teamIntensity={team?.training_intensity ?? "Medium"}
                icon={trainingFocusIcons[group.focus]}
                trainingFocusIds={trainingFocusIds}
                isSaving={isSaving}
                editGroups={editGroups}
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
                        className={`py-1.5 px-3 text-xs font-heading font-bold tabular-nums ${toneTextClass(conditionOf(player.condition))}`}
                      >
                        {Math.round(player.condition)}%
                      </td>
                      <td className="py-1.5 px-3">
                        <Select
                          aria-label={`${t("training.groups.group")} — ${player.match_name}`}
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
                          aria-label={`${t("training.effectiveFocus")} — ${player.match_name}`}
                          value={player.training_focus || ""}
                          onChange={(event) =>
                            setPlayerFocus(player.id, event.target.value as TrainingFocus | "")
                          }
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
