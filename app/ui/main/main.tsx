import { type ComponentType, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useAppEvent, useLoaded } from "../api";
import { Dictionary } from "../dictionary";
import type { Screen } from "../generated/bindings";
import { History } from "../history";
import { AppFrame, type IconName, SideMenu, Strip, WantedRow } from "../kit";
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

/** `row` is the setting to go to on the settings screen. */
type Place = { screen: Screen; row?: string };

const loadSettings = (api: Api) => api.settings();

export function Main() {
  return (
    <Strip>
      <Screens />
    </Strip>
  );
}

function Screens() {
  const { t } = useTranslation("main");
  const settings = useLoaded(loadSettings, ["settings"]).data;
  const [{ screen, row }, go] = useState<Place>({ screen: "history" });
  const choose = (next: Screen) => go({ screen: next });
  useAppEvent((event) => {
    if (event.kind === "open") choose(event.screen);
  });
  const openSetting = (name: string) => go({ screen: "settings", row: name });
  const status = useReadiness(
    settings,
    () => choose("packs"),
    () => openSetting("shortcut"),
  );
  const { help, about } = useHelp(openSetting);
  /* The same object on every draw. A new one would take the focus again. */
  const wanted = useMemo(
    () => row && { name: row, onLeave: () => go(({ screen }) => ({ screen })) },
    [row],
  );
  /* The page of setup goes, and the focus with it. */
  const [cameFromSetup, setCameFromSetup] = useState(false);
  if (settings && !settings.setup_done && !cameFromSetup) setCameFromSetup(true);
  if (!settings) return null;
  if (!settings.setup_done) return <Setup />;
  const Current = SCREENS[screen];
  return (
    <AppFrame
      menu={
        <SideMenu
          label={t("screens")}
          items={MENU.map((item) => ({ ...item, label: t(item.id) }))}
          value={screen}
          onChange={choose}
          help={help}
          takesFocus={cameFromSetup}
          {...(status ? { status } : {})}
        />
      }
    >
      <WantedRow value={wanted || undefined}>
        <Current />
      </WantedRow>
      {about}
    </AppFrame>
  );
}
