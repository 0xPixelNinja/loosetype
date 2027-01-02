import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useApi } from "../api";
import { useFormat } from "../i18n";
import { IconButton, Slider } from "../kit";

/** Play, and once it plays, where it is. */
export function Player({ id, seconds }: { id: string; seconds: number }) {
  const { t } = useTranslation("history");
  const api = useApi();
  const format = useFormat();
  const audio = useRef<HTMLAudioElement>(null);
  const [at, setAt] = useState(0);
  const [isPlaying, setPlaying] = useState(false);
  const [hasPlayed, setPlayed] = useState(false);
  const [isMissing, setMissing] = useState(false);

  if (isMissing) {
    return (
      <span className="history-quiet" role="alert">
        {t("no_recording")}
      </span>
    );
  }
  const toggle = () => {
    const player = audio.current;
    if (!player) return;
    if (isPlaying) player.pause();
    else {
      player.play().catch((error: unknown) => {
        /* A pause right after a press is not a fault. */
        if (!(error instanceof DOMException && error.name === "AbortError")) setMissing(true);
      });
    }
  };
  const time = `${format.length(at)} / ${format.length(seconds)}`;
  return (
    <>
      {/* biome-ignore lint/a11y/useMediaCaption: the text of the recording is on the page */}
      <audio
        ref={audio}
        src={api.recordingUrl(id)}
        preload="none"
        onPlay={() => {
          setPlaying(true);
          setPlayed(true);
        }}
        onPause={() => setPlaying(false)}
        onEnded={() => {
          setPlaying(false);
          setAt(0);
        }}
        onTimeUpdate={(event) => setAt(event.currentTarget.currentTime)}
        onError={() => setMissing(true)}
      />
      <div className="history-play">
        <IconButton
          icon={isPlaying ? "pause" : "play"}
          label={isPlaying ? t("pause") : t("play")}
          onPress={toggle}
        />
      </div>
      {hasPlayed && (
        <div className="history-seek">
          <Slider
            label={t("position")}
            value={Math.min(at, seconds)}
            max={seconds}
            text={time}
            onChange={(value) => {
              setAt(value);
              if (audio.current) audio.current.currentTime = value;
            }}
          />
          <span dir="ltr">{time}</span>
        </div>
      )}
    </>
  );
}
