import { useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useApi, useAppEvent, useLoaded } from "../api";
import type { Dictation, LanguageTag } from "../generated/bindings";
import { ownName } from "../i18n";
import { Button, EmptyState, Menu, showMessage } from "../kit";
import { noTextTitle } from "./dictation";

const loadPacks = (api: Api) => api.packs();
const loadSettings = (api: Api) => api.settings();
const primary = (tag: string) => tag.split("-")[0];

/** The user's languages that can be heard on this computer. */
function useInstalledLanguages() {
  const packs = useLoaded(loadPacks, ["pack"]).data ?? [];
  const settings = useLoaded(loadSettings, ["settings"]).data;
  const installed = new Set(
    packs
      .filter(({ pack, status }) => pack.kind === "speech" && status.kind === "installed")
      .flatMap(({ pack }) => pack.languages.map(primary)),
  );
  return (settings?.dictation_languages ?? []).filter((tag) => installed.has(primary(tag)));
}

/** No words: why, and another try while the recording is there. */
export function Failed({ dictation }: { dictation: Dictation }) {
  const { t } = useTranslation("history");
  const api = useApi();
  const languages = useInstalledLanguages();
  const [isWorking, setWorking] = useState(false);
  /* The answer to a try comes later, as a changed history or as a failure on the bar. */
  useAppEvent((event) => {
    const failed = event.kind === "bar" && event.state.kind === "failed";
    if (failed || event.kind === "history_changed") setWorking(false);
  });
  const retry = async (language: LanguageTag | null) => {
    setWorking(true);
    const started = await api.retryDictation(dictation.id, language);
    if (started.status === "ok") return;
    setWorking(false);
    showMessage(started.error.code === "busy" ? t("busy") : t("not_started"));
  };
  return (
    <EmptyState
      title={t(noTextTitle(dictation))}
      {...(dictation.has_audio
        ? {
            action: (
              <div className="history-retry">
                <Button isBlocked={isWorking} onPress={() => void retry(null)}>
                  {isWorking ? t("working") : t("again")}
                </Button>
                {languages.length > 1 && !isWorking && (
                  <Menu
                    label={t("other_language")}
                    showsLabel
                    items={languages.map((tag) => ({
                      id: tag,
                      label: ownName(tag),
                      onAction: () => void retry(tag),
                    }))}
                  />
                )}
              </div>
            ),
          }
        : {})}
    >
      {!dictation.has_audio && t("no_recording")}
    </EmptyState>
  );
}
