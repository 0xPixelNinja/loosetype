import { Trans, useTranslation } from "react-i18next";
import { type Api, useApi, useLoaded } from "../api";
import { Button, EmptyState, KeyCap, useShortcutName } from "../kit";

const loadSettings = (api: Api) => api.settings();
const loadPacks = (api: Api) => api.packs();
const loadInfo = (api: Api) => api.appInfo();
const primary = (tag: string) => tag.split("-")[0];

/** Why there is nothing, and the next step. */
export function NoHistory() {
  const { t } = useTranslation("history");
  const api = useApi();
  const nameOf = useShortcutName();
  const settings = useLoaded(loadSettings, ["settings"]).data;
  const packs = useLoaded(loadPacks, ["pack"]).data;
  const platform = useLoaded(loadInfo).data?.platform;
  if (!settings || !packs || !platform) return null;

  const installed = packs
    .filter(({ pack, status }) => pack.kind === "speech" && status.kind === "installed")
    .flatMap(({ pack }) => pack.languages.map(primary));
  if (!settings.dictation_languages.some((tag) => installed.includes(primary(tag)))) {
    return (
      <EmptyState
        title={t("no_language")}
        action={<Button onPress={() => void api.openScreen("packs")}>{t("add_language")}</Button>}
      />
    );
  }
  if (settings.retention_days === 0) {
    return (
      <EmptyState
        title={t("off")}
        action={
          <Button onPress={() => void api.openScreen("settings")}>{t("open_settings")}</Button>
        }
      />
    );
  }
  return (
    <EmptyState title={t("none")}>
      <Trans
        t={t}
        i18nKey={settings.press_mode === "hold" ? "none_hold" : "none_press"}
        components={{ key: <KeyCap>{nameOf(settings.shortcut, platform)}</KeyCap> }}
      />
    </EmptyState>
  );
}
