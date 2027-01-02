import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useApi } from "../api";
import type { PackId, PackView } from "../generated/bindings";
import { ownName, useFormat } from "../i18n";
import { Checkbox, FormDialog, SearchField } from "../kit";
import { isBusy, isInstalled, speechPacks } from "./serving";

type Props = {
  isOpen: boolean;
  /** The languages that are in the list already. */
  taken: readonly string[];
  views: readonly PackView[];
  onClose: () => void;
  onAdd: (languages: string[], packs: PackId[]) => void;
};

/** The packs that still have to be fetched, and their size together. */
type Need = { ids: PackId[]; bytes: number };

export function AddDialog({ isOpen, taken, views, onClose, onAdd }: Props) {
  const { t, i18n } = useTranslation("packs");
  const { languageName, megabytes } = useFormat();
  const api = useApi();
  const [search, setSearch] = useState("");
  const [picked, setPicked] = useState<readonly string[]>([]);
  const [sizes, setSizes] = useState<Partial<Record<string, number>>>({});
  const [need, setNeed] = useState<Need & { of: readonly string[] }>();

  const offered = [...new Set(speechPacks(views).flatMap(({ pack }) => pack.languages))]
    .filter((tag) => !taken.includes(tag))
    .sort((a, b) => ownName(a).localeCompare(ownName(b), i18n.language));
  const lower = (text: string) => text.toLocaleLowerCase(i18n.language);
  const found = offered.filter((tag) =>
    lower(`${ownName(tag)}\n${languageName(tag)}\n${tag}`).includes(lower(search.trim())),
  );

  const fetchNeed = async (tags: readonly string[]): Promise<Need> => {
    const missing = tags.filter((tag) => !isInstalled(views, tag));
    const answer = missing.length > 0 ? await api.recommendPacks(missing) : undefined;
    const wanted = answer?.status === "ok" ? answer.data : [];
    const fetched = views.filter(
      (v) => wanted.includes(v.pack.id) && v.status.kind !== "installed" && !isBusy(v.status),
    );
    return {
      ids: fetched.map((v) => v.pack.id),
      bytes: fetched.reduce((sum, v) => sum + v.download_bytes, 0),
    };
  };

  const unsized = isOpen ? offered.filter((tag) => sizes[tag] === undefined).join() : "";
  // biome-ignore lint/correctness/useExhaustiveDependencies: once for each new language
  useEffect(() => {
    for (const tag of unsized ? unsized.split(",") : []) {
      void fetchNeed([tag]).then(({ bytes }) => setSizes((old) => ({ ...old, [tag]: bytes })));
    }
  }, [unsized]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: when the choice changes
  useEffect(() => {
    let isLate = false;
    void fetchNeed(picked).then((next) => {
      if (!isLate) setNeed({ ...next, of: picked });
    });
    return () => {
      isLate = true;
    };
  }, [picked]);

  const total = need?.of === picked ? need : undefined;
  let submit = t("download");
  if (picked.length > 0 && total) {
    submit = total.bytes > 0 ? t("download_size", { size: megabytes(total.bytes) }) : t("add");
  }

  return (
    <FormDialog
      title={t("add")}
      submit={submit}
      isOpen={isOpen}
      onClose={onClose}
      isBlocked={picked.length === 0 || !total}
      onSubmit={() => {
        onAdd([...picked], total?.ids ?? []);
        onClose();
      }}
    >
      <SearchField label={t("search")} value={search} onChange={setSearch} />
      <ul className="packs-choices" aria-label={t("title")}>
        {found.map((tag) => (
          <li key={tag}>
            <Checkbox
              isSelected={picked.includes(tag)}
              onChange={(isPicked) =>
                setPicked((old) =>
                  isPicked ? [...old, tag] : old.filter((other) => other !== tag),
                )
              }
            >
              <span className="packs-choice">
                <span lang={tag}>{ownName(tag)}</span>
                <span className="packs-choice-name">
                  {languageName(tag) !== ownName(tag) && languageName(tag)}
                </span>
                <span className="packs-choice-size">{sizes[tag] ? megabytes(sizes[tag]) : ""}</span>
              </span>
            </Checkbox>
          </li>
        ))}
      </ul>
      <p className="packs-note" role="status">
        {found.length === 0 ? t("none_found") : picked.length === 0 && t("choose")}
      </p>
    </FormDialog>
  );
}
