import { useTranslation } from "react-i18next";
import { type Api, useLoaded } from "../api";
import { Select } from "../kit";
import { Row } from "./row";
import type { GroupProps } from "./save";

const AUTOMATIC = "automatic";
const loadDevices = (api: Api) => api.microphones();

export function MicrophoneRow({ settings, save, notSaved }: GroupProps) {
  const { t } = useTranslation("settings");
  const { data: devices, error } = useLoaded(loadDevices, [
    "microphones_changed",
    "permissions_changed",
  ]);
  const chosen = settings.microphone;
  const isUnplugged = !!chosen && devices !== undefined && !devices.some((d) => d.id === chosen);
  const problem =
    (notSaved === "microphone" && t("not_saved")) ||
    (error && t("mic_unknown")) ||
    (isUnplugged && t("mic_unplugged")) ||
    (devices?.length === 0 && t("mic_none"));
  const options = [
    { value: AUTOMATIC, label: t("automatic") },
    ...(devices ?? []).map((device) => ({ value: device.id, label: device.name })),
    ...(isUnplugged ? [{ value: chosen, label: t("mic_missing") }] : []),
  ];
  return (
    <Row name="microphone" title={t("microphone")} problem={problem}>
      <Select
        options={options}
        value={chosen ?? AUTOMATIC}
        onChange={(value) =>
          void save({ name: "microphone", value: value === AUTOMATIC ? null : value })
        }
      />
    </Row>
  );
}
