import { useTranslation } from "react-i18next";

export function Setup() {
  const { t } = useTranslation("setup");
  return <h1>{t("title")}</h1>;
}
