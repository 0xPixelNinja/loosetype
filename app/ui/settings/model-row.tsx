import { useState } from "react";
import { useTranslation } from "react-i18next";
import { type Api, useLoaded } from "../api";
import { Button } from "../kit";
import { ModelDialog, usePackName } from "./model-dialog";
import { Row } from "./row";
import type { GroupProps } from "./save";

const loadPacks = (api: Api) => api.packs();

export function ModelRow(props: GroupProps) {
  const { t } = useTranslation("settings");
  const packName = usePackName();
  const [isOpen, setOpen] = useState(false);
  const { data: packs, error } = useLoaded(loadPacks, ["pack", "settings"]);
  const { settings, notSaved } = props;
  const { model } = settings;
  const chosen = model.kind === "pack" ? packs?.find((p) => p.pack.id === model.id) : undefined;
  const isMissing = model.kind === "pack" && packs && chosen?.status.kind !== "installed";
  const problem =
    (notSaved === "model" && t("not_saved")) ||
    (error && t("models_unknown")) ||
    (isMissing && t("model_missing"));
  const value = model.kind === "automatic" ? t("automatic") : chosen && packName(chosen);
  return (
    <>
      <Row title={t("model")} problem={problem}>
        <div className="s-control">
          <span>{value}</span>
          <Button
            look="quiet"
            small
            aria-label={t("change_of", { name: t("model"), value: value ?? t("model_missing") })}
            isDisabled={!packs}
            onPress={() => setOpen(true)}
          >
            {t("change")}
          </Button>
        </div>
      </Row>
      {isOpen && packs && <ModelDialog {...props} packs={packs} onClose={() => setOpen(false)} />}
    </>
  );
}
