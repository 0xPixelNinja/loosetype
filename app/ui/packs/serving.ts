import type { Pack, PackStatus, PackView } from "../generated/bindings";

const primary = (tag: string) => tag.split("-")[0] ?? tag;

export const supports = ({ languages }: Pack, tag: string) =>
  languages.some((language) => language === tag || language === primary(tag));

export const isBusy = ({ kind }: PackStatus) =>
  kind === "waiting" || kind === "downloading" || kind === "checking";

export const speechPacks = (views: readonly PackView[]) =>
  views.filter(({ pack }) => pack.kind === "speech");

export const isInstalled = (views: readonly PackView[], tag: string) =>
  speechPacks(views).some((v) => v.status.kind === "installed" && supports(v.pack, tag));

/** The pack that a language's row is about: the one it uses, or else the one on its way. */
export function servingPack(views: readonly PackView[], tag: string): PackView | undefined {
  const able = speechPacks(views).filter((v) => supports(v.pack, tag));
  return (
    able.find((v) => v.status.kind === "installed") ??
    able.find((v) => isBusy(v.status)) ??
    able.find((v) => v.status.kind === "stopped") ??
    able.find((v) => v.recommended) ??
    able[0]
  );
}
