import "./pick-list.css";
import type { ComponentProps, ReactNode } from "react";
import { Header } from "react-aria-components/Header";
import {
  ListBox,
  ListBoxItem,
  ListBoxLoadMoreItem,
  ListBoxSection,
} from "react-aria-components/ListBox";

export type PickListProps = {
  label: string;
  /** The `id` of the chosen row. */
  value: string | null;
  onChange: (id: string) => void;
  /** `PickSection` and `PickRow`. */
  children: ReactNode;
  /** Called when the end comes into view. Leave out when there is nothing more. */
  onMore?: () => void;
  isLoadingMore?: boolean;
};

/** A list with one chosen row, for a screen that shows its details beside it. */
export function PickList(props: PickListProps) {
  const { label, value, onChange, children, onMore, isLoadingMore = false } = props;
  return (
    <ListBox
      className="k-picks k-scroll"
      aria-label={label}
      selectionMode="single"
      selectionBehavior="replace"
      disallowEmptySelection
      selectedKeys={value === null ? [] : [value]}
      onSelectionChange={(keys) => {
        if (keys === "all") return;
        for (const key of keys) onChange(String(key));
      }}
    >
      {children}
      {onMore && <ListBoxLoadMoreItem onLoadMore={onMore} isLoading={isLoadingMore} />}
    </ListBox>
  );
}

export function PickSection({ title, children }: { title: string; children: ReactNode }) {
  return (
    <ListBoxSection>
      <Header className="k-picks-title">{title}</Header>
      {children}
    </ListBoxSection>
  );
}

export type PickRowProps = {
  id: string;
  title: string;
  /** The language of the title. Its direction follows the text. */
  lang?: string;
  /** Small facts under the title. */
  meta?: readonly string[];
  /** One fact that stands out, at the end. */
  note?: string;
  /** The place among all rows, from 1. The list itself would count the titles of sections too. */
  position?: number;
};

export function PickRow({ id, title, lang, meta = [], note, position }: PickRowProps) {
  const place = position === undefined ? {} : { "aria-posinset": position };
  return (
    <ListBoxItem
      id={id}
      className="k-pick"
      textValue={title}
      render={(row) => <div {...(row as ComponentProps<"div">)} {...place} />}
    >
      <span className="k-pick-title" lang={lang} dir="auto">
        {title}
      </span>
      <span className="k-pick-meta">
        {meta.map((fact) => (
          <span key={fact}>{fact}</span>
        ))}
        {note && <b>{note}</b>}
      </span>
    </ListBoxItem>
  );
}
