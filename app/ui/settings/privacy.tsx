import { useTranslation } from "react-i18next";
import { Switch } from "../kit";
import { Group } from "./group";
import { HistoryRow } from "./history-row";
import { Row } from "./row";
import type { GroupProps } from "./save";

export function Privacy(props: GroupProps) {
  const { t } = useTranslation("settings");
  const { settings, save, notSaved } = props;
  return (
    <Group title={t("privacy")}>
      <Row
        title={t("nearby")}
        description={t("nearby_more")}
        problem={notSaved === "read_nearby_text" && t("not_saved")}
      >
        <Switch
          isSelected={settings.read_nearby_text}
          onChange={(value) => void save({ name: "read_nearby_text", value })}
        />
      </Row>
      <HistoryRow {...props} />
      <Row
        title={t("crash")}
        description={t("crash_more")}
        problem={notSaved === "crash_reports" && t("not_saved")}
      >
        <Switch
          isSelected={settings.crash_reports === "yes"}
          onChange={(on) => void save({ name: "crash_reports", value: on ? "yes" : "no" })}
        />
      </Row>
      <Row
        title={t("usage")}
        description={t("usage_more")}
        problem={notSaved === "usage_counts" && t("not_saved")}
      >
        <Switch
          isSelected={settings.usage_counts === "yes"}
          onChange={(on) => void save({ name: "usage_counts", value: on ? "yes" : "no" })}
        />
      </Row>
    </Group>
  );
}
