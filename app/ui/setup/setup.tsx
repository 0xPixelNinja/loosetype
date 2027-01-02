import "./setup.css";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { Screen } from "../generated/bindings";
import {
  Button,
  EmptyState,
  Logo,
  PageHeader,
  pasteShortcut,
  StatusLine,
  type Step,
  Steps,
  useShortcutName,
} from "../kit";
import { useAccess } from "./access";
import { useCrash } from "./crash";
import { type Ready, useCommands, useSetupData } from "./data";
import { useEnd } from "./end";
import { useLanguages } from "./languages";
import { useMicrophone } from "./microphone";
import { useOutcome, usePractice } from "./practice";
import { facts, resume, type StepId, stepsOf } from "./progress";

/** One question at a time, in the whole window. */
export function Setup() {
  const { t } = useTranslation("setup");
  const { ready, hasFailed, retry } = useSetupData();
  if (ready) return <Wizard ready={ready} />;
  return (
    <main className="setup">
      {hasFailed && (
        <EmptyState
          isError
          title={t("not_loaded")}
          action={<Button onPress={retry}>{t("try_again")}</Button>}
        />
      )}
    </main>
  );
}

function Wizard({ ready }: { ready: Ready }) {
  const { t } = useTranslation("setup");
  const nameOf = useShortcutName();
  const commands = useCommands();
  const ids = stepsOf(ready.platform);
  const [step, setStep] = useState<StepId>(() => resume(ready));
  const [furthest, setFurthest] = useState(() => ids.indexOf(step));
  const [isFinished, setFinished] = useState(false);
  const said = useOutcome(step === "try" && !isFinished);

  const go = (next: StepId) => {
    commands.forget();
    setFinished(false);
    setStep(next);
    setFurthest((before) => Math.max(before, ids.indexOf(next)));
  };
  /* Later answers must not undo a move made in the meantime. */
  const goOnFrom = (from: StepId) => () => {
    const next = ids[ids.indexOf(from) + 1];
    if (next) go(next);
  };
  const openScreen = (screen: Screen) => {
    if (screen === "settings") go("microphone");
    if (screen === "packs") go("languages");
  };

  const { run } = commands;
  const access = useAccess(ready, run, goOnFrom("access"), step === "access" && !isFinished);
  const views = {
    languages: useLanguages(ready, run, goOnFrom("languages")),
    microphone: useMicrophone(ready, run, goOnFrom("microphone")),
    access,
    crash: useCrash(ready, run, goOnFrom("crash"), () => go("languages")),
    try: usePractice(ready, run, said, {
      finish: () => setFinished(true),
      answer: () => go("crash"),
      openScreen,
    }),
  };
  const end = useEnd(ready, run);
  const view = isFinished ? end : views[step];

  const met = {
    ...facts(ready),
    try: said.outcome === "typed" || said.outcome === "copied",
  };
  const now = isFinished ? null : step;
  const steps: Step<StepId>[] = ids.map((id, index) => {
    /* A step ahead is not shown as done, even when the system already allows what it asks for. */
    const isDone = met[id] && id !== now && (index <= furthest || isFinished);
    /* Where the system cannot say and the user did, nothing is claimed either way. */
    const isTold = id === "access" && access.isToldOn;
    const isPassed = !met[id] && !isTold && id !== now && (index < furthest || isFinished);
    let note: string | undefined;
    if (isPassed && id === "access") note = nameOf(pasteShortcut("mac"), "mac");
    else if (isPassed) note = t(id === "crash" ? "not_answered" : "skipped");
    const isLocked = id === "try" && now !== "try" && !met.languages;
    return {
      id,
      label: t(id),
      state: isDone ? "done" : isPassed ? "skipped" : "todo",
      ...(note ? { note } : {}),
      ...(isLocked ? { blocked: t("locked") } : {}),
    };
  });
  const back = ids[ids.indexOf(step) - 1];

  return (
    <main className="setup">
      <div className="setup-head">
        <h2 className="k-hidden">{t("title")}</h2>
        <Logo />
        <Steps label={t("title")} steps={steps} value={now} onChange={go} />
      </div>
      <div className={`setup-body${view.art ? "" : " setup-body-wide"}`}>
        <div className="setup-text">
          <PageHeader large takesFocus title={view.title}>
            {view.lead}
          </PageHeader>
          <div key={now ?? "end"}>{view.body}</div>
          <StatusLine isError>{commands.hasFailed ? t("failed") : ""}</StatusLine>
        </div>
        {view.art && <div className="setup-art">{view.art}</div>}
      </div>
      <div className="setup-foot">
        {back && !isFinished && (
          <Button look="quiet" icon="back" onPress={() => go(back)}>
            {t("back")}
          </Button>
        )}
      </div>
    </main>
  );
}
