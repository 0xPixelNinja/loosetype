import type { MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import type { DictionaryEntry } from "../generated/bindings";
import { Button, Menu, Table } from "../kit";

type Props = {
  words: readonly DictionaryEntry[];
  /** The word that was just added. It drops into place. */
  added: number | undefined;
  onEdit: (word: DictionaryEntry) => void;
  onDelete: (word: DictionaryEntry) => void;
};

/** A press anywhere on a row is a press on its word. */
function pressRow({ target }: MouseEvent) {
  if (!(target instanceof Element) || target.closest("button")) return;
  const word = target.closest("tbody tr")?.querySelector<HTMLButtonElement>("th button");
  word?.focus();
  word?.click();
}

export function WordTable({ words, added, onEdit, onDelete }: Props) {
  const { t } = useTranslation("dictionary");
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: the keyboard uses the word's button
    // biome-ignore lint/a11y/useKeyWithClickEvents: the same
    <div className="dictionary-table" onClick={pressRow}>
      <Table
        label={t("title")}
        rows={words}
        rowId={(word) => word.id}
        columns={[
          {
            id: "word",
            title: t("word"),
            isMain: true,
            cell: (word) => (
              <span className={word.id === added ? "dictionary-added" : undefined}>
                <Button look="link" onPress={() => onEdit(word)}>
                  <bdi>{word.term}</bdi>
                </Button>
              </span>
            ),
          },
          {
            id: "sounds",
            title: t("sounds_like"),
            cell: (word) => <bdi>{word.sounds_like}</bdi>,
          },
          {
            id: "more",
            title: t("more"),
            isAction: true,
            cell: (word) => (
              <Menu
                label={t("more_for", { word: word.term })}
                items={[
                  { id: "edit", label: t("edit"), icon: "edit", onAction: () => onEdit(word) },
                  {
                    id: "delete",
                    label: t("delete"),
                    icon: "trash",
                    isDestructive: true,
                    onAction: () => onDelete(word),
                  },
                ]}
              />
            ),
          },
        ]}
      />
    </div>
  );
}
