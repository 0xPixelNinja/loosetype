import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useApi } from "../api";
import type { DictionaryEntry } from "../generated/bindings";
import { FormDialog, TextField } from "../kit";

type Props = {
  /** The word to change, or none to add one. */
  word: DictionaryEntry | undefined;
  /** What was written in place of a word about to be added. */
  heard?: string;
  isOpen: boolean;
  onClose: () => void;
  onAdded: (word: DictionaryEntry) => void;
};

export function WordDialog({ word, heard = "", isOpen, onClose, onAdded }: Props) {
  const { t } = useTranslation("dictionary");
  const api = useApi();
  const [term, setTerm] = useState(word?.term ?? "");
  const [sounds, setSounds] = useState(word?.sounds_like ?? heard);
  const [wrong, setWrong] = useState<"no_word" | "repeated">();
  const [isSaving, setSaving] = useState(false);
  const [hasFailed, setFailed] = useState(false);
  const field = useRef<HTMLInputElement>(null);

  const reject = (why: "no_word" | "repeated") => {
    setWrong(why);
    field.current?.focus();
  };

  const save = async () => {
    setFailed(false);
    if (!term.trim()) return reject("no_word");
    setSaving(true);
    const draft = {
      term: term.trim(),
      sounds_like: sounds.trim() || null,
      language: word?.language ?? null,
    };
    const saved = word ? await api.changeWord(word.id, draft) : await api.addWord(draft);
    setSaving(false);
    if (saved.status === "ok") {
      if (!word) onAdded(saved.data);
      onClose();
    } else if (saved.error.code === "invalid_input") reject("repeated");
    else setFailed(true);
  };

  return (
    <FormDialog
      title={t(word ? "edit_title" : "add")}
      submit={t(word ? "save" : "add")}
      isOpen={isOpen}
      onClose={onClose}
      onSubmit={() => void save()}
      isBlocked={isSaving}
      error={hasFailed ? t("not_saved") : undefined}
    >
      <TextField
        ref={field}
        label={t("word")}
        value={term}
        onChange={(value) => {
          setTerm(value);
          setWrong(undefined);
        }}
        error={wrong && t(wrong)}
        spellCheck="false"
        isRequired
      />
      <TextField
        label={t("sounds_like")}
        value={sounds}
        onChange={setSounds}
        placeholder={t("optional")}
        spellCheck="false"
      />
    </FormDialog>
  );
}
