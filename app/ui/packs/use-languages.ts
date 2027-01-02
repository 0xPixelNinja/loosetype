import { useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useApi, useLoaded } from "../api";
import type { ErrorCode, PackId } from "../generated/bindings";
import { useFormat } from "../i18n";
import { showMessage } from "../kit";
import { isInstalled, servingPack, speechPacks, supports } from "./serving";

const loadSettings = (api: Api) => api.settings();
const loadPacks = (api: Api) => api.packs();

/** As long as the message with Undo stays. The files of a language go after it. */
const UNDO_MS = 8_000;

/** The user's languages, the packs, and what can be done with them. */
export function useLanguages() {
  const { t } = useTranslation("packs");
  const { languageName } = useFormat();
  const api = useApi();
  const settings = useLoaded(loadSettings, ["settings"]);
  const packs = useLoaded(loadPacks, ["pack", "settings"]);
  /** Downloads that did not even start. */
  const [refused, setRefused] = useState<Partial<Record<PackId, ErrorCode>>>({});

  /** Reads the list first, so that a change made elsewhere is not lost. */
  const change = async (edit: (languages: string[]) => string[]) => {
    const now = await api.settings();
    const saved =
      now.status === "ok" &&
      (await api.changeSetting({
        name: "dictation_languages",
        value: edit(now.data.dictation_languages),
      }));
    if (saved && saved.status === "ok") return true;
    showMessage(t("not_saved"));
    return false;
  };

  const download = async (id: PackId) => {
    setRefused(({ [id]: _, ...rest }) => rest);
    const started = await api.downloadPack(id);
    if (started.status === "error") {
      setRefused((old) => ({ ...old, [id]: started.error.code }));
    }
  };

  /** Removes the installed packs of a language that no other language needs. */
  const clear = async (tag: string) => {
    const [now, views] = await Promise.all([api.settings(), api.packs()]);
    if (now.status !== "ok" || views.status !== "ok") return;
    for (const { pack, status } of speechPacks(views.data)) {
      const isNeeded = now.data.dictation_languages.some((other) => supports(pack, other));
      if (status.kind !== "installed" || !supports(pack, tag) || isNeeded) continue;
      const removed = await api.removePack(pack.id);
      if (removed.status === "error") showMessage(t("not_removed"));
    }
  };

  return {
    languages: settings.data?.dictation_languages,
    views: packs.data,
    hasFailed: Boolean(settings.error ?? packs.error),
    reload: () => {
      void settings.reload();
      void packs.reload();
    },
    refused,
    download,
    async add(tags: readonly string[], ids: readonly PackId[]) {
      const added = await change((old) => [...old, ...tags.filter((tag) => !old.includes(tag))]);
      if (added) for (const id of ids) await download(id);
    },
    putFirst: (tag: string) => change((old) => [tag, ...old.filter((other) => other !== tag)]),
    /** Without `canUndo` the files go at once. */
    async remove(tag: string, canUndo: boolean) {
      const had = packs.data ? isInstalled(packs.data, tag) : false;
      const place = settings.data?.dictation_languages.indexOf(tag) ?? 0;
      if (!(await change((old) => old.filter((other) => other !== tag)))) return;
      if (!canUndo) return clear(tag);
      const later = setTimeout(() => void clear(tag), UNDO_MS);
      showMessage(t("removed", { name: languageName(tag) }), () => {
        clearTimeout(later);
        void (async () => {
          const restored = await change((old) => old.toSpliced(place, 0, tag));
          const views = await api.packs();
          if (!restored || !had || views.status !== "ok" || isInstalled(views.data, tag)) return;
          const pack = servingPack(views.data, tag);
          if (pack) await download(pack.pack.id);
        })();
      });
    },
    /** Stops a download. A language that then has nothing leaves the list. */
    async stop(id: PackId) {
      const stopped = await api.cancelDownload(id);
      const views = await api.packs();
      if (stopped.status === "error" || views.status !== "ok") {
        showMessage(t("not_stopped"));
        return;
      }
      const gone = views.data.find((v) => v.pack.id === id && v.status.kind !== "installed");
      if (!gone) return;
      await change((old) =>
        old.filter((tag) => !supports(gone.pack, tag) || isInstalled(views.data, tag)),
      );
    },
  };
}
