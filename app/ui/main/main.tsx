import "./main.css";
import { type ComponentType, useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useAppEvent, useLoaded } from "../api";
import { Dictionary } from "../dictionary";
import type { Screen } from "../generated/bindings";
import { History } from "../history";
import { Packs } from "../packs";
import { Settings } from "../settings";
import { Setup } from "../setup";

const SCREENS: Record<Screen, ComponentType> = {
  history: History,
  dictionary: Dictionary,
  packs: Packs,
  settings: Settings,
  setup: Setup,
};

const RAIL = ["history", "dictionary", "packs", "settings"] as const;

const loadSettings = (api: Api) => api.settings();

export function Main() {
  const { t } = useTranslation("main");
  const settings = useLoaded(loadSettings, ["settings"]).data;
  const [chosen, choose] = useState<Screen>("history");
  useAppEvent((event) => {
    if (event.kind === "open") choose(event.screen);
  });
  if (!settings) return null;
  if (!settings.setup_done) return <Setup />;
  const Current = SCREENS[chosen];
  return (
    <div className="main">
      <nav className="rail" aria-label={t("screens")}>
        {RAIL.map((screen) => (
          <button
            key={screen}
            type="button"
            aria-current={screen === chosen ? "page" : undefined}
            onClick={() => choose(screen)}
          >
            {t(screen)}
          </button>
        ))}
      </nav>
      <main>
        <Current />
      </main>
    </div>
  );
}
