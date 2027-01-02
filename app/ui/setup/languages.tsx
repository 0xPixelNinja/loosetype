import { useCallback, useRef, useState } from "react";
import { Button as AriaButton } from "react-aria-components/Button";
import { Tag, TagGroup, TagList } from "react-aria-components/TagGroup";
import { useTranslation } from "react-i18next";
import { type Api, useApi, useLoaded } from "../api";
import type { ErrorCode, PackView } from "../generated/bindings";
import { ownName, useFormat } from "../i18n";
import { Button, Checkbox, Icon, LanguageBlock, Progress, SearchPicker, StatusLine } from "../kit";
import { isBusy } from "../packs/serving";
import type { Ready, Run } from "./data";
import { downloadOf, primary, speaks } from "./progress";
import type { View } from "./view";

const PROBLEMS: Partial<Record<ErrorCode, string>> = {
  offline: "offline",
  disk_full: "disk_full",
};

export function useLanguages(ready: Ready, run: Run, goOn: () => void): View {
  const { t, i18n } = useTranslation("setup");
  const api = useApi();
  const format = useFormat();
  const { settings, packs } = ready;
  const offered = [
    ...new Set(
      packs.flatMap(({ pack }) => (pack.kind === "speech" ? pack.languages.map(primary) : [])),
    ),
  ];
  const [choice, setChoice] = useState<string[]>();
  /* The language of the app is the likely one. */
  const selected =
    choice ??
    (settings.dictation_languages.length > 0
      ? settings.dictation_languages
      : offered.filter((language) => language === primary(i18n.language)));
  const [last, setLast] = useState<string>();
  const [search, setSearch] = useState("");
  const [news, setNews] = useState("");
  const field = useRef<HTMLInputElement>(null);
  const found = format.findLanguages(
    offered.filter((language) => !selected.includes(language)),
    search,
  );
  const add = (language: string) => {
    setLast(language);
    setChoice([...selected, language]);
    setNews(t("added", { name: ownName(language) }));
  };
  const remove = (gone: ReadonlySet<unknown>) => {
    const left = selected.filter((language) => !gone.has(language));
    setChoice(left);
    setNews("");
    /* With the last one the list goes, and the focus would go with it. */
    if (left.length === 0) field.current?.focus();
  };
  const shown = last && selected.includes(last) ? last : (selected.at(-1) ?? null);

  const key = selected.join(" ");
  const recommend = useCallback(
    async (a: Api) => {
      const answer = await a.recommendPacks(key ? key.split(" ") : []);
      return answer.status === "ok" ? { ...answer, data: { key, ids: answer.data } } : answer;
    },
    [key],
  );
  const recommended = useLoaded(recommend).data;
  const isKnown = recommended?.key === key;
  const isHere = (language: string) =>
    packs.some((view) => view.status.kind === "installed" && speaks(view, language));
  /* The recommendation names the usual pack of a language before a larger, more accurate one. */
  const ranked = (isKnown ? recommended.ids : []).flatMap(
    (id) => packs.find(({ pack }) => pack.id === id) ?? [],
  );
  const packsFor = (language: string) => ranked.filter((view) => speaks(view, language));
  const usual = new Set(selected.flatMap((language) => packsFor(language).slice(0, 1)));
  const larger = selected.flatMap((language) =>
    packsFor(language)
      .slice(1)
      .filter((view) => !usual.has(view) && view.status.kind !== "installed")
      .map((view) => ({ language, view })),
  );
  const extras = [...new Set(larger.map(({ view }) => view))];
  const isFetching = extras.length > 0 && extras.every(({ status }) => isBusy(status));
  const [wantsLarger, setWantsLarger] = useState(false);
  const isAskedFor = ({ status }: PackView) =>
    status.kind === "available" || status.kind === "stopped";
  /* What is still to be asked for, the small ones first. */
  const missing = [
    ...[...usual].filter((view) =>
      selected.some((language) => speaks(view, language) && !isHere(language)),
    ),
    ...(wantsLarger ? extras : []),
  ].filter(isAskedFor);
  const saved = downloadOf(settings.dictation_languages, packs);
  const isChanged = key !== settings.dictation_languages.join(" ");
  const save = () =>
    isChanged
      ? run(api.changeSetting({ name: "dictation_languages", value: selected }))
      : Promise.resolve(true);

  const download = async () => {
    if (!(await save())) return;
    for (const { pack } of missing) await run(api.downloadPack(pack.id));
  };
  const isStopped = !isChanged && saved.kind === "stopped";
  const needs = missing.length > 0;
  const size = missing.reduce((sum, view) => sum + view.download_bytes, 0);
  let label = t("continue");
  if (selected.length === 0) label = t("choose_language");
  else if (isStopped) label = t("try_again");
  else if (needs) label = t("download", { size: format.megabytes(size) });

  let status = "";
  if (saved.kind === "stopped") {
    status = `${t(PROBLEMS[saved.code] ?? "download_stopped")} ${t("nothing_lost")}`;
  } else if (saved.kind === "done") status = t("downloaded");

  return {
    title: t("languages_title"),
    lead: t("languages_lead"),
    body: (
      <>
        <div className="setup-languages">
          <SearchPicker
            ref={field}
            label={t("find_language")}
            options={found.map((id) => ({ id, textValue: ownName(id) }))}
            search={search}
            onSearch={setSearch}
            onPick={add}
            empty={t("none_found")}
          >
            {({ id, textValue }) => (
              <>
                <span lang={id}>{textValue}</span>
                <span className="setup-language-here">
                  {format.languageName(id) !== textValue && format.languageName(id)}
                </span>
              </>
            )}
          </SearchPicker>
          <TagGroup aria-label={t("chosen")} onRemove={remove}>
            <TagList className="setup-chosen">
              {selected.map((language) => (
                <Tag
                  key={language}
                  id={language}
                  className="setup-tag k-nick"
                  textValue={ownName(language)}
                >
                  <span lang={language}>{ownName(language)}</span>
                  <AriaButton slot="remove" className="setup-tag-remove">
                    <Icon name="close" />
                  </AriaButton>
                </Tag>
              ))}
            </TagList>
          </TagGroup>
          <p className="k-hidden" role="status">
            {news}
          </p>
        </div>
        {extras.length > 0 && (
          <div className="setup-larger">
            <Checkbox
              isSelected={wantsLarger || isFetching}
              isDisabled={isFetching}
              onChange={setWantsLarger}
            >
              {t("fewer_mistakes", {
                languages: new Intl.ListFormat(i18n.language).format(
                  [...new Set(larger.map(({ language }) => language))].map(format.languageName),
                ),
                size: format.megabytes(extras.reduce((sum, view) => sum + view.download_bytes, 0)),
              })}
            </Checkbox>
          </div>
        )}
        <div className="setup-actions">
          <Button
            isBlocked={selected.length === 0 || !isKnown}
            onPress={() => {
              if (needs) void download();
              else void save().then((isSaved) => isSaved && goOn());
            }}
          >
            {label}
          </Button>
          {isStopped && (
            <Button look="quiet" onPress={goOn}>
              {t("continue")}
            </Button>
          )}
        </div>
        {saved.kind === "running" && (
          <div className="setup-progress">
            <Progress
              label={t("download_progress")}
              value={saved.percent}
              text={t("downloading", { percent: format.percent(saved.percent) })}
            />
          </div>
        )}
        <StatusLine isError={saved.kind === "stopped"}>{status}</StatusLine>
      </>
    ),
    art: (
      <LanguageBlock
        large
        language={shown}
        fill={saved.kind === "done" && !needs ? "full" : isChanged ? 0 : saved.percent}
      />
    ),
  };
}
