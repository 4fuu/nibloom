import { Text, View, type JSX } from "nsh";
import { Input as BaseInput } from "nsh/base";
import { cn } from "./cn";
import { motion } from "./motion";

export type InputSize = "sm" | "md" | "lg";

export interface InputProps {
  value?: string;
  defaultValue?: string;
  onChange?: (event: { value: string }) => void;
  onSubmit?: () => void;
  placeholder?: string;
  disabled?: boolean;
  readonly?: boolean;
  multiline?: boolean;
  masked?: boolean;
  invalid?: boolean;
  size?: InputSize;
  accessibilityLabel?: string;
  leading?: JSX.Element;
  trailing?: JSX.Element;
  testID?: string;
  class?: string;
}

const heights: Record<InputSize, string> = {
  sm: "h-(--button-small) px-2",
  md: "h-(--button-height) px-2.5",
  lg: "h-8 px-3",
};

const textSizes: Record<InputSize, string> = {
  sm: "text-sm",
  md: "text-base",
  lg: "text-base",
};

/** A styled single-line or multiline input, wrapping nsh/base Input. */
export function Input(props: InputProps) {
  const multiline = () => props.multiline ?? false;
  return (
    <View
      class={cn(
        "flex-row items-center gap-2 rounded-(--radius-control) border border-transparent bg-muted text-foreground",
        multiline() ? "min-h-16 items-start py-2" : heights[props.size ?? "md"],
        props.invalid
          ? "border-destructive focus-within:bg-card focus-within:ring-2 focus-within:ring-destructive"
          : "focus-within:bg-card focus-within:ring-2 focus-within:ring-ring",
        props.disabled ? "opacity-50" : "hover:bg-secondary-hover",
        motion.fast,
        props.class,
      )}
    >
      <If when={props.leading}>{(slot) => slot()}</If>
      <BaseInput
        value={props.value}
        defaultValue={props.defaultValue}
        onChange={props.onChange}
        onSubmit={props.onSubmit}
        placeholder={props.placeholder}
        disabled={props.disabled}
        readonly={props.readonly}
        multiline={props.multiline}
        masked={props.masked}
        accessibilityLabel={props.accessibilityLabel}
        accessibilityState={{ invalid: props.invalid ?? false }}
        testID={props.testID}
        class={cn(
          "flex-1 bg-transparent text-foreground placeholder:text-muted-foreground selection:bg-selection",
          textSizes[props.size ?? "md"],
          multiline() ? "min-h-12 px-0 py-0" : "h-full px-0 py-0",
        )}
      />
      <If when={props.trailing}>{(slot) => slot()}</If>
    </View>
  );
}

export interface FieldProps {
  label: string;
  value: string;
  onChange: (value: string) => void;
  help?: string | null;
  error?: string | null;
  placeholder?: string;
  disabled?: boolean;
  multiline?: boolean;
  masked?: boolean;
  size?: InputSize;
  onSubmit?: () => void;
}

/** A labelled field with help or validation text, built on ui Input. */
export function Field(props: FieldProps) {
  const message = () => props.error ?? props.help ?? null;
  return (
    <View class="gap-1.5">
      <Text class="text-sm font-medium text-foreground">{props.label}</Text>
      <Input
        value={props.value}
        onChange={({ value }) => props.onChange(value)}
        onSubmit={props.onSubmit}
        placeholder={props.placeholder}
        disabled={props.disabled}
        multiline={props.multiline}
        masked={props.masked}
        invalid={!!props.error}
        size={props.size}
        accessibilityLabel={props.label}
      />
      <If when={message()}>
        <Text class={cn("text-sm", props.error ? "text-destructive" : "text-muted-foreground")}>{message()}</Text>
      </If>
    </View>
  );
}
