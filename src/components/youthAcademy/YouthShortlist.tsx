// The youngsters the manager has put on the shortlist: each lives in the inbox message the backend
// opened for him, so the list is read from there and answers through it.
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { useYouthProspectOpinions } from "../../hooks/useYouthProspectOpinions";
import { formatDate } from "../../lib/dateFormatting";
import { calcAge, formatWeeklyWage } from "../../lib/helpers";
import { gameKnowledgeRevision } from "../../lib/playerKnowledge";
import { naturalPositionOf } from "../../lib/positions";
import { ratingTierClass } from "../../lib/ratingTier";
import { resolveMessageAction } from "../../services/inboxService";
import type { GameStateData } from "../../store/gameStore";
import { resolveTranslatedErrorMessage } from "../../utils/errorMessage";
import PlayerPositionBadge from "../PlayerPositionBadge";
import { bandWords } from "../playerProfile/PlayerProfilePotentialOpinion";
import { Button, Card, CardBody, CardHeader, CountryFlag, DataTable } from "../ui";
import { type ShortlistedYouth, shortlistedYouths } from "./youthShortlist.model";

interface YouthShortlistProps {
  gameState: GameStateData;
  onGameUpdate: (game: GameStateData) => void;
}

export default function YouthShortlist({ gameState, onGameUpdate }: YouthShortlistProps) {
  const { t, i18n } = useTranslation();
  const [deciding, setDeciding] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const youths = useMemo(() => shortlistedYouths(gameState.messages ?? []), [gameState.messages]);
  const revision = gameKnowledgeRevision(gameState);

  const decide = async (youth: ShortlistedYouth, option: "sign" | "discard") => {
    setDeciding(true);
    setError(null);
    try {
      const { game } = await resolveMessageAction(youth.messageId, youth.actionId, option);
      onGameUpdate(game);
    } catch (failure) {
      setError(resolveTranslatedErrorMessage(failure));
    } finally {
      setDeciding(false);
    }
  };

  const decisions = (youth: ShortlistedYouth) => (
    <div className="flex justify-end gap-2">
      {(["sign", "discard"] as const).map((option) => {
        const label = t(`be.msg.youthRecruitment.option.${option}.label`);
        return (
          <Button
            key={option}
            type="button"
            size="sm"
            variant={option === "sign" ? "primary" : "outline"}
            disabled={deciding}
            aria-label={`${label}: ${youth.player.full_name}`}
            onClick={() => {
              void decide(youth, option);
            }}
          >
            {label}
          </Button>
        );
      })}
    </div>
  );

  return (
    <Card>
      <CardHeader>{t("youthAcademy.shortlistTitle")}</CardHeader>
      <CardBody className="p-0">
        <p className="px-4 pt-4 text-body text-fg-muted">{t("youthAcademy.shortlistHint")}</p>
        {error ? (
          <p role="alert" className="px-4 pt-2 text-body text-danger">
            {error}
          </p>
        ) : null}
        <DataTable
          label={t("youthAcademy.shortlistTitle")}
          rows={youths}
          rowKey={(youth) => youth.player.id}
          rowName={(youth) => youth.player.full_name}
          empty={t("youthAcademy.shortlistNone")}
          primaryAside={({ player }) => (
            <CountryFlag code={player.nationality} locale={i18n.language} />
          )}
          columns={[
            {
              key: "name",
              header: t("youthAcademy.player"),
              primary: true,
              cell: ({ player }) => player.full_name,
            },
            {
              key: "position",
              header: t("youthAcademy.pos"),
              cell: ({ player }) => <PlayerPositionBadge position={naturalPositionOf(player)} />,
            },
            {
              key: "age",
              header: t("youthAcademy.age"),
              numeric: true,
              cell: ({ player }) => calcAge(player.date_of_birth),
            },
            {
              key: "opinion",
              header: t("playerProfile.potentialOpinion.scoutsOpinion"),
              wrap: true,
              cell: (youth) => <Opinion youth={youth} revision={revision} />,
            },
            {
              key: "report",
              header: t("youthAcademy.shortlistReport"),
              drawer: true,
              cell: ({ scout, date }) => `${scout} · ${formatDate(date, i18n.language)}`,
            },
            {
              key: "wage",
              header: t("finances.wagePerWeek"),
              numeric: true,
              drawer: true,
              cell: ({ player }) => formatWeeklyWage(player.wage ?? 0, "compact"),
            },
          ]}
          rowAction={{ header: t("common.actions"), cell: decisions }}
        />
      </CardBody>
    </Card>
  );
}

/** What the scout thinks he could become, in words and as a range. */
function Opinion({ youth, revision }: { youth: ShortlistedYouth; revision: string }) {
  const { t } = useTranslation();
  const opinion = useYouthProspectOpinions(youth.messageId, revision)[youth.player.id];
  if (!opinion) return <span className="text-fg-muted">–</span>;
  return (
    <>
      <span className={`font-semibold ${ratingTierClass(opinion.band, "text")}`}>
        {bandWords(opinion.band, t)}
      </span>
      <span className="ml-2 text-caption tabular-nums text-fg-muted">
        {t("playerProfile.potentialOpinion.range", { low: opinion.low, high: opinion.high })}
      </span>
    </>
  );
}
