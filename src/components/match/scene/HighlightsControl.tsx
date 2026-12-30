import { useId } from "react";
import { useTranslation } from "react-i18next";

import { useSettingsStore } from "../../../store/settingsStore";
import { SegmentedControl } from "../../ui";
import { HIGHLIGHT_LEVELS } from "./scenePlayback";

/** How much of a match is shown on the pitch, remembered for every match. */
export function HighlightsControl() {
  const { t } = useTranslation();
  const labelId = useId();
  const { settings, updateSettings } = useSettingsStore();
  return (
    <div className="flex items-center gap-2">
      <span id={labelId} className="text-caption font-heading text-fg-muted">
        {t("match.scene.show")}
      </span>
      <SegmentedControl
        labelledBy={labelId}
        options={HIGHLIGHT_LEVELS.map(({ value, labelKey }) => ({ value, label: t(labelKey) }))}
        value={settings.match_highlights}
        onChange={(match_highlights) => {
          updateSettings({ match_highlights }).catch((error: unknown) => {
            console.error("Failed to save the match highlights setting:", error);
          });
        }}
      />
    </div>
  );
}
