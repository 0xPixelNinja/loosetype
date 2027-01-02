import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { Dictation } from "../generated/bindings";
import { useFormat } from "../i18n";
import { Button, Segments, Tooltip } from "../kit";
import { Deck } from "./deck";
import { daysLeft, problemOf, textOf } from "./dictation";
import { Failed } from "./failed";
import { Problem } from "./problem";
import { said } from "./said";

export type Mode = "typed" | "said";

/* How long a text is decides how large it is set. */
const SHORT = 110;
const LONG_TEXT = 320;

type DetailsProps = { dictation: Dictation; onRead: () => void; onDelete: () => void };

/** The chosen dictation: its facts, its text and what can be done with it. */
export function Details({ dictation, onRead, onDelete }: DetailsProps) {
  const [mode, setMode] = useState<Mode>("typed");
  const [of, setOf] = useState(dictation.id);
  /* Another one starts as it was typed. The foot stays, so the focus stays on its buttons. */
  if (of !== dictation.id) {
    setOf(dictation.id);
    setMode("typed");
  }
  const text = textOf(dictation);
  const problem = text ? problemOf(dictation) : undefined;
  return (
    <div className="history-detail">
      <div className="history-view">
        {problem && <Problem dictation={dictation} problem={problem} />}
        <Facts dictation={dictation} {...(text ? { mode, onMode: setMode } : {})} />
        {text ? (
          <Text dictation={dictation} text={text} mode={mode} />
        ) : (
          <Failed key={dictation.id} dictation={dictation} />
        )}
      </div>
      <Deck
        dictation={dictation}
        {...(text ? { version: mode, onRead } : {})}
        onDelete={onDelete}
      />
    </div>
  );
}

type FactsProps = { dictation: Dictation; mode?: Mode; onMode?: (mode: Mode) => void };

function Facts({ dictation, mode, onMode }: FactsProps) {
  const { t } = useTranslation("history");
  const format = useFormat();
  const left = daysLeft(dictation);
  const leftText = t("days_left", { count: left.days });
  const { started_at, app_name, language } = dictation;
  return (
    <div className="history-facts">
      <Tooltip text={leftText}>
        <Button look="link">
          {t("when", { day: format.day(started_at), time: format.time(started_at) })}
        </Button>
      </Tooltip>
      {app_name && <span dir="auto">{app_name}</span>}
      {mode && language && <span>{format.languageName(language)}</span>}
      {left.isSoon && <b>{leftText}</b>}
      {mode && onMode && (
        <Segments
          label={t("version")}
          options={[
            { value: "typed", label: t("typed") },
            { value: "said", label: t("said") },
          ]}
          value={mode}
          onChange={onMode}
        />
      )}
    </div>
  );
}

function Text({ dictation, text, mode }: { dictation: Dictation; text: string; mode: Mode }) {
  const size = text.length < SHORT ? "short" : text.length > LONG_TEXT ? "long" : "medium";
  const language = dictation.language ?? undefined;
  return (
    <p className={`history-text history-text-${size}`} lang={language} dir="auto">
      {mode === "typed"
        ? text
        : said(dictation.original ?? text, text, language).map((piece, place) =>
            piece.isLeftOut ? (
              // biome-ignore lint/suspicious/noArrayIndexKey: the pieces of one text keep their places
              <span key={place} className="history-left-out">
                {piece.text}
              </span>
            ) : (
              piece.text
            ),
          )}
    </p>
  );
}
