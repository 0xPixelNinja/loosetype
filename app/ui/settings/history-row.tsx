import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useApi } from "../api";
import { useFormat } from "../i18n";
import { ConfirmDialog, Select } from "../kit";
import { Row } from "./row";
import type { GroupProps } from "./save";

const CHOICES = [0, 1, 7, 14, 30, 90];

export function HistoryRow({ settings, save, notSaved, setNotSaved }: GroupProps) {
  const { t } = useTranslation("settings");
  const api = useApi();
  const format = useFormat();
  const [ask, setAsk] = useState({ days: 0, count: 0, isOpen: false });
  const control = useRef<HTMLDivElement>(null);
  const current = settings.retention_days;
  const choices = [...new Set([...CHOICES, current])].sort((a, b) => a - b);
  const keep = (value: number) => void save({ name: "retention_days", value });

  const choose = async (days: number) => {
    if (days >= current) return keep(days);
    const expired = await api.countExpired(days);
    if (expired.status === "error") return setNotSaved("retention_days");
    if (expired.data === 0) return keep(days);
    /* The list is still closing. The question gives the focus back to what has it now. */
    control.current?.querySelector("button")?.focus();
    setAsk({ days, count: expired.data, isOpen: true });
  };

  return (
    <>
      <Row
        title={t("history")}
        description={t("history_more")}
        problem={notSaved === "retention_days" && t("not_saved")}
      >
        <div ref={control}>
          <Select
            options={choices.map((days) => ({
              value: String(days),
              label: days === 0 ? t("keep_nothing") : t("days", { count: days }),
            }))}
            value={String(current)}
            onChange={(value) => void choose(Number(value))}
          />
        </div>
      </Row>
      <ConfirmDialog
        title={t(ask.days === 0 ? "delete_all" : "delete_older", {
          count: ask.count,
          number: format.number(ask.count),
        })}
        isOpen={ask.isOpen}
        onClose={() => setAsk((old) => ({ ...old, isOpen: false }))}
        confirm={t("delete")}
        onConfirm={() => keep(ask.days)}
      >
        {t("delete_text")}
      </ConfirmDialog>
    </>
  );
}
