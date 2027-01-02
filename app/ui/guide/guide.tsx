import "./guide.css";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useApi, useLoaded } from "../api";
import type { GuideView } from "../generated/bindings";
import { Logo } from "../kit";
import { Icon } from "../kit/icon";

const loadGuide = (api: Api) => api.guideView();

/** Made anew for each side, so that it points again after a move. */
function Pointer() {
  return (
    <svg className="guide-pointer" viewBox="0 0 40 38" aria-hidden="true">
      <path d="M2 11h18V2l18 17-18 17v-9H2z" />
    </svg>
  );
}

/** What to do in System Settings, in a small window of its own beside that one. */
export function Guide() {
  const { t } = useTranslation("guide");
  const api = useApi();
  const loaded = useLoaded(loadGuide).data;
  const [moved, setMoved] = useState<GuideView>();
  useEffect(() => api.listenGuide(setMoved), [api]);
  const view = moved ?? loaded;
  const drawn = useRef<HTMLElement>(null);
  const isDrawn = view !== undefined;
  /* The window is as large as what is drawn, which differs with the language. */
  useLayoutEffect(() => {
    const element = drawn.current;
    if (!element || !isDrawn) return;
    const tell = () => {
      void api.sizeGuide(element.offsetWidth, Math.ceil(element.offsetHeight));
    };
    tell();
    const observer = new ResizeObserver(tell);
    observer.observe(element);
    return () => observer.disconnect();
  }, [api, isDrawn]);
  if (!view) return null;

  return (
    <main ref={drawn} className="guide" data-list={view.list_side}>
      <div className="guide-sheet">
        <div className="guide-top">
          <p>{t(view.is_split ? "page" : "page_older")}</p>
          <button
            type="button"
            className="guide-close"
            aria-label={t("close")}
            onClick={() => void api.closeGuide()}
          >
            <Icon name="close" />
          </button>
        </div>
        <h1>{t("turn_on")}</h1>
        <div className="guide-aim">
          {/* A drawing of the line to look for. */}
          <div className="guide-row" aria-hidden="true">
            <Logo />
            <span className="guide-switch">
              <span />
            </span>
          </div>
          {view.list_side !== "nowhere" && <Pointer key={view.list_side} />}
        </div>
        <p className="guide-then">{t("confirm")}</p>
        <p className="guide-missing">{t("missing")}</p>
      </div>
    </main>
  );
}
