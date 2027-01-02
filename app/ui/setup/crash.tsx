import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useApi } from "../api";
import type { Consent } from "../generated/bindings";
import { Button, Dialog, FactList, Section } from "../kit";
import { BrokenBlock } from "./art";
import type { Ready, Run } from "./data";
import { facts } from "./progress";
import type { View } from "./view";

const ANSWERS: readonly [Consent, string][] = [
  ["yes", "send_reports"],
  ["no", "do_not_send"],
];

export function useCrash(
  ready: Ready,
  run: Run,
  goOn: () => void,
  fix: (step: "languages" | "microphone") => void,
): View {
  const { t } = useTranslation("setup");
  const api = useApi();
  const [isOpen, setOpen] = useState(false);
  const answer = ready.settings.crash_reports;
  const met = facts(ready);
  const canTry = met.languages && met.microphone;
  const missing = met.languages ? "microphone" : "languages";
  return {
    title: t("crash_title"),
    lead: t("crash_lead"),
    body: (
      <>
        <div className="setup-actions">
          {ANSWERS.map(([value, label]) => (
            <Button
              key={value}
              look="quiet"
              aria-pressed={answer === value}
              {...(answer === value ? { icon: "check" as const } : {})}
              onPress={() => {
                void run(api.changeSetting({ name: "crash_reports", value })).then((isSaved) => {
                  if (isSaved && canTry) goOn();
                });
              }}
            >
              {t(label)}
            </Button>
          ))}
        </div>
        {answer !== "not_asked" && !canTry && (
          <div className="setup-why">
            <p role="status">{t("locked")}</p>
            <Button onPress={() => fix(missing)}>{t(missing)}</Button>
          </div>
        )}
        <div className="setup-more">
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
      </>
    ),
    art: <BrokenBlock />,
  };
}
