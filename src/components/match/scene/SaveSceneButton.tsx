import { Bookmark, BookmarkCheck } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import {
  forgetSavedScene,
  getSavedScenes,
  savedSceneId,
  saveScene,
} from "../../../services/matchSceneService";
import { resolveTranslatedErrorMessage } from "../../../utils/errorMessage";
import { Button } from "../../ui";

interface SaveSceneButtonProps {
  fixtureId: string;
  /** The scene on show. */
  index: number;
}

/** Keeps the scene on show among the replays, or lets it go again. */
export function SaveSceneButton({ fixtureId, index }: SaveSceneButtonProps) {
  const { t } = useTranslation();
  const [saved, setSaved] = useState<ReadonlySet<string>>(new Set());
  const [isBusy, setIsBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let isCancelled = false;
    getSavedScenes()
      .then((scenes) => {
        if (!isCancelled && Array.isArray(scenes)) setSaved(new Set(scenes.map(({ id }) => id)));
      })
      .catch((failure: unknown) => console.warn("Could not ask for the saved scenes:", failure));
    return () => {
      isCancelled = true;
    };
  }, []);

  const id = savedSceneId(fixtureId, index);
  const isSaved = saved.has(id);

  async function toggle() {
    setIsBusy(true);
    setError(null);
    try {
      await (isSaved ? forgetSavedScene(id) : saveScene(fixtureId, index));
      setSaved((before) => {
        const after = new Set(before);
        if (isSaved) after.delete(id);
        else after.add(id);
        return after;
      });
    } catch (failure) {
      setError(resolveTranslatedErrorMessage(failure));
    } finally {
      setIsBusy(false);
    }
  }

  return (
    <>
      {error && (
        <span role="alert" className="text-caption text-danger">
          {error}
        </span>
      )}
      <Button
        variant="outline"
        size="sm"
        icon={isSaved ? <BookmarkCheck /> : <Bookmark />}
        aria-pressed={isSaved}
        disabled={isBusy}
        onClick={() => void toggle()}
      >
        {t(isSaved ? "replays.saved" : "replays.save")}
      </Button>
    </>
  );
}
