import "./spot-picker.css";
import { Radio, RadioGroup } from "react-aria-components/RadioGroup";
import { useTranslation } from "react-i18next";
import type { BarSpot } from "../generated/bindings";

const SPOTS = ["top_left", "top_right", "bottom_left", "bottom_center", "bottom_right"] as const;

export type SpotPickerProps = { value: BarSpot; onChange: (value: BarSpot) => void };

/** A small screen with the five places where the bar can sit. */
export function SpotPicker({ value, onChange }: SpotPickerProps) {
  const { t } = useTranslation("kit");
  return (
    <RadioGroup
      className="k-spots"
      aria-label={t("bar_spot")}
      value={value}
      onChange={(chosen) => {
        const spot = SPOTS.find((s) => s === chosen);
        if (spot) onChange(spot);
      }}
    >
      {SPOTS.map((spot) => (
        <Radio key={spot} value={spot} className="k-spot" data-spot={spot} aria-label={t(spot)}>
          <i />
        </Radio>
      ))}
    </RadioGroup>
  );
}
