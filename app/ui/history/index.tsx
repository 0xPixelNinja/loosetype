import "./history.css";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useApi } from "../api";
import type { Dictation } from "../generated/bindings";
import {
  Button,
  ConfirmDialog,
  EmptyState,
  Menu,
  SearchField,
  SplitPage,
  StatusLine,
  showMessage,
} from "../kit";
import { Details } from "./detail";
import { NoHistory } from "./empty";
import { HistoryList } from "./list";
import { ReadPanel } from "./read-panel";
import { useHistory } from "./use-history";

export function History() {
  const { t } = useTranslation("history");
  const api = useApi();
  const [search, setSearch] = useState("");
  const { data, failed, reload, loadMore } = useHistory(search);
  const [chosen, setChosen] = useState<string | null>(null);
  /** Brought back by Undo, and chosen as soon as it is in the list again. */
  const [returning, setReturning] = useState<string | null>(null);
  /** The dictation whose "What was read" is open. */
  const [readFor, setReadFor] = useState<string | null>(null);
  const [isAsking, setAsking] = useState(false);
  const page = useRef<HTMLDivElement>(null);
  const focusPage = useRef(false);

  const items = data?.items ?? [];
  const back = items.find((item) => item.id === returning);
  const current = back ?? items.find((item) => item.id === chosen) ?? items[0];
  /* Kept, so that a new dictation above it does not take its place. */
  if (current && current.id !== chosen) setChosen(current.id);
  if (back) setReturning(null);

  const isEmpty = data?.search === "" && items.length === 0;
  useEffect(() => {
    if (!isEmpty || !focusPage.current) return;
    focusPage.current = false;
    page.current?.focus();
  }, [isEmpty]);

  const remove = async ({ id }: Dictation) => {
    const at = items.findIndex((item) => item.id === id);
    const next = items[at + 1] ?? items[at - 1];
    focusPage.current = items.length === 1;
    const done = await api.deleteDictation(id);
    if (done.status === "error") {
      showMessage(t("not_deleted"));
      return;
    }
    setChosen(next?.id ?? null);
    setReadFor(null);
    showMessage(t("deleted"), () => {
      setReturning(id);
      void api.undoDelete(id).then((undone) => {
        showMessage(t(undone.status === "ok" ? "restored" : "not_restored"));
      });
    });
  };

  const removeAll = async () => {
    focusPage.current = true;
    const done = await api.deleteHistory();
    if (done.status === "error") showMessage(t("not_deleted"));
  };

  const closeRead = useCallback(() => setReadFor(null), []);

  const question = (
    <ConfirmDialog
      title={
        data?.hasMore || data?.search !== ""
          ? t("ask_all")
          : t("ask_counted", { count: items.length })
      }
      isOpen={isAsking}
      onClose={() => setAsking(false)}
      confirm={t("delete")}
      onConfirm={() => void removeAll()}
    >
      {t("ask_text")}
    </ConfirmDialog>
  );

  if (!data) {
    if (!failed) return null;
    return (
      <EmptyState
        isError
        title={t("not_loaded")}
        action={<Button onPress={() => void reload()}>{t("again")}</Button>}
      />
    );
  }
  if (isEmpty) {
    return (
      <div className="history-alone k-scroll" ref={page} tabIndex={-1}>
        <h1>{t("title")}</h1>
        <NoHistory />
        {question}
      </div>
    );
  }

  const isReading = current !== undefined && readFor === current.id;
  return (
    <div className={`history${isReading ? " history-reading" : ""}`}>
      <SplitPage
        header={
          <>
            <div className="history-top">
              <h1>{t("title")}</h1>
              <Menu
                label={t("more")}
                items={[
                  {
                    id: "all",
                    label: t("delete_all"),
                    icon: "trash",
                    isDestructive: true,
                    onAction: () => setAsking(true),
                  },
                ]}
              />
            </div>
            <SearchField label={t("search")} value={search} onChange={setSearch} />
          </>
        }
        list={
          <HistoryList
            items={items}
            chosen={current?.id ?? null}
            onChoose={setChosen}
            {...(data.hasMore ? { onMore: loadMore } : {})}
          />
        }
      >
        <div className="history-details k-scroll">
          {current ? (
            <Details
              dictation={current}
              onRead={() => setReadFor(current.id)}
              onDelete={() => void remove(current)}
            />
          ) : (
            <EmptyState
              title={t("no_result", { search: data.search })}
              action={<Button onPress={() => setSearch("")}>{t("clear_search")}</Button>}
            />
          )}
          {isReading && <ReadPanel id={current.id} onClose={closeRead} />}
        </div>
      </SplitPage>
      <div className="k-hidden">
        <StatusLine>{!current && t("no_result", { search: data.search })}</StatusLine>
      </div>
      {question}
    </div>
  );
}
