import "./packs.css";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useFormat } from "../i18n";
import { Button, ConfirmDialog, EmptyState, ItemList, Page, PageHeader } from "../kit";
import { AddDialog } from "./add-dialog";
import { LanguageRow } from "./language-row";
import { isInstalled, servingPack } from "./serving";
import { useLanguages } from "./use-languages";

export function Packs() {
  const { t } = useTranslation("packs");
  const { languageName } = useFormat();
  const { languages, views, hasFailed, reload, refused, ...actions } = useLanguages();
  const [dialog, setDialog] = useState({ turn: 0, isOpen: false });
  const [asked, setAsked] = useState<string>();
  const [news, setNews] = useState("");
  const page = useRef<HTMLDivElement>(null);
  const addButton = useRef<HTMLButtonElement>(null);
  /** Where the focus goes when the list has changed. */
  const wanted = useRef<{ tag: string; place: number; isGone: boolean }>(undefined);
  const states = useRef(new Map<string, string>());
  const rows = languages && views ? languages : undefined;

  /* Says when a download starts and ends. A failure speaks for itself on its row. */
  useEffect(() => {
    if (!languages || !views) return;
    for (const tag of languages) {
      const kind = servingPack(views, tag)?.status.kind ?? "";
      const before = states.current.get(tag);
      states.current.set(tag, kind);
      if (before === undefined || before === kind) continue;
      const name = languageName(tag);
      if (kind === "downloading") setNews(t("news_downloading", { name }));
      else if (kind === "installed") setNews(t("news_ready", { name }));
    }
  }, [languages, views, languageName, t]);

  useEffect(() => {
    const target = wanted.current;
    if (!target || !languages) return;
    const at = languages.indexOf(target.tag);
    if (target.isGone ? at >= 0 : at !== 0) return;
    wanted.current = undefined;
    const items = page.current?.querySelectorAll("li") ?? [];
    const item = items[target.isGone ? Math.min(target.place, items.length - 1) : 0];
    const buttons = item?.querySelectorAll("button") ?? [];
    (buttons[buttons.length - 1] ?? addButton.current)?.focus();
  }, [languages]);

  const leave = (tag: string) => {
    wanted.current = { tag, place: languages?.indexOf(tag) ?? 0, isGone: true };
  };

  const remove = (tag: string) => {
    const ready = languages?.filter((other) => views && isInstalled(views, other)) ?? [];
    if (ready.length === 1 && ready[0] === tag) {
      setAsked(tag);
      return;
    }
    leave(tag);
    void actions.remove(tag, true);
  };

  const add = (
    <Button
      ref={addButton}
      icon="plus"
      onPress={() => setDialog(({ turn }) => ({ turn: turn + 1, isOpen: true }))}
    >
      {t("add")}
    </Button>
  );

  return (
    <Page>
      <div className="packs" ref={page}>
        <div className="packs-head">
          <PageHeader title={t("title")} />
          {rows && rows.length > 0 && add}
        </div>
        {hasFailed && (
          <EmptyState
            isError
            title={t("not_loaded")}
            action={<Button onPress={reload}>{t("again")}</Button>}
          />
        )}
        {rows?.length === 0 && <EmptyState title={t("empty")} action={add} />}
        {views && rows && rows.length > 0 && (
          <div className="packs-list">
            <ItemList label={t("title")}>
              {rows.map((tag, place) => {
                const serving = servingPack(views, tag);
                const id = serving?.pack.id;
                return (
                  <LanguageRow
                    key={tag}
                    tag={tag}
                    status={serving?.status}
                    refused={id ? refused[id] : undefined}
                    isFirst={place === 0}
                    onDownload={() => id && void actions.download(id)}
                    onStop={() => {
                      if (!id) return;
                      if (!isInstalled(views, tag)) leave(tag);
                      void actions.stop(id);
                    }}
                    onUseFirst={() => {
                      wanted.current = { tag, place: 0, isGone: false };
                      void actions.putFirst(tag);
                    }}
                    onRemove={() => remove(tag)}
                  />
                );
              })}
            </ItemList>
          </div>
        )}
        <p className="k-hidden" role="status">
          {news}
        </p>
      </div>
      {views && languages && (
        <AddDialog
          key={dialog.turn}
          isOpen={dialog.isOpen}
          taken={languages}
          views={views}
          onClose={() => setDialog((old) => ({ ...old, isOpen: false }))}
          onAdd={(tags, ids) => void actions.add(tags, ids)}
        />
      )}
      <ConfirmDialog
        title={t("only_title")}
        confirm={t("remove")}
        isOpen={asked !== undefined}
        onClose={() => setAsked(undefined)}
        onConfirm={() => {
          if (!asked) return;
          leave(asked);
          void actions.remove(asked, false);
        }}
      >
        {t("only_text")}
      </ConfirmDialog>
    </Page>
  );
}
