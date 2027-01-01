import { useTranslation } from "react-i18next";

export function Packs() {
  const { t } = useTranslation("packs");
  return <h1>{t("title")}</h1>;
}
