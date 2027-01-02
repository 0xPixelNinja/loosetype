import { useTranslation } from "react-i18next";
import { type Api, useApi, useLoaded } from "../api";
import type { Dictation } from "../generated/bindings";
import { Menu, Notice, showMessage } from "../kit";
import type { problemOf } from "./dictation";

const loadMicrophones = (api: Api) => api.microphones();
const loadSettings = (api: Api) => api.settings();

type ProblemProps = { dictation: Dictation; problem: NonNullable<ReturnType<typeof problemOf>> };

/** Something went wrong, but there are words. */
export function Problem({ dictation, problem }: ProblemProps) {
  const { t } = useTranslation("history");
  const count = Math.round(dictation.duration_ms / 1000);
  return (
    <Notice title={t(problem.title)} {...(problem.microphone ? { action: <Microphones /> } : {})}>
      {problem.stopped ? t("stopped_at", { count }) : t("copy_instead")}
    </Notice>
  );
}

function Microphones() {
  const { t } = useTranslation("history");
  const api = useApi();
  const devices = useLoaded(loadMicrophones, ["microphones_changed"]).data ?? [];
  const settings = useLoaded(loadSettings, ["settings"]).data;
  const inUse = settings?.microphone ?? devices.find((device) => device.is_default)?.id;
  const use = async (id: string, name: string) => {
    const done = await api.changeSetting({ name: "microphone", value: id });
    showMessage(done.status === "ok" ? t("using", { name }) : t("not_saved"));
  };
  if (devices.length === 0) return null;
  return (
    <Menu
      label={t("choose_microphone")}
      showsLabel
      items={devices.map((device) => ({
        id: device.id,
        label: device.name,
        ...(device.id === inUse ? { icon: "check" as const } : {}),
        onAction: () => void use(device.id, device.name),
      }))}
    />
  );
}
