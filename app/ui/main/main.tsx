import { type ComponentType, useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useAppEvent, useLoaded } from "../api";
import { Dictionary } from "../dictionary";
import type { Screen } from "../generated/bindings";
import { History } from "../history";
import { AppFrame, type IconName, SideMenu } from "../kit";
import { Packs } from "../packs";
import { Settings } from "../settings";
import { Setup } from "../setup";
import { useHelp } from "./help";
import { useReadiness } from "./readiness";

const SCREENS: Record<Screen, ComponentType> = {
  history: History,
  dictionary: Dictionary,
  packs: Packs,
  settings: Settings,
  setup: Setup,
};

const MENU: readonly { id: Screen; icon: IconName }[] = [
  { id: "history", icon: "history" },
  { id: "dictionary", icon: "dictionary" },
  { id: "packs", icon: "languages" },
  { id: "settings", icon: "settings" },
];

const loadSettings = (api: Api) => api.settings();

export function Main() {
  const { t } = useTranslation("main");
  const settings = useLoaded(loadSettings, ["settings"]).data;
  const [chosen, choose] = useState<Screen>("history");
  useAppEvent((event) => {
    if (event.kind === "open") choose(event.screen);
  });
  const status = useReadiness(settings, () => choose("packs"));
  const { help, about } = useHelp(() => choose("settings"));
  if (!settings) return null;
  if (!settings.setup_done) return <Setup />;
  const Current = SCREENS[chosen];
  return (
    <AppFrame
      menu={
        <SideMenu
          label={t("screens")}
          items={MENU.map((item) => ({ ...item, label: t(item.id) }))}
          value={chosen}
          onChange={choose}
          help={help}
          {...(status ? { status } : {})}
        />
      }
    >
      <Current />
      {about}
    </AppFrame>
  );
}
