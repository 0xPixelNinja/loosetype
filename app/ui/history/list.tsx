import { memo, useLayoutEffect, useMemo, useRef } from "react";
import { ListLayout, Virtualizer } from "react-aria-components/Virtualizer";
import { useTranslation } from "react-i18next";
import type { Dictation } from "../generated/bindings";
import { useFormat } from "../i18n";
import { PickList, PickRow, PickSection } from "../kit";
import { daysLeft, noTextTitle, textOf } from "./dictation";

/* Only the rows in view are in the page. Their real heights are measured as they appear. */
const LAYOUT = { estimatedRowHeight: 72, estimatedHeadingHeight: 50, padding: 10 };

type ListProps = {
  items: readonly Dictation[];
  chosen: string | null;
  onChoose: (id: string) => void;
  onMore?: () => void;
};

/** By day, newest first. */
export const HistoryList = memo(function HistoryList(props: ListProps) {
  const { items, chosen, onChoose, onMore } = props;
  const { t } = useTranslation("history");
  const format = useFormat();
  const box = useRef<HTMLDivElement>(null);
  useSteadyRow(box, items, chosen);

  /* The same elements until the rows change, so that choosing one stays quick with thousands. */
  const sections = useMemo(() => {
    const names = new Map<number, string>();
    const days = new Map<string, Dictation[]>();
    for (const item of items) {
      const start = new Date(item.started_at).setHours(0, 0, 0, 0);
      const day = names.get(start) ?? format.day(item.started_at);
      names.set(start, day);
      const rows = days.get(day);
      if (rows) rows.push(item);
      else days.set(day, [item]);
    }
    let position = 0;
    return [...days].map(([day, rows]) => (
      <PickSection key={day} title={day}>
        {rows.map((item) => {
          const text = textOf(item);
          const left = daysLeft(item);
          const meta = [format.time(item.started_at)];
          if (item.app_name) meta.push(item.app_name);
          position += 1;
          return (
            <PickRow
              key={item.id}
              id={item.id}
              title={text ?? t(noTextTitle(item))}
              {...(text && item.language ? { lang: item.language } : {})}
              meta={meta}
              position={position}
              {...(left.isSoon ? { note: t("days_left", { count: left.days }) } : {})}
            />
          );
        })}
      </PickSection>
    ));
  }, [items, format, t]);

  return (
    <div className="history-list" ref={box}>
      <Virtualizer layout={ListLayout} layoutOptions={LAYOUT}>
        <PickList
          label={t("title")}
          value={chosen}
          onChange={onChoose}
          {...(onMore ? { onMore } : {})}
        >
          {sections}
        </PickList>
      </Virtualizer>
    </div>
  );
});

/**
 * Rows that arrive above push the others down. When the user has scrolled away from the top, the
 * chosen row stays where it is on the screen.
 */
function useSteadyRow(
  box: React.RefObject<HTMLDivElement | null>,
  items: readonly Dictation[],
  chosen: string | null,
) {
  const before = useRef<{ items: readonly Dictation[]; place: number }>(undefined);
  useLayoutEffect(() => {
    const scroller = box.current?.querySelector("[role=listbox]");
    const old = before.current;
    const place = items.findIndex((item) => item.id === chosen);
    before.current = { items, place };
    if (!scroller || !old || old.items === items || scroller.scrollTop === 0) return;
    const was = old.items.findIndex((item) => item.id === chosen);
    if (was < 0 || place < 0 || was === place) return;
    const row = scroller.querySelector(`[data-key="${chosen}"]`)?.parentElement;
    if (row) scroller.scrollTop += (place - was) * row.offsetHeight;
  }, [box, items, chosen]);
}
