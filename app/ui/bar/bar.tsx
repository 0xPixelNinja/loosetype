import "./bar.css";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useApi, useLoaded } from "../api";

const loadState = (api: Api) => api.barState();
const loadSettings = (api: Api) => api.settings();

/** Shows each state as plain text. The window takes the size of what is drawn here. */
export function Bar() {
  const { t } = useTranslation("bar");
  const api = useApi();
  const state = useLoaded(loadState, ["bar"]).data;
  const spot = useLoaded(loadSettings, ["settings"]).data?.bar_spot;
  const button = useRef<HTMLButtonElement>(null);
  const ready = state !== undefined;

  useEffect(() => {
    const element = button.current;
    if (!ready || !element || !spot) return;
    const observer = new ResizeObserver(() => {
      const { width, height } = element.getBoundingClientRect();
      void api.placeBar({ spot, width: Math.ceil(width), height: Math.ceil(height) });
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [api, ready, spot]);

  if (!state) return null;
  const language =
    "language" in state
      ? new Intl.DisplayNames(document.documentElement.lang, { type: "language" }).of(
          state.language,
        )
      : undefined;
  const press = () => {
    if (state.kind === "listening") void api.stopDictation();
    else if (state.kind !== "working") void api.startDictation(true);
  };
  return (
    <button ref={button} type="button" className="bar" data-state={state.kind} onClick={press}>
      <span role="status">{t(state.kind, { language })}</span>
    </button>
  );
}
