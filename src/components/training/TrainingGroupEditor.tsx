import { Trash2, Users } from "lucide-react";
import { type KeyboardEvent, type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

import type { TrainingGroupData } from "../../services/trainingService";
import { Select } from "../ui";

/** The intensities the backend knows, from the lightest. */
const INTENSITIES = ["Low", "Medium", "High"] as const;

/** The choice, in the list of names, of writing another one. */
const TYPE_A_NAME = "__type__";

interface TrainingGroupEditorProps {
  group: TrainingGroupData;
  suggestedNames: readonly string[];
  /** What the group trains at while it sets no intensity of its own. */
  teamIntensity: string;
  isSaving: boolean;
  trainingFocusIds: readonly string[];
  /** The icon of the group's focus. */
  icon?: ReactNode;
  onChange: (change: Partial<TrainingGroupData>) => void;
  onRemove: () => void;
}

/** One training group: its name, its focus, its intensity, and the button that removes it. */
export default function TrainingGroupEditor({
  group,
  suggestedNames,
  teamIntensity,
  isSaving,
  trainingFocusIds,
  icon,
  onChange,
  onRemove,
}: TrainingGroupEditorProps) {
  const { t } = useTranslation();

  return (
    <div className="flex flex-wrap items-center gap-2 rounded-lg border border-line bg-inset px-3 py-1.5">
      <span className="text-fg-subtle [&>svg]:h-4 [&>svg]:w-4" aria-hidden="true">
        {icon ?? <Users />}
      </span>
      <GroupName
        name={group.name}
        suggestedNames={suggestedNames}
        isSaving={isSaving}
        onRename={(name) => onChange({ name })}
      />
      <Select
        value={group.focus}
        onChange={(event) => onChange({ focus: event.target.value })}
        disabled={isSaving}
        variant="muted"
        selectSize="xs"
        className="w-28"
        aria-label={`${group.name}: ${t("training.groups.groupFocus")}`}
      >
        {trainingFocusIds.map((focusId) => (
          <option key={focusId} value={focusId}>
            {t(`training.focuses.${focusId}.label`)}
          </option>
        ))}
      </Select>
      <Select
        value={group.intensity ?? ""}
        onChange={(event) => onChange({ intensity: event.target.value || null })}
        disabled={isSaving}
        variant="muted"
        selectSize="xs"
        className="w-52"
        aria-label={`${group.name}: ${t("training.intensity")}`}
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
      <span className="text-caption tabular-nums text-fg-subtle">{group.player_ids.length}</span>
      <button
        type="button"
        onClick={onRemove}
        disabled={isSaving}
        className="text-danger transition-colors disabled:opacity-50"
        title={t("training.groups.removeGroup")}
        aria-label={`${t("training.groups.removeGroup")}: ${group.name}`}
      >
        <Trash2 className="h-3 w-3" aria-hidden="true" />
      </button>
    </div>
  );
}

interface GroupNameProps {
  name: string;
  suggestedNames: readonly string[];
  isSaving: boolean;
  onRename: (name: string) => void;
}

/** The group's name, chosen from the list or typed. A typed one is saved once it is finished. */
function GroupName({ name, suggestedNames, isSaving, onRename }: GroupNameProps) {
  const { t } = useTranslation();
  // What is being typed; null while the name is chosen from the list.
  const [draft, setDraft] = useState<string | null>(null);
  const label = `${name}: ${t("training.groups.groupName")}`;

  if (draft === null) {
    return (
      <Select
        value={name}
        onChange={({ target }) => {
          if (target.value === TYPE_A_NAME) setDraft(name);
          else if (target.value !== name) onRename(target.value);
        }}
        disabled={isSaving}
        variant="muted"
        selectSize="xs"
        className="w-36"
        aria-label={label}
      >
        {[...new Set([name, ...suggestedNames])].map((option) => (
          <option key={option} value={option}>
            {option}
          </option>
        ))}
        <option value={TYPE_A_NAME}>{t("training.groups.typeName")}</option>
      </Select>
    );
  }

  const finish = () => {
    const typed = draft.trim();
    setDraft(null);
    if (typed && typed !== name) onRename(typed);
  };
  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") event.currentTarget.blur();
    if (event.key === "Escape") setDraft(null);
  };

  return (
    <input
      type="text"
      // The field takes the place of the list that was in use, so it takes its focus too.
      ref={(field) => field?.focus()}
      value={draft}
      maxLength={24}
      onChange={(event) => setDraft(event.target.value)}
      onFocus={(event) => event.target.select()}
      onBlur={finish}
      onKeyDown={handleKeyDown}
      aria-label={label}
      className="w-36 rounded border border-line bg-surface px-2 py-1 text-caption text-fg"
    />
  );
}
