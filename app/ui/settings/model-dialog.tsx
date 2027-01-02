import { useCallback, useEffect, useEffectEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useApi, useLoaded } from "../api";
import type { ErrorCode, ModelChoice, PackView } from "../generated/bindings";
import { useFormat } from "../i18n";
import { FormDialog, Progress, RadioCards } from "../kit";
import { bytesOf, LargerChoice, packsOf, splitPacks } from "../packs/larger";
import { isBusy as isFetching } from "../packs/serving";
import type { GroupProps } from "./save";

const AUTOMATIC = "automatic";
const primary = (tag: string) => tag.split("-")[0];

/** A pack has no name of its own, so it is named by what it understands. */
export function usePackName() {
  const { i18n } = useTranslation();
  const format = useFormat();
  return ({ pack }: PackView) =>
    new Intl.ListFormat(i18n.language).format(pack.languages.map(format.languageName));
}

const REASONS: Partial<Record<ErrorCode, "offline" | "disk_full">> = {
  offline: "offline",
  disk_full: "disk_full",
};

type Props = GroupProps & { packs: readonly PackView[]; onClose: () => void };

export function ModelDialog({ settings, save, setNotSaved, packs, onClose }: Props) {
  const { t } = useTranslation("settings");
  const api = useApi();
  const format = useFormat();
  const packName = usePackName();
  const { model, dictation_languages: spoken } = settings;
  const saved = model.kind === "pack" ? model.id : AUTOMATIC;
  const [choice, setChoice] = useState(saved);
  /* The pack that is downloading for this dialog, to be chosen when it is there. */
  const [awaited, setAwaited] = useState<{ id: string; isOurs: boolean }>();
  const [error, setError] = useState<string>();

  /* A chosen model is the only one used, so it has to understand every language. */
  const offered = packs.filter(
    ({ pack }) =>
      pack.id === saved ||
      (pack.kind === "speech" &&
        spoken.every((tag) => pack.languages.some((other) => primary(other) === primary(tag)))),
  );
  const view = offered.find((p) => p.pack.id === choice);
  const status = view?.status;
  /* A larger pack that leaves a language out cannot be chosen. Automatic uses it where it can. */
  const key = spoken.join(" ");
  const recommend = useCallback((a: Api) => a.recommendPacks(key ? key.split(" ") : []), [key]);
  const recommended = useLoaded(recommend).data ?? [];
  const larger = splitPacks(spoken, recommended, packs).larger.filter(
    ({ view: pack }) => !offered.includes(pack),
  );
  const extras = packsOf(larger);
  const isComing = extras.length > 0 && extras.every((pack) => isFetching(pack.status));
  const [wantsLarger, setWantsLarger] = useState(false);
  const asked =
    choice === AUTOMATIC && wantsLarger ? extras.filter((pack) => !isFetching(pack.status)) : [];
  const needsDownload = status !== undefined && status.kind !== "installed";
  const isBusy = needsDownload && awaited?.id === choice && status.kind !== "stopped";
  const reason = (code: ErrorCode) => t(REASONS[code] ?? "download_failed");
  const stopped =
    status?.kind === "stopped"
      ? `${reason(status.code)}${status.retrying ? ` ${t("goes_on")}` : ""}`
      : undefined;

  const use = async (id: string) => {
    const value: ModelChoice = id === AUTOMATIC ? { kind: "automatic" } : { kind: "pack", id };
    const answer = await save({ name: "model", value });
    if (answer.status === "ok") return onClose();
    setNotSaved(undefined);
    setError(t("not_saved"));
  };

  const download = async (id: string) => {
    setError(undefined);
    setAwaited({ id, isOurs: status?.kind === "available" || status?.kind === "stopped" });
    const answer = await api.downloadPack(id);
    if (answer.status === "ok") return;
    setAwaited(undefined);
    setError(reason(answer.error.code));
  };

  const addLarger = async () => {
    setError(undefined);
    for (const { pack } of asked) {
      const answer = await api.downloadPack(pack.id);
      if (answer.status === "error") return setError(reason(answer.error.code));
    }
    await use(AUTOMATIC);
  };

  const arrived = useEffectEvent((id: string) => {
    setAwaited(undefined);
    void use(id);
  });
  const isThere = awaited !== undefined && awaited.id === choice && status?.kind === "installed";
  useEffect(() => {
    if (isThere) arrived(choice);
  }, [isThere, choice]);

  const close = () => {
    if (awaited?.isOurs) void api.cancelDownload(awaited.id);
    onClose();
  };
  const submitText = () => {
    if (asked.length > 0) return t("download_size", { size: format.megabytes(bytesOf(asked)) });
    if (!needsDownload) return t("save");
    return status.kind === "stopped" ? t("try_again") : t("download");
  };

  return (
    <FormDialog
      title={t("model")}
      isOpen
      onClose={close}
      submit={submitText()}
      onSubmit={() => {
        if (asked.length > 0) return void addLarger();
        void (needsDownload ? download(choice) : use(choice));
      }}
      isBlocked={isBusy}
      error={error ?? stopped}
    >
      <RadioCards
        label={t("model")}
        cards={[
          { value: AUTOMATIC, title: t("automatic"), description: t("automatic_more") },
          ...offered.map((p) => ({
            value: p.pack.id,
            title: packName(p),
            description: t(p.status.kind === "installed" ? "model_here" : "model_away", {
              size: format.megabytes(p.download_bytes),
              memory: format.megabytes(p.pack.memory_mb * 1_000_000),
            }),
            isDisabled: awaited !== undefined && awaited.id !== p.pack.id,
          })),
        ]}
        value={choice}
        onChange={(next) => {
          setChoice(next);
          setError(undefined);
        }}
      />
      {choice === AUTOMATIC && (
        <LargerChoice
          larger={larger}
          isSelected={wantsLarger || isComing}
          isDisabled={isComing}
          onChange={setWantsLarger}
        />
      )}
      {isBusy && (
        <Progress
          label={t("downloading_model")}
          value={
            status.kind === "downloading" ? (100 * status.done_bytes) / status.total_bytes : null
          }
          {...(status.kind === "downloading"
            ? { text: format.percent((100 * status.done_bytes) / status.total_bytes) }
            : {})}
        />
      )}
    </FormDialog>
  );
}
