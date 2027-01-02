import "./strip.css";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { useLocale } from "react-aria-components/I18nProvider";
import { useTranslation } from "react-i18next";
import { type Api, useApi, useLoaded } from "../api";
import type { FrameAction, FrameView } from "../generated/bindings";
import { Icon, type IconName } from "./icon";

const loadInfo = (api: Api) => api.appInfo();

/** The main window. At its top is a strip to move it by, on Windows with the window buttons. */
export function Strip({ children }: { children: ReactNode }) {
  const platform = useLoaded(loadInfo).data?.platform;
  const view = useFrame();
  if (!platform || !view) return null;
  const isMac = platform === "mac";
  const hasStrip = isMac ? !view.is_fullscreen : platform === "windows";
  return (
    <div className="k-window" data-strip={hasStrip ? platform : undefined}>
      <div className="k-window-body">{children}</div>
      {/* A dialog leaves what is marked as a top layer in use. */}
      {hasStrip && isMac && (
        <div className="k-strip" data-tauri-drag-region data-react-aria-top-layer="true" />
      )}
      {hasStrip && !isMac && <WindowButtons view={view} />}
    </div>
  );
}

function useFrame() {
  const api = useApi();
  const [view, setView] = useState<FrameView>();
  useEffect(() => {
    let isOver = false;
    const stop = api.listenFrame(setView);
    void api.frameView().then((answer) => {
      if (isOver || answer.status === "error") return;
      setView((heard) => heard ?? answer.data);
    });
    return () => {
      isOver = true;
      stop();
    };
  }, [api]);
  return view;
}

function WindowButtons({ view }: { view: FrameView }) {
  const api = useApi();
  const { t } = useTranslation("kit");
  const { direction } = useLocale();
  const strip = useRef<HTMLDivElement>(null);
  /* Windows itself answers for the maximise button, so it must know where that is. */
  // biome-ignore lint/correctness/useExhaustiveDependencies: the direction moves the button
  useEffect(() => {
    const place = () => {
      const button = strip.current?.querySelector("[data-action=maximize]");
      if (!button) return;
      const { left, top, width, height } = button.getBoundingClientRect();
      const [x, y, wide, high] = [left, top, width, height].map((length) =>
        Math.round(length * devicePixelRatio),
      ) as [number, number, number, number];
      void api.placeMaximize({ x, y, width: wide, height: high });
    };
    place();
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, [api, direction]);

  const button = (action: FrameAction, icon: IconName, name: string) => (
    <button
      type="button"
      /* As in every window, these are not on the way of the Tab key and never take the focus. */
      tabIndex={-1}
      onMouseDown={(event) => event.preventDefault()}
      onClick={() => void api.actOnWindow(action)}
      aria-label={name}
      data-action={action}
      data-pointer={action === "maximize" ? view.maximize : undefined}
    >
      <Icon name={icon} />
    </button>
  );
  return (
    <div
      ref={strip}
      className="k-strip"
      dir={direction}
      data-behind={view.is_active ? undefined : ""}
      data-react-aria-top-layer="true"
    >
      {button("minimize", "minimize", t("window_minimize"))}
      {view.is_maximized
        ? button("maximize", "restore", t("window_restore"))
        : button("maximize", "maximize", t("window_maximize"))}
      {button("close", "close", t("window_close"))}
    </div>
  );
}
