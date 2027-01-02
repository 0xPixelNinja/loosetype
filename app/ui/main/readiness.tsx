import { Trans, useTranslation } from "react-i18next";
import { type Api, useLoaded } from "../api";
import type { PackView, Settings } from "../generated/bindings";
import { Button, KeyCap, useShortcutName } from "../kit";

const loadPacks = (api: Api) => api.packs();
const loadInfo = (api: Api) => api.appInfo();
const loadProblem = (api: Api) => api.shortcutProblem();
const loadMicrophones = (api: Api) => api.microphones();
const primary = (tag: string) => tag.split("-")[0];

function canHear(languages: readonly string[], packs: readonly PackView[]) {
  const installed = packs
    .filter(({ pack, status }) => pack.kind === "speech" && status.kind === "installed")
    .flatMap(({ pack }) => pack.languages.map(primary));
  return languages.some((language) => installed.includes(primary(language)));
}

/** The foot of the menu: which key to hold, or what is missing and where to change it. */
export function useReadiness(
  settings: Settings | undefined,
  addLanguage: () => void,
  openSetting: (row: string) => void,
) {
  const { t } = useTranslation("main");
  const nameOf = useShortcutName();
  const packs = useLoaded(loadPacks, ["pack"]).data;
  const problem = useLoaded(loadProblem, ["settings"]).data;
  const microphones = useLoaded(loadMicrophones, [
    "microphones_changed",
    "permissions_changed",
  ]).data;
  const platform = useLoaded(loadInfo).data?.platform;
  if (!settings || !packs || !platform) return {};
  const action = (label: string, onPress: () => void) => (
    <Button small onPress={onPress}>
      {label}
    </Button>
  );
  if (!canHear(settings.dictation_languages, packs)) {
    return { problem: { text: t("no_language"), action: action(t("add_language"), addLanguage) } };
  }
  const key = <KeyCap>{nameOf(settings.shortcut, platform)}</KeyCap>;
  if (problem) {
    const why = problem === "shortcut_taken" ? "key_taken" : "key_fails";
    return {
      problem: {
        text: <Trans t={t} i18nKey={why} components={{ key }} />,
        action: action(t("change_shortcut"), () => openSetting("shortcut")),
      },
    };
  }
  if (microphones?.length === 0) {
    return {
      problem: {
        text: t("no_microphone"),
        action: action(t("check_microphone"), () => openSetting("microphone")),
      },
    };
  }
  const hint = settings.press_mode === "hold" ? "hold" : "press";
  return { hint: <Trans t={t} i18nKey={hint} components={{ key }} /> };
}
