import { useTranslation } from "react-i18next";
import { Button, Icon, Popover, SpotPicker, Switch } from "../kit";
import { Row } from "./row";
import type { GroupProps } from "./save";

export function BarRow({ settings, save, notSaved }: GroupProps) {
  const { t } = useTranslation("settings");
  const place = t(`kit:${settings.bar_spot}`);
  const problem = (notSaved === "bar_spot" || notSaved === "hide_idle_bar") && t("not_saved");
  return (
    <Row title={t("bar")} problem={problem}>
      <Popover
        label={t("bar")}
        trigger={
          <Button look="quiet" aria-label={`${t("bar")}: ${place}`}>
            {place}
            <Icon name="down" />
          </Button>
        }
      >
        <div className="s-place">
          <SpotPicker
            value={settings.bar_spot}
            onChange={(value) => void save({ name: "bar_spot", value })}
          />
          <p className="s-drag">{t("bar_drag")}</p>
          <div className="s-hide">
            <span aria-hidden="true">{t("bar_hide")}</span>
            <Switch
              label={t("bar_hide")}
              isSelected={settings.hide_idle_bar}
              onChange={(value) => void save({ name: "hide_idle_bar", value })}
            />
          </div>
        </div>
      </Popover>
    </Row>
  );
}
