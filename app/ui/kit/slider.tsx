import "./slider.css";
import {
  Slider as AriaSlider,
  SliderFill,
  SliderThumb,
  SliderTrack,
} from "react-aria-components/Slider";

export type SliderProps = {
  label: string;
  value: number;
  max: number;
  step?: number;
  onChange: (value: number) => void;
  /** Read aloud instead of the bare number. */
  text?: string;
  isDisabled?: boolean;
};

/** A position on a line, such as the place in a recording. */
export function Slider({ label, max, text, step = 0.1, ...props }: SliderProps) {
  return (
    <AriaSlider {...props} className="k-slider" aria-label={label} maxValue={max} step={step}>
      <SliderTrack className="k-slider-track">
        <SliderFill className="k-slider-fill" />
        <SliderThumb className="k-slider-thumb" {...(text ? { "aria-valuetext": text } : {})} />
      </SliderTrack>
    </AriaSlider>
  );
}
