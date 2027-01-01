import "./rows.css";
import { type ReactNode, useId, useRef } from "react";
import { Icon } from "./icon";
import { RowLabel } from "./row-label";
import { useWanted } from "./wanted-row";

export type SettingRowProps = {
  /** Lets `WantedRow` lead here. */
  name?: string;
  title: ReactNode;
  description?: ReactNode;
  /** One control. It is named by the row. */
  children: ReactNode;
};

export function SettingRow({ name, title, description, children }: SettingRowProps) {
  const id = useId();
  const row = useRef<HTMLDivElement>(null);
  const isWanted = useWanted(row, name);
  const more = description ? { "aria-describedby": `${id}-more` } : {};
  return (
    <div ref={row} className="k-setting" data-wanted={isWanted || undefined}>
      <div className="k-setting-text">
        <b id={id}>{title}</b>
        {description && (
          <span id={`${id}-more`} className="k-row-more">
            {description}
          </span>
        )}
      </div>
      <RowLabel value={{ "aria-labelledby": id, ...more }}>{children}</RowLabel>
    </div>
  );
}

export function ItemList({ label, children }: { label?: string; children: ReactNode }) {
  return (
    <ul className="k-items" aria-label={label}>
      {children}
    </ul>
  );
}

export type ItemRowProps = {
  title: ReactNode;
  /** The language of the title, when it is not the language of the app. */
  lang?: string;
  description?: ReactNode;
  /** The description says what went wrong. */
  isWrong?: boolean;
  /** A picture at the start, such as a `LanguageBlock`. */
  mark?: ReactNode;
  /** Buttons at the end. An `IconButton` or a `Menu` shows on pointing and on focus. */
  action?: ReactNode;
};

export function ItemRow({ title, lang, description, isWrong, mark, action }: ItemRowProps) {
  return (
    <li className="k-item">
      {mark}
      <div className="k-item-text">
        <b lang={lang}>{title}</b>
        {description && (
          <span className="k-row-more" role={isWrong ? "alert" : undefined}>
            {description}
          </span>
        )}
      </div>
      {action}
    </li>
  );
}

/** Short facts, all true (`check`) or all untrue (`close`). */
export function FactList({ mark, facts }: { mark: "check" | "close"; facts: readonly string[] }) {
  return (
    <ul className="k-facts">
      {facts.map((fact) => (
        <li key={fact}>
          <Icon name={mark} />
          {fact}
        </li>
      ))}
    </ul>
  );
}
