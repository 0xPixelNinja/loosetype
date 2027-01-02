import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import type { ErrorCode, PackStatus } from "../generated/bindings";
import { ownName, useFormat } from "../i18n";
import { Button, ItemRow, LanguageBlock, type LanguageFill, Menu, type MenuItem } from "../kit";
import { isBusy } from "./serving";

/** What stands in the way, when there is something to do about it. */
const REASONS: Partial<Record<ErrorCode, string>> = {
  offline: "check_connection",
  download_failed: "check_connection",
  download_stalled: "check_connection",
  disk_full: "free_space",
  hash_mismatch: "damaged",
  pack_damaged: "damaged",
  pack_too_new: "update_app",
};

export function downloadedPercent(status: PackStatus): number {
  if (status.kind !== "downloading" || status.total_bytes === 0) return 0;
  return Math.floor((status.done_bytes * 100) / status.total_bytes);
}

function fillOf(status: PackStatus | undefined): LanguageFill {
  if (status?.kind === "installed") return "full";
  if (status?.kind === "downloading") return downloadedPercent(status);
  return status?.kind === "stopped" || (status && isBusy(status)) ? "stopped" : "empty";
}

type Props = {
  tag: string;
  /** `undefined` when no pack has this language. */
  status: PackStatus | undefined;
  /** Why the download did not start. */
  refused: ErrorCode | undefined;
  isFirst: boolean;
  onDownload: () => void;
  onStop: () => void;
  onUseFirst: () => void;
  onRemove: () => void;
};

export function LanguageRow(props: Props) {
  const { tag, status, refused, isFirst } = props;
  const { t } = useTranslation("packs");
  const { languageName, percent } = useFormat();
  const actions = useRef<HTMLSpanElement>(null);
  const held = useRef(false);
  const kind = status?.kind;
  const busy = status !== undefined && isBusy(status);
  /* Cut off, and waiting for its next try: it can be stopped, as while it runs. */
  const retrying = status?.kind === "stopped" && status.retrying;

  /* A button that had the focus can leave with a new state. The row keeps the focus. */
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs when the buttons change
  useEffect(() => {
    if (!held.current || document.activeElement !== document.body) return;
    actions.current?.querySelector("button")?.focus();
  }, [kind]);

  const reason = (code: ErrorCode) => {
    const key = REASONS[code];
    return key ? ` ${t(key)}` : "";
  };

  let description: string | undefined;
  let button: { label: string; onPress: () => void } | undefined;
  const isWrong = !busy && (refused !== undefined || kind === "stopped");
  if (!status) {
    description = t("not_available");
  } else if (!busy && refused) {
    description = `${t("not_downloaded")}.${reason(refused)}`;
    button = { label: t("again"), onPress: props.onDownload };
  } else if (status.kind === "stopped") {
    description = `${t("stopped", { percent: percent(status.percent) })}${reason(status.code)}`;
    if (status.retrying) description += ` ${t("goes_on")}`;
    button = status.retrying
      ? { label: t("stop"), onPress: props.onStop }
      : { label: t("again"), onPress: props.onDownload };
  } else if (status.kind === "available") {
    description = t("not_downloaded");
    button = { label: t("download"), onPress: props.onDownload };
  } else if (status.kind === "installed") {
    if (isFirst) description = t("used_first");
    if (status.update_available) {
      description = t("update_available");
      button = { label: t("update"), onPress: props.onDownload };
    }
  } else {
    description =
      status.kind === "downloading" ? percent(downloadedPercent(status)) : t(status.kind);
    button = { label: t("stop"), onPress: props.onStop };
  }

  const items: MenuItem[] = [
    ...(kind === "installed" && !isFirst
      ? [{ id: "first", label: t("use_first"), onAction: props.onUseFirst }]
      : []),
    { id: "remove", label: t("remove"), isDestructive: true, onAction: props.onRemove },
  ];

  return (
    <ItemRow
      title={ownName(tag)}
      lang={tag}
      description={description}
      isWrong={isWrong}
      mark={<LanguageBlock language={tag} fill={fillOf(status)} />}
      action={
        // biome-ignore lint/a11y/noStaticElementInteractions: only follows where the focus is
        <span
          className="packs-actions"
          ref={actions}
          onFocus={() => {
            held.current = true;
          }}
          onBlur={({ relatedTarget }) => {
            if (relatedTarget && !actions.current?.contains(relatedTarget)) held.current = false;
          }}
        >
          {button && (
            <Button
              look="quiet"
              small
              aria-label={`${button.label}: ${languageName(tag)}`}
              onPress={button.onPress}
            >
              {button.label}
            </Button>
          )}
          <span className="packs-more">
            {!busy && !retrying && (
              <Menu label={t("more_for", { name: languageName(tag) })} items={items} />
            )}
          </span>
        </span>
      }
    />
  );
}
