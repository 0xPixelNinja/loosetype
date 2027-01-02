import "./bar.css";
import {
  type CSSProperties,
  type RefObject,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { type Api, useApi, useAppEvent, useLoaded } from "../api";
import type { BarState, PressMode } from "../generated/bindings";
import { direction, useFormat } from "../i18n";
import { pasteShortcut, useShortcutName } from "../kit/key-cap";
import { sortPath } from "../kit/sort";
import { type LineAction, lineFor, spoken } from "./line";
import { LineView } from "./line-view";
import { type Before, lookBefore, moveFrom } from "./motion";
import { usePlace } from "./place";
import { usePress } from "./press";

const loadSettings = (api: Api) => api.settings();
const loadInfo = (api: Api) => api.appInfo();
const IDLE = sortPath(2, 2, 11, 11);

type Shown = { state: BarState; small: boolean };

/** The state to draw, and what was drawn before it. */
function useShown(host: RefObject<HTMLElement | null>) {
  const api = useApi();
  const [shown, setShown] = useState<Shown>();
  const before = useRef<Before>(undefined);
  const hasResult = useRef(false);
  const isNew = useRef(false);

  const show = useCallback(
    (state: BarState) => {
      if (host.current) before.current = lookBefore(host.current);
      setShown({ state, small: hasResult.current });
      if (state.kind === "typed" || state.kind === "copied") hasResult.current = true;
    },
    [host],
  );
  useEffect(() => {
    void api.barState().then((answer) => {
      if (answer.status === "ok" && !isNew.current) show(answer.data);
    });
  }, [api, show]);

  useAppEvent((event) => {
    if (event.kind === "bar") {
      isNew.current = true;
      show(event.state);
    } else if (event.kind === "level") {
      host.current?.style.setProperty("--w", String(200 + 5 * event.percent));
    }
  });
  return { shown, before };
}

async function download(api: Api, language: string) {
  const packs = await api.recommendPacks([language]);
  /* The usual pack comes first. A larger one is only fetched when asked for. */
  const id = packs.status === "ok" ? packs.data[0] : undefined;
  const answer = id ? await api.downloadPack(id) : undefined;
  if (answer?.status !== "ok") {
    await api.openScreen("packs");
  }
}

async function changeMode(api: Api, mode: PressMode) {
  const answer = await api.changeSetting({ name: "press_mode", value: mode });
  if (answer.status === "ok") await api.changeSetting({ name: "key_hints", value: false });
}

function act(api: Api, action: LineAction) {
  const { useOriginal: putOriginal } = api;
  if (action.kind === "original") void putOriginal(action.id);
  else if (action.kind === "undo") void api.undoCancel(action.id);
  else if (action.kind === "open") void api.openScreen(action.screen);
  else if (action.kind === "allow_microphone") void api.openPermissionSettings("microphone");
  else if (action.kind === "press_mode") void changeMode(api, action.mode);
  else void download(api, action.language);
}

export function Bar() {
  const { t, i18n } = useTranslation("bar");
  const { languageName } = useFormat();
  const nameOf = useShortcutName();
  const api = useApi();
  const host = useRef<HTMLDivElement>(null);
  const settings = useLoaded(loadSettings, ["settings"]).data;
  const platform = useLoaded(loadInfo).data?.platform ?? "windows";
  const { shown, before } = useShown(host);
  const kind = shown?.state.kind;
  const { handlers, isDragged, isHeld, tilt } = usePress({
    kind,
    mode: settings?.press_mode ?? "hold",
  });

  const keys = {
    paste: nameOf(pasteShortcut(platform), platform),
    talk: settings ? nameOf(settings.shortcut, platform) : "",
  };
  const languages = settings?.dictation_languages ?? [];
  /* No other language is offered under a pointer that holds the bar to talk. */
  const offered = isHeld ? [] : languages;
  const context = { t, languageName, languages: offered };
  /* Who holds the key to talk does not expect this, so it says how to stop each time. */
  const goesOn =
    shown?.state.kind === "listening" &&
    shown.state.press_to_stop &&
    settings?.press_mode === "hold";
  const line = shown ? lineFor(shown.state, shown.small && !goesOn, context) : null;
  /* Small lines leave words out. A screen reader gets them all. */
  const words = shown ? spoken(lineFor(shown.state, false, context), keys) : "";
  const shape = `${shown !== undefined} ${line?.shape ?? "idle"}`;
  const rtl = direction(i18n.language) === "rtl";
  const spot = settings?.bar_spot;
  const isHidden = !line && !isDragged && settings?.hide_idle_bar === true;

  usePlace(host, { spot: shown && spot, isHidden, shape });

  // biome-ignore lint/correctness/useExhaustiveDependencies: only a new shape moves
  useLayoutEffect(() => {
    if (host.current && before.current) return moveFrom(host.current, before.current, rtl);
  }, [shape]);

  if (!shown || !spot) return null;
  return (
    <div className="stage" data-spot={spot} data-platform={platform}>
      <div
        ref={host}
        className={`host${isHidden ? " hidden" : ""}${isDragged ? " pulled" : ""}`}
        style={{ "--tilt": `${tilt}deg` } as CSSProperties}
      >
        <button
          type="button"
          className="talk"
          aria-label={t(kind === "listening" ? "press_again" : "idle")}
          {...handlers}
        />
        {line ? (
          <LineView
            key={line.shape}
            line={line}
            keys={keys}
            onAction={(action) => act(api, action)}
            onLanguage={(language) => {
              const others = languages.filter((other) => other !== language);
              const value = [language, ...others];
              void api.changeSetting({ name: "dictation_languages", value });
            }}
          />
        ) : (
          <span className="idle">
            <svg viewBox="0 0 15 15" aria-hidden="true">
              <path className="k-mirror" d={IDLE} />
            </svg>
          </span>
        )}
      </div>
      <span role="status" className="k-hidden">
        {words}
      </span>
    </div>
  );
}
