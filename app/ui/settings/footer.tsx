import { useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useApi, useLoaded } from "../api";
import type { ErrorCode } from "../generated/bindings";
import { useFormat } from "../i18n";
import { Button, Progress, StatusLine } from "../kit";

const loadUpdate = (api: Api) => api.updateState();

type Check = "idle" | "checking" | "current" | "offline" | "failed";

/** The version, and what is known about a newer one. */
export function Footer({ version }: { version: string }) {
  const { t } = useTranslation("settings");
  const api = useApi();
  const format = useFormat();
  const update = useLoaded(loadUpdate, ["update"]).data ?? { kind: "none" };
  const [check, setCheck] = useState<Check>("idle");
  const [refusal, setRefusal] = useState<ErrorCode>();

  const look = async () => {
    setCheck("checking");
    const answer = await api.checkForUpdate();
    if (answer.status === "error") {
      setCheck(answer.error.code === "offline" ? "offline" : "failed");
    } else setCheck(answer.data.kind === "none" ? "current" : "idle");
  };
  const restart = async () => {
    const answer = await api.restartToUpdate();
    setRefusal(answer.status === "error" ? answer.error.code : undefined);
  };

  const news = () => {
    if (update.kind === "ready") {
      if (refusal) return t(refusal === "busy" ? "restart_busy" : "restart_failed");
      return t("update_ready", { version: update.version });
    }
    if (check === "offline") return t("offline");
    if (check === "failed") return t("check_failed");
    if (update.kind === "failed") return t("update_failed");
    return check === "current" && t("up_to_date");
  };

  return (
    <footer className="s-foot">
      <span>{t("version", { version })}</span>
      <div className="s-update">
        <StatusLine>{news()}</StatusLine>
        {update.kind === "downloading" && (
          <Progress
            label={t("downloading_update")}
            value={update.percent}
            text={t("downloading_percent", { percent: format.percent(update.percent) })}
          />
        )}
        {update.kind === "ready" && (
          <Button look="quiet" small onPress={() => void restart()}>
            {t("restart")}
          </Button>
        )}
        {(update.kind === "none" || update.kind === "failed") && (
          <Button look="link" isBlocked={check === "checking"} onPress={() => void look()}>
            {check === "checking"
              ? t("checking")
              : t(update.kind === "failed" ? "try_again" : "check")}
          </Button>
        )}
      </div>
    </footer>
  );
}
