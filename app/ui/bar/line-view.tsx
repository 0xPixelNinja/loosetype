import type { CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { direction } from "../i18n";
import { letterOf } from "../kit/sort";
import type { Line, LineAction } from "./line";
import { BarMark, NextMark } from "./marks";
import { layers, nickPath } from "./nick";

const SMALL = 32 / 44;

function Say({ line }: { line: Line }) {
  if (line.small && line.mark === "working") return null;
  return (
    <span className="say" aria-hidden="true">
      <b>{line.title}</b>
      {line.more && <small>{line.more}</small>}
    </span>
  );
}

type Props = {
  line: Line;
  pasteKey: string;
  onAction: (action: LineAction) => void;
  onLanguage: (language: string) => void;
};

export function LineView({ line, pasteKey, onAction, onLanguage }: Props) {
  const { i18n } = useTranslation();
  const rtl = direction(i18n.language) === "rtl";
  const { button, mark, next, percent } = line;
  return (
    <div className={`line ${line.look}${line.small ? " small" : ""}`}>
      {layers.map((layer) => (
        <i
          key={layer}
          className={`layer ${layer}`}
          style={
            line.look === "white"
              ? undefined
              : { clipPath: nickPath(layer, line.small ? SMALL : 1, rtl) }
          }
        >
          {layer === "ink" && line.look === "green" && <i className="push" />}
        </i>
      ))}
      {mark && <BarMark kind={mark} letter={letterOf(line.language ?? i18n.language)} rtl={rtl} />}
      {next && (
        <button
          type="button"
          className="next"
          aria-label={next.text}
          title={next.text}
          onClick={() => onLanguage(next.language)}
        >
          <NextMark letter={letterOf(next.language)} />
        </button>
      )}
      {percent === undefined ? (
        <Say line={line} />
      ) : (
        <span className="fill" style={{ "--done": `${percent}%` } as CSSProperties}>
          <Say line={line} />
          <span className="filled" aria-hidden="true">
            <Say line={line} />
          </span>
        </span>
      )}
      {line.showsPasteKey && (
        <span className="paste" aria-hidden="true">
          <bdi dir="ltr">{pasteKey}</bdi>
        </span>
      )}
      {button && (
        <button type="button" className="do" onClick={() => onAction(button.action)}>
          {button.text}
        </button>
      )}
    </div>
  );
}
