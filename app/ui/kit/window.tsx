import "./base.css";
import { type ReactNode, StrictMode, useCallback, useEffect, useState } from "react";
import { I18nProvider } from "react-aria-components/I18nProvider";
import { createRoot } from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import { type Api, ApiProvider, connect, useAppEvent } from "../api";
import type { Settings, Theme } from "../generated/bindings";
import { createI18n, numerals, pickLanguage, showLanguage } from "../i18n";

const darkSystem = "(prefers-color-scheme: dark)";

function showTheme(theme: Theme) {
  const dark = theme === "dark" || (theme === "system" && matchMedia(darkSystem).matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

/** Marks what scrolls, for the style. CSS alone cannot tell. */
function showBars() {
  const ends = new WeakMap<Element, number>();
  const scrolled = ({ target }: Event) => {
    if (!(target instanceof HTMLElement)) return;
    target.dataset.scrolling = "";
    window.clearTimeout(ends.get(target));
    ends.set(
      target,
      window.setTimeout(() => delete target.dataset.scrolling, 900),
    );
  };
  document.addEventListener("scroll", scrolled, { capture: true, passive: true });
}

/** Keeps language, direction and theme in step with the settings. */
function Frame({ start, children }: { start: Settings; children: ReactNode }) {
  const [settings, setSettings] = useState(start);
  const pick = useCallback(
    (from: Settings) => pickLanguage(from.interface_language ?? null, navigator.languages),
    [],
  );
  const [i18n] = useState(() => createI18n(pick(start)));
  useAppEvent((event) => {
    if (event.kind === "settings") setSettings(event.settings);
  });
  useEffect(() => {
    void showLanguage(i18n, pick(settings));
    showTheme(settings.theme);
    const system = matchMedia(darkSystem);
    const follow = () => showTheme(settings.theme);
    system.addEventListener("change", follow);
    return () => system.removeEventListener("change", follow);
  }, [i18n, pick, settings]);
  return (
    <I18nextProvider i18n={i18n}>
      <I18nProvider locale={numerals(pick(settings))}>{children}</I18nProvider>
    </I18nextProvider>
  );
}

/** Starts one window. */
export async function openWindow(content: ReactNode, api: Api = connect()) {
  const root = document.getElementById("root");
  const settings = await api.settings();
  if (!root || settings.status === "error") return;
  /* The scroll bars of the Mac are styled in another way. */
  const info = await api.appInfo();
  if (info.status === "ok") document.documentElement.dataset.platform = info.data.platform;
  showBars();
  createRoot(root).render(
    <StrictMode>
      <ApiProvider value={api}>
        <Frame start={settings.data}>{content}</Frame>
      </ApiProvider>
    </StrictMode>,
  );
}
