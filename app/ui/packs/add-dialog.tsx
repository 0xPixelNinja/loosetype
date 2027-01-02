import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useApi } from "../api";
import type { PackId, PackView } from "../generated/bindings";
import { ownName, useFormat } from "../i18n";
import { Checkbox, FormDialog, SearchField } from "../kit";
import { bytesOf, type Found, LargerChoice, packsOf, splitPacks } from "./larger";
import { isBusy, isInstalled, speechPacks } from "./serving";

type Props = {
  isOpen: boolean;
  /** The languages that are in the list already. */
  taken: readonly string[];
  views: readonly PackView[];
  onClose: () => void;
  onAdd: (languages: string[], packs: PackId[]) => void;
};

/** What still has to be fetched for the picked languages, and what can be fetched on top. */
type Need = { small: PackView[]; larger: Found[] };

export function AddDialog({ isOpen, taken, views, onClose, onAdd }: Props) {
  const { t } = useTranslation("packs");
  const { languageName, megabytes, findLanguages } = useFormat();
  const api = useApi();
  const [search, setSearch] = useState("");
  const [picked, setPicked] = useState<readonly string[]>([]);
  const [sizes, setSizes] = useState<Partial<Record<string, number>>>({});
  const [need, setNeed] = useState<Need & { of: readonly string[] }>();
  const [wantsLarger, setWantsLarger] = useState(false);

  const offered = [...new Set(speechPacks(views).flatMap(({ pack }) => pack.languages))].filter(
    (tag) => !taken.includes(tag),
  );
  const found = findLanguages(offered, search);

  const fetchNeed = async (tags: readonly string[]): Promise<Need> => {
    const answer = tags.length > 0 ? await api.recommendPacks([...tags]) : undefined;
    const ids = answer?.status === "ok" ? answer.data : [];
    const { usual, larger } = splitPacks(tags, ids, views);
    const isToFetch = ({ status }: PackView) => status.kind !== "installed" && !isBusy(status);
    return {
      small: packsOf(usual.filter(({ language }) => !isInstalled(views, language))).filter(
        isToFetch,
      ),
      larger: larger.filter(({ view }) => isToFetch(view)),
    };
  };

  const unsized = isOpen ? offered.filter((tag) => sizes[tag] === undefined).join() : "";
  // biome-ignore lint/correctness/useExhaustiveDependencies: once for each new language
  useEffect(() => {
    for (const tag of unsized ? unsized.split(",") : []) {
      void fetchNeed([tag]).then(({ small }) =>
        setSizes((old) => ({ ...old, [tag]: bytesOf(small) })),
      );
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
  const fetched = total ? [...total.small, ...(wantsLarger ? packsOf(total.larger) : [])] : [];
  let submit = t("download");
  if (picked.length > 0 && total) {
    submit =
      fetched.length > 0 ? t("download_size", { size: megabytes(bytesOf(fetched)) }) : t("add");
  }

  return (
    <FormDialog
      title={t("add")}
      submit={submit}
      isOpen={isOpen}
      onClose={onClose}
      isBlocked={picked.length === 0 || !total}
      onSubmit={() => {
        onAdd(
          [...picked],
          fetched.map(({ pack }) => pack.id),
        );
        onClose();
      }}
    >
      <SearchField label={t("search")} value={search} onChange={setSearch} />
      <ul className="packs-choices k-scroll" aria-label={t("title")}>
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
      <LargerChoice
        larger={need?.larger ?? []}
        isSelected={wantsLarger}
        onChange={setWantsLarger}
      />
      <p className="packs-note" role="status">
        {found.length === 0 ? t("none_found") : picked.length === 0 && t("choose")}
      </p>
    </FormDialog>
  );
}
