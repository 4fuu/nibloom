import { Image } from "nsh";
import { icons, type IconName } from "../../assets/icons/index";
import { cn } from "./cn";

export type { IconName };

export interface IconProps {
  /** Kubai line icon name from assets/icons/index.ts. */
  name: IconName;
  /** 16 points inside 28/32 controls, 20 inside 36 controls. */
  size?: 16 | 20;
  /** Accessible name when the icon carries meaning of its own. */
  label?: string;
  class?: string;
}

const sizeClass = {
  16: "size-4",
  20: "size-5",
} as const;

/** A Kubai line icon tinted to the current text color of its place. */
export function Icon(props: IconProps) {
  return (
    <Image
      src={icons[props.name]}
      class={cn("shrink-0 tint-current", sizeClass[props.size ?? 16], props.class)}
      style={{ width: props.size ?? 16, height: props.size ?? 16 }}
      accessibilityLabel={props.label ?? undefined}
      accessibilityElementsHidden={!props.label}
    />
  );
}
