import type { JSX } from "nsh";
import { View } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { glassClass, glassStyle, type GlassKind } from "./glassMaterial";
import { cn } from "./cn";

export interface GlassProps {
  /** surface: floating panel; overlay: dense popup; interactive: reacts to the pointer. */
  variant?: GlassKind;
  class?: string;
  onPress?: () => void;
  disabled?: boolean;
  testID?: string;
  accessibilityLabel?: string;
  tooltip?: string;
  children?: JSX.Element;
}

/** The one glass surface: material, blur fallback, tint, hairline edge and shadow. */
export function Glass(props: GlassProps) {
  const variant = props.variant ?? "surface";
  const className = cn(glassClass(variant), props.disabled ? "opacity-50" : "", props.class);
  const style = glassStyle(variant);
  if (props.onPress || props.disabled) {
    return (
      <BaseButton
        onPress={props.onPress}
        disabled={props.disabled}
        accessibilityLabel={props.accessibilityLabel}
        testID={props.testID}
        class={cn(className, "focus-visible:ring-2 focus-visible:ring-ring")}
        style={style}
      >
        {props.children}
      </BaseButton>
    );
  }
  return (
    <View class={className} style={style} testID={props.testID}>
      {props.children}
    </View>
  );
}
