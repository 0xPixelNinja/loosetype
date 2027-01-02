import { Trans, useTranslation } from "react-i18next";
import { type Api, useLoaded } from "../api";
import type { PackView, Settings } from "../generated/bindings";
import { Button, KeyCap, useShortcutName } from "../kit";

const loadPacks = (api: Api) => api.packs();
const loadInfo = (api: Api) => api.appInfo();
const loadProblem = (api: Api) => api.shortcutProblem();
const primary = (tag: string) => tag.split("-")[0];

function canHear(languages: readonly string[], packs: readonly PackView[]) {
  const installed = packs
    .filter(({ pack, status }) => pack.kind === "speech" && status.kind === "installed")
    .flatMap(({ pack }) => pack.languages.map(primary));
  return languages.some((language) => installed.includes(primary(language)));
}

/** The foot of the menu: which key to hold, or what is missing. */
export function useReadiness(
  settings: Settings | undefined,
  addLanguage: () => void,
  changeShortcut: () => void,
) {
  const { t } = useTranslation("main");
  const nameOf = useShortcutName();
  const packs = useLoaded(loadPacks, ["pack"]).data;
  const problem = useLoaded(loadProblem, ["settings"]).data;
  const platform = useLoaded(loadInfo).data?.platform;
  if (!settings || !packs || !platform) return undefined;
  if (!canHear(settings.dictation_languages, packs)) {
    return {
      title: t("not_ready"),
      children: (
        <Button look="link" onPress={addLanguage}>
          {t("add_language")}
        </Button>
      ),
    };
  }
  const key = <KeyCap>{nameOf(settings.shortcut, platform)}</KeyCap>;
  if (problem) {
    return {
      title: t("not_ready"),
      children: (
        <>
          <div role="status">
            <Trans
              t={t}
              i18nKey={problem === "shortcut_taken" ? "key_taken" : "key_fails"}
              components={{ key }}
            />
          </div>
          <Button look="link" onPress={changeShortcut}>
            {t("change_shortcut")}
          </Button>
        </>
      ),
    };
  }
  return {
    title: t("ready"),
    children: (
      <Trans
        t={t}
        i18nKey={settings.press_mode === "hold" ? "hold" : "press"}
        components={{ key }}
      />
    ),
  };
}
