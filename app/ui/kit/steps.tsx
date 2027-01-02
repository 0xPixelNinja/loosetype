import "./steps.css";
import { useTranslation } from "react-i18next";
import { Icon } from "./icon";

export type Step<T extends string> = {
  id: T;
  label: string;
  state: "todo" | "done" | "skipped";
  /** A few words under the name, such as why it was skipped. */
  note?: string;
  /** Why this step cannot be opened yet. */
  blocked?: string;
};

export type StepsProps<T extends string> = {
  label: string;
  steps: readonly Step<T>[];
  /** `null` when everything is finished. */
  value: T | null;
  onChange: (id: T) => void;
};

/** The steps of setup. The one in hand is a loose block. */
export function Steps<T extends string>({ label, steps, value, onChange }: StepsProps<T>) {
  const { t } = useTranslation("kit");
  return (
    <ol className="k-steps" aria-label={label}>
      {steps.map((step, index) => {
        const now = step.id === value;
        return (
          <li key={step.id}>
            <button
              type="button"
              /* WebKit on a Mac leaves a button without it out of the Tab order. */
              tabIndex={0}
              className={`k-step${now ? " k-nick" : ""}`}
              data-state={step.state}
              aria-current={now ? "step" : undefined}
              aria-disabled={step.blocked ? true : undefined}
              title={step.blocked}
              onClick={() => {
                if (!step.blocked) onChange(step.id);
              }}
            >
              {step.state === "done" && !now && <Icon name="check" />}
              <span>
                <span className="k-hidden">
                  {t("step_of", { number: index + 1, count: steps.length })}{" "}
                </span>
                {step.label}
                <span className="k-hidden">
                  {step.state === "done" && !now && `, ${t("step_done")}`}
                  {step.blocked && `, ${step.blocked}`}{" "}
                </span>
                {step.note && !now && <small>{step.note}</small>}
              </span>
            </button>
          </li>
        );
      })}
    </ol>
  );
}
