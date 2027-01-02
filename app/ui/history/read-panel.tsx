import { useCallback, useEffect, useId, useRef } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useLoaded } from "../api";
import { IconButton } from "../kit";

const loadSettings = (api: Api) => api.settings();

/* A press on these does its own work and leaves the panel open. */
const OWN =
  ".history-read, .history-deck-more, .k-popover, .k-dialog-back, .k-messages, [role=menu]";

/** The text near the cursor that was read for one dictation, beside it. */
export function ReadPanel({ id, onClose }: { id: string; onClose: () => void }) {
  const { t } = useTranslation("history");
  const title = useId();
  const panel = useRef<HTMLElement>(null);
  const load = useCallback((api: Api) => api.contextRead(id), [id]);
  const { data, error } = useLoaded(load);
  const isOff = useLoaded(loadSettings, ["settings"]).data?.read_nearby_text === false;
  const text = data?.kind === "text" ? data.before + data.selected + data.after : "";

  const close = useCallback(() => {
    const back = document.querySelector<HTMLElement>(".history-deck-more button");
    onClose();
    back?.focus();
  }, [onClose]);

  useEffect(() => {
    panel.current?.querySelector("button")?.focus();
    const key = (event: KeyboardEvent) => {
      const isElsewhere = event.target instanceof Element && event.target.closest("[role=menu]");
      if (event.key === "Escape" && !event.defaultPrevented && !isElsewhere) close();
    };
    const press = (event: MouseEvent) => {
      if (event.target instanceof Element && !event.target.closest(OWN)) onClose();
    };
    /* The menu that opened this gives the focus back to its button one frame later. */
    const frame = requestAnimationFrame(() => panel.current?.querySelector("button")?.focus());
    window.addEventListener("keydown", key);
    document.addEventListener("click", press);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("keydown", key);
      document.removeEventListener("click", press);
    };
  }, [close, onClose]);

  return (
    <aside ref={panel} className="history-read k-scroll" aria-labelledby={title}>
      <div className="history-read-top">
        <h2 id={title}>{t("read")}</h2>
        <IconButton icon="close" label={t("close")} onPress={close} />
      </div>
      {text && <blockquote dir="auto">{text}</blockquote>}
      {(data !== undefined || error !== undefined) && (
        <p aria-live="polite">
          {error ? t("read_failed") : text ? t("read_kept") : t("read_nothing")}
        </p>
      )}
      {isOff && <p>{t("read_off")}</p>}
    </aside>
  );
}
