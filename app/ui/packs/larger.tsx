import { useTranslation } from "react-i18next";
import type { PackId, PackView } from "../generated/bindings";
import { useFormat } from "../i18n";
import { Checkbox } from "../kit";
import { supports } from "./serving";

export type Found = { language: string; view: PackView };

export const packsOf = (found: readonly Found[]) => [...new Set(found.map(({ view }) => view))];

export const bytesOf = (views: readonly PackView[]) =>
  views.reduce((sum, view) => sum + view.download_bytes, 0);

/**
 * Takes the recommendation apart: for each language its usual pack, and the larger, more accurate
 * ones that are not here yet. Only the usual ones are fetched without being asked for.
 */
export function splitPacks(
  languages: readonly string[],
  recommended: readonly PackId[],
  views: readonly PackView[],
) {
  /* The usual pack of a language is named before a larger one. */
  const ranked = recommended.flatMap((id) => views.find(({ pack }) => pack.id === id) ?? []);
  const found = languages.map((language) => ({
    language,
    able: ranked.filter(({ pack }) => supports(pack, language)),
  }));
  const usual: Found[] = found.flatMap(({ language, able }) =>
    able.slice(0, 1).map((view) => ({ language, view })),
  );
  const small = new Set(packsOf(usual));
  const larger: Found[] = found.flatMap(({ language, able }) =>
    able
      .slice(1)
      .filter((view) => !small.has(view) && view.status.kind !== "installed")
      .map((view) => ({ language, view })),
  );
  return { usual, larger };
}

type Props = {
  larger: readonly Found[];
  isSelected: boolean;
  isDisabled?: boolean;
  onChange: (isSelected: boolean) => void;
};

/** The offer of the larger pack, unticked until asked for. */
export function LargerChoice({ larger, ...props }: Props) {
  const { t, i18n } = useTranslation("packs");
  const { languageName, megabytes } = useFormat();
  if (larger.length === 0) return null;
  const languages = [...new Set(larger.map(({ language }) => language))].map(languageName);
  return (
    <Checkbox {...props}>
      {t("fewer_mistakes", {
        languages: new Intl.ListFormat(i18n.language).format(languages),
        size: megabytes(bytesOf(packsOf(larger))),
      })}
    </Checkbox>
  );
}
