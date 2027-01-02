import "./dictionary.css";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useApi, useLoaded } from "../api";
import type { DictionaryEntry } from "../generated/bindings";
import { Button, EmptyState, Page, PageHeader, SearchField, showMessage } from "../kit";
import { WordDialog } from "./word-dialog";
import { WordTable } from "./word-table";

const loadWords = (api: Api) => api.dictionary();
/** Search shows once the list is longer than this. */
const SEARCH_ABOVE = 10;

export function Dictionary() {
  const { t, i18n } = useTranslation("dictionary");
  const api = useApi();
  const { data, error, reload } = useLoaded(loadWords, ["dictionary_changed"]);
  const [search, setSearch] = useState("");
  const [dialog, setDialog] = useState<{ word?: DictionaryEntry; turn: number; isOpen: boolean }>({
    turn: 0,
    isOpen: false,
  });
  const page = useRef<HTMLDivElement>(null);
  const addButton = useRef<HTMLButtonElement>(null);
  /** The row that was deleted, until the list no longer has it. */
  const removed = useRef<{ id: number; row: number }>(undefined);
  const [added, setAdded] = useState<number>();
  /** The first word was added, and the button that led to it goes with the empty page. */
  const isFirst = useRef(false);

  const open = (word?: DictionaryEntry) =>
    setDialog(({ turn }) => ({ ...(word ? { word } : {}), turn: turn + 1, isOpen: true }));

  useEffect(() => {
    const addByKey = (event: KeyboardEvent) => {
      const isN =
        event.key.toLowerCase() === "n" || (event.code === "KeyN" && !/^[a-z]$/i.test(event.key));
      if (!isN || !(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
      event.preventDefault();
      if (document.querySelector('.k-dialog, [role="menu"]')) return;
      /* The dialog gives the focus back to where it was. */
      addButton.current?.focus();
      open();
    };
    window.addEventListener("keydown", addByKey);
    return () => window.removeEventListener("keydown", addByKey);
  });

  useEffect(() => {
    const gone = removed.current;
    if (!gone || !data || data.some((word) => word.id === gone.id)) return;
    removed.current = undefined;
    const rows = page.current?.querySelectorAll<HTMLElement>("tbody th button") ?? [];
    (rows[Math.min(gone.row, rows.length - 1)] ?? addButton.current)?.focus();
  }, [data]);

  useEffect(() => {
    if (!isFirst.current || dialog.isOpen || !data?.length) return;
    isFirst.current = false;
    addButton.current?.focus();
  }, [data, dialog.isOpen]);

  const words = data ? [...data].reverse() : [];
  const hasSearch = words.length > SEARCH_ABOVE;
  const lower = (text: string) => text.toLocaleLowerCase(i18n.language);
  const wanted = hasSearch ? lower(search.trim()) : "";
  const found = words.filter((word) =>
    lower(`${word.term}\n${word.sounds_like ?? ""}`).includes(wanted),
  );

  const remove = async (word: DictionaryEntry) => {
    removed.current = { id: word.id, row: found.indexOf(word) };
    const { status } = await api.removeWord(word.id);
    if (status === "error") {
      removed.current = undefined;
      showMessage(t("not_deleted"));
      return;
    }
    showMessage(t("deleted", { word: word.term }), () => {
      void api.undoRemoveWord(word.id).then((undone) => {
        showMessage(
          undone.status === "ok" ? t("restored", { word: word.term }) : t("not_restored"),
        );
      });
    });
  };

  const add = (
    <Button ref={addButton} icon="plus" onPress={() => open()}>
      {t("add")}
    </Button>
  );

  return (
    <Page>
      <div className="dictionary" ref={page}>
        <div className="dictionary-head">
          <PageHeader title={t("title")} />
          {words.length > 0 && add}
        </div>
        {error && (
          <EmptyState
            isError
            title={t("not_loaded")}
            action={<Button onPress={() => void reload()}>{t("again")}</Button>}
          />
        )}
        {data && words.length === 0 && <EmptyState title={t("empty")} action={add} />}
        {hasSearch && (
          <div className="dictionary-search">
            <SearchField label={t("search")} value={search} onChange={setSearch} />
          </div>
        )}
        {found.length > 0 && (
          <WordTable words={found} added={added} onEdit={open} onDelete={remove} />
        )}
        <p className="dictionary-none" role="status">
          {words.length > 0 && found.length === 0 && t("no_result", { search: search.trim() })}
        </p>
      </div>
      <WordDialog
        key={dialog.turn}
        word={dialog.word}
        isOpen={dialog.isOpen}
        onClose={() => setDialog((old) => ({ ...old, isOpen: false }))}
        onAdded={({ id, term }) => {
          setSearch("");
          setAdded(id);
          isFirst.current = words.length === 0;
          showMessage(t("added", { word: term }));
        }}
      />
    </Page>
  );
}
