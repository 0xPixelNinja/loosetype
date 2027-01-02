import { Trans, useTranslation } from "react-i18next";
import { direction } from "../i18n";
import { LetterBlock } from "../kit";

/* Apple's own words, as its question shows them. */
const APPLE = [
  "Read, Change, Delete, and Export All Your Data",
  "View Hidden and Recently Deleted Photos",
  "Browse As You on Websites",
  "Control Your Mac, Apps, and Settings",
  "Monitor Everything You Do",
];

export function AppleWarning() {
  const { t, i18n } = useTranslation("setup");
  const isTranslated = !i18n.language.startsWith("en");
  return (
    <section className="setup-apple" aria-labelledby="setup-apple-title">
      <h2 id="setup-apple-title">{t("apple_title")}</h2>
      <ul>
        {APPLE.map((line, index) => (
          <li key={line}>
            <span className="setup-apple-line" lang="en" dir="ltr">
              {line}
            </span>
            {isTranslated && <small>{t(`apple_${index + 1}`)}</small>}
          </li>
        ))}
      </ul>
      <p>
        <Trans t={t} i18nKey="apple_press" components={{ name: <bdi lang="en" dir="ltr" /> }} />
      </p>
      {isTranslated && <small>{t("apple_ours")}</small>}
    </section>
  );
}

/** Someone else's window, with your block dropping into its line. */
export function OtherWindow() {
  const { t, i18n } = useTranslation("setup");
  const isRtl = direction(i18n.language) === "rtl";
  const at = (x: number, width: number) => (isRtl ? 380 - x - width : x);
  return (
    <svg className="setup-window" viewBox="0 0 380 320" aria-hidden="true">
      <path className="setup-window-frame" d="M20 40h340v260H20zM20 76h340" />
      {[0, 1, 2].map((dot) => (
        <path
          key={dot}
          className="setup-window-dot"
          d={`M${at(38 + 18 * dot, 10)} 53h10v10h-10z`}
        />
      ))}
      {[
        [122, 210],
        [158, 276],
        [232, 70],
      ].map(([y = 0, width = 0]) => (
        <path key={y} className="setup-window-line" d={`M${at(52, width)} ${y}h${width}`} />
      ))}
      <path className="setup-window-slot" d={`M${at(136, 106)} 186h106v74h-106z`} />
      <g transform={`rotate(${isRtl ? 9 : -9} ${isRtl ? 170 : 210} 150)`}>
        <path className="setup-window-block" d={`M${at(156, 106)} 104h106v82h-106z`} />
        <text x={at(209, 0)} y="163" textAnchor="middle">
          {t("letter")}
        </text>
      </g>
    </svg>
  );
}

/** A block that broke: two halves of one piece, slipped apart. */
export function BrokenBlock() {
  const { t } = useTranslation("setup");
  return (
    <div className="setup-broken" aria-hidden="true">
      <span className="setup-half setup-half-top">
        <LetterBlock letter={t("letter")} />
      </span>
      <span className="setup-half setup-half-foot">
        <LetterBlock letter={t("letter")} />
      </span>
    </div>
  );
}
