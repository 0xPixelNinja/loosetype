import { useTranslation } from "react-i18next";
import { useApi } from "../api";
import type { Dictation } from "../generated/bindings";
import { Button, Menu, type MenuItem, showMessage } from "../kit";
import type { Mode } from "./detail";
import { Player } from "./player";

type DeckProps = {
  dictation: Dictation;
  /** Which text is shown. Left out when there is none. */
  version?: Mode;
  onRead?: () => void;
  onDelete: () => void;
};

/** The same place for every dictation, however long it is. */
export function Deck({ dictation, version, onRead, onDelete }: DeckProps) {
  const { t } = useTranslation("history");
  const api = useApi();
  const copy = async () => {
    const original = version === "said" || !dictation.cleaned;
    const done = await api.copyText(dictation.id, original ? "original" : "cleaned");
    showMessage(done.status === "ok" ? t("copied") : t("not_copied"));
  };
  const items: MenuItem[] = [
    ...(onRead
      ? [{ id: "read", label: t("read"), icon: "screen" as const, onAction: onRead }]
      : []),
    {
      id: "delete",
      label: t("delete"),
      icon: "trash",
      isDestructive: true,
      onAction: onDelete,
    },
  ];
  return (
    <div className="history-deck">
      {version && (
        <Button icon="copy" onPress={() => void copy()}>
          {t("copy")}
        </Button>
      )}
      {dictation.has_audio ? (
        <Player key={dictation.id} id={dictation.id} seconds={dictation.duration_ms / 1000} />
      ) : (
        version && <span className="history-quiet">{t("no_recording")}</span>
      )}
      <div className="history-deck-more">
        <Menu label={t("more_actions")} items={items} />
      </div>
    </div>
  );
}
