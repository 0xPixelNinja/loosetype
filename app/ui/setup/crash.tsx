import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useApi } from "../api";
import type { Consent } from "../generated/bindings";
import { Button, Dialog, FactList, Section } from "../kit";
import type { Run } from "./data";

const ANSWERS: readonly [Consent, string][] = [
  ["yes", "send_reports"],
  ["no", "do_not_send"],
];

/** Asked on the last page, and free to leave open: without a yes nothing is sent. */
export function CrashQuestion({ answer, run }: { answer: Consent; run: Run }) {
  const { t } = useTranslation("setup");
  const api = useApi();
  const [isOpen, setOpen] = useState(false);
  return (
    <section className="setup-crash" aria-labelledby="setup-crash-title">
      <div className="setup-crash-head">
        <h2 id="setup-crash-title">{t("crash_title")}</h2>
        <p className="setup-crash-lead">{t("crash_lead")}</p>
      </div>
      <div className="setup-crash-answers">
        {ANSWERS.map(([value, label]) => (
          <Button
            key={value}
            small
            look="quiet"
            aria-pressed={answer === value}
            {...(answer === value ? { icon: "check" as const } : {})}
            onPress={() => void run(api.changeSetting({ name: "crash_reports", value }))}
          >
            {t(label)}
          </Button>
        ))}
        <Button look="link" onPress={() => setOpen(true)}>
          {t("report_question")}
        </Button>
      </div>
      <Dialog
        title={t("report_question")}
        isOpen={isOpen}
        onClose={() => setOpen(false)}
        actions={<Button onPress={() => setOpen(false)}>{t("close")}</Button>}
      >
        <Section size="text" title={t("sent")}>
          <FactList mark="check" facts={[t("sent_code"), t("sent_versions"), t("sent_pack")]} />
        </Section>
        <Section size="text" title={t("never_sent")}>
          <FactList
            mark="close"
            facts={[t("never_voice"), t("never_dictionary"), t("never_screen")]}
          />
        </Section>
      </Dialog>
    </section>
  );
}
