import {
  Animated,
  cleanup,
  createAnimatedValue,
  Easing,
  effect,
  reduceMotion,
  Scroll,
  signal,
  Text,
  View,
  type ScrollRef,
} from "nsh";
import { t } from "nsh/i18n";
import {
  Badge,
  Button,
  Checkbox,
  Dialog,
  EmptyState,
  Field,
  Glass,
  Icon,
  IconButton,
  Input,
  Kbd,
  Menu,
  MenuItem,
  MenuSeparator,
  Panel,
  Popover,
  Progress,
  Scrollbar,
  Select,
  Split,
  SplitPane,
  Submenu,
  SubmenuRow,
  Switch,
} from "../ui";
import { cn } from "../ui/cn";
import { ContextMenu } from "../ui/ContextMenu";
import { language, type LanguageMode } from "./language";
import { modules } from "./modules";
import { paletteOpen, viewMode } from "./state";
import { resolveText } from "./types";
import { THEME_CHOICES, theme, type ThemeMode } from "./theme";

const MOVE_PERIOD = 16 * 48;
const MOVING_ROWS = Array.from({ length: 40 }, (_, i) => i);
const STRIP_ROWS = Array.from({ length: 40 }, (_, i) => i);
const LIST_ROWS = Array.from({ length: 18 }, (_, i) => i);
const BANDS = [
  "bg-primary/15",
  "bg-success/15",
  "bg-warning/15",
  "bg-destructive/10",
  "bg-info/15",
  "bg-accent/40",
];
const BAR_WIDTHS = ["w-1/3", "w-1/2", "w-2/3", "w-3/4", "w-2/5"];

function movingLabel(index: number): string {
  return t("review.data.item", { n: String((index % 16) + 1) });
}

export function ReviewView() {
  const offset = createAnimatedValue(0);
  const name = signal("");
  const invalidName = signal("");
  const dialogName = signal("");
  const dialogOpen = signal(false);
  const switchOn = signal(true);
  const checkboxOn = signal(true);
  let listScroll: ScrollRef | undefined;

  effect(() => {
    const reduced = reduceMotion();
    offset.set(0);
    if (reduced) return;
    const animation = Animated.loop(
      Animated.timing(offset, { toValue: -MOVE_PERIOD, duration: 18000, easing: Easing.linear }),
      { resetBeforeIteration: true },
    );
    animation.start();
    cleanup(() => animation.stop());
  });

  const themeItems = () => THEME_CHOICES.map((choice) => ({ value: choice.value, title: t(choice.labelKey) }));
  const languageItems = () => [
    { value: "system", title: t("shell.settings.language.system") },
    { value: "en", title: t("shell.settings.language.en") },
    { value: "zh-CN", title: t("shell.settings.language.zhCN") },
    { value: "zh-TW", title: t("shell.settings.language.zhTW") },
  ];

  return (
    <View class="absolute inset-0 overflow-hidden bg-card">
      <View class="absolute inset-0 overflow-hidden">
        <View style={{ translate: [0, offset] }} class="flex-col">
          <Each of={MOVING_ROWS} key={(index) => index}>
            {(index) => (
              <View
                class={cn(
                  "h-12 flex-row items-center gap-3 px-4",
                  BANDS[index() % BANDS.length],
                )}
              >
                <View class={cn("h-2 rounded-(--radius-pill) bg-foreground/25", BAR_WIDTHS[index() % BAR_WIDTHS.length])} />
                <Text class="text-sm text-foreground/70">{movingLabel(index())}</Text>
                <View class="flex-1" />
                <Text class="text-sm text-muted-foreground">{t("review.surface.editorBody")}</Text>
              </View>
            )}
          </Each>
        </View>
      </View>

      <Scroll class="absolute inset-0" testID="review-scroll" scrollbar={true} contentClass="p-3 gap-3 flex-col">
        <Panel>
          <View class="flex-row items-center gap-4">
            <View class="flex-1 gap-1">
              <Text class="text-xl font-semibold text-foreground">{t("review.title")}</Text>
              <Text class="text-sm text-muted-foreground">{t("review.subtitle")}</Text>
            </View>
            <Button variant="ghost" size="md" icon="arrow-left" onPress={() => viewMode.set("editor")}>
              <Text class="text-foreground">{t("review.back")}</Text>
            </Button>
          </View>
        </Panel>

        <View class="flex-row items-start gap-3">
          <View class="flex-1 flex-col gap-3">
            <Panel header={<Text class="text-base font-medium text-foreground">{t("review.sections.buttons")}</Text>}>
              <View class="gap-2">
                <View class="flex-row flex-wrap items-center gap-(--button-gap)">
                  <Button variant="primary" onPress={() => {}}>
                    <Text>{t("review.buttons.primary")}</Text>
                  </Button>
                  <Button variant="secondary" onPress={() => {}}>
                    <Text>{t("review.buttons.secondary")}</Text>
                  </Button>
                  <Button variant="ghost" onPress={() => {}}>
                    <Text>{t("review.buttons.ghost")}</Text>
                  </Button>
                  <Button variant="danger" onPress={() => {}}>
                    <Text>{t("review.buttons.danger")}</Text>
                  </Button>
                </View>
                <View class="flex-row flex-wrap items-center gap-(--button-gap)">
                  <Button variant="secondary" disabled>
                    <Text>{t("review.buttons.disabled")}</Text>
                  </Button>
                  <Button variant="secondary" selected onPress={() => {}}>
                    <Text>{t("review.buttons.selected")}</Text>
                  </Button>
                  <Button variant="primary" busy onPress={() => {}}>
                    <Text>{t("review.buttons.busy")}</Text>
                  </Button>
                  <Button variant="primary" icon="plus" onPress={() => {}}>
                    <Text>{t("review.buttons.withIcon")}</Text>
                  </Button>
                </View>
                <View class="flex-row flex-wrap items-center gap-(--button-gap)">
                  <Button variant="secondary" size="sm" onPress={() => {}}>
                    <Text>{t("review.buttons.small")}</Text>
                  </Button>
                  <Button variant="secondary" size="md" onPress={() => {}}>
                    <Text>{t("review.buttons.medium")}</Text>
                  </Button>
                  <Button variant="secondary" size="lg" onPress={() => {}}>
                    <Text>{t("review.buttons.large")}</Text>
                  </Button>
                </View>
                <View class="flex-row flex-wrap items-center gap-(--button-gap)">
                  <IconButton icon="plus" variant="primary" size="sm" accessibilityLabel={t("review.buttons.iconButton")} />
                  <IconButton icon="search" variant="secondary" size="sm" accessibilityLabel={t("review.buttons.iconButton")} />
                  <IconButton icon="settings" variant="ghost" size="md" accessibilityLabel={t("review.buttons.iconButton")} />
                  <IconButton icon="trash" variant="danger" size="md" accessibilityLabel={t("review.buttons.iconButton")} />
                  <IconButton
                    icon="info"
                    variant="ghost"
                    size="md"
                    accessibilityLabel={t("review.buttons.tooltip")}
                    tooltip={t("review.buttons.tooltip")}
                  />
                  <Button
                    variant="secondary"
                    size="sm"
                    tooltip={t("review.buttons.tooltip")}
                    onPress={() => {}}
                  >
                    <Text>{t("review.buttons.tooltip")}</Text>
                  </Button>
                </View>
              </View>
            </Panel>

            <Panel header={<Text class="text-base font-medium text-foreground">{t("review.sections.controls")}</Text>}>
              <View class="gap-2.5">
                <Field
                  label={t("review.controls.fieldLabel")}
                  value={name()}
                  onChange={name.set}
                  placeholder={t("review.controls.fieldPlaceholder")}
                  help={t("review.controls.fieldHelp")}
                />
                <Field
                  label={t("review.controls.fieldErrorTitle")}
                  value={invalidName()}
                  onChange={invalidName.set}
                  placeholder={t("review.controls.fieldPlaceholder")}
                  error={t("review.controls.fieldError")}
                />
                <Input
                  value={name()}
                  onChange={({ value }) => name.set(value)}
                  placeholder={t("review.controls.fieldPlaceholder")}
                  accessibilityLabel={t("review.controls.fieldLabel")}
                  leading={<Icon name="search" size={16} class="text-muted-foreground" />}
                  trailing={<Kbd>{t("review.controls.kbdLabel")}</Kbd>}
                />
                <Input
                  value=""
                  disabled
                  placeholder={t("review.controls.fieldPlaceholder")}
                  accessibilityLabel={t("review.controls.fieldLabel")}
                />
                <View class="flex-row flex-wrap items-start gap-3">
                  <View class="flex-1 gap-1">
                    <Text class="text-sm font-medium text-foreground">{t("review.controls.selectLabel")}</Text>
                    <Select
                      items={themeItems()}
                      value={theme.mode()}
                      onChange={({ value }) => {
                        if (THEME_CHOICES.some((choice) => choice.value === value)) {
                          theme.setMode(value as ThemeMode);
                        }
                      }}
                      placeholder={t("review.controls.selectPlaceholder")}
                      accessibilityLabel={t("review.controls.selectLabel")}
                    />
                  </View>
                  <View class="flex-1 gap-1">
                    <Text class="text-sm font-medium text-foreground">
                      {t("shell.settings.language.language")}
                    </Text>
                    <Select
                      items={languageItems()}
                      value={language.mode()}
                      onChange={({ value }) => {
                        if (value === "system" || value === "en" || value === "zh-CN" || value === "zh-TW") {
                          language.setMode(value as LanguageMode);
                        }
                      }}
                      accessibilityLabel={t("shell.settings.language.language")}
                    />
                  </View>
                </View>
                <View class="flex-row flex-wrap items-center gap-4">
                  <Switch
                    checked={switchOn()}
                    onChange={({ checked }) => switchOn.set(checked)}
                    label={t("review.controls.switchLabel")}
                  />
                  <Switch checked disabled label={t("review.controls.switchLabel")} />
                  <Switch checked size="sm" label={t("review.controls.switchLabel")} />
                </View>
                <View class="flex-row flex-wrap items-center gap-4">
                  <Checkbox
                    checked={checkboxOn()}
                    onChange={({ checked }) => checkboxOn.set(checked)}
                    label={t("review.controls.checkboxLabel")}
                  />
                  <Checkbox checked={false} indeterminate label={t("review.controls.checkboxMixedLabel")} />
                  <Checkbox checked disabled label={t("review.controls.checkboxLabel")} />
                </View>
                <View class="flex-row flex-wrap items-center gap-2">
                  <Badge variant="neutral" label={t("review.controls.badgeNeutral")} />
                  <Badge variant="primary" label={t("review.controls.badgePrimary")} />
                  <Badge variant="success" label={t("review.controls.badgeSuccess")} />
                  <Badge variant="warning" label={t("review.controls.badgeWarning")} />
                  <Badge variant="danger" label={t("review.controls.badgeDanger")} />
                  <Kbd>{t("review.controls.kbdLabel")}</Kbd>
                </View>
              </View>
            </Panel>

            <Panel header={<Text class="text-base font-medium text-foreground">{t("review.sections.overlays")}</Text>}>
              <View class="gap-2.5">
                <View class="flex-row flex-wrap items-center gap-(--button-gap)">
                  <Menu
                    trigger={
                      <Button variant="secondary" icon="menu">
                        <Text>{t("review.overlays.menu")}</Text>
                      </Button>
                    }
                  >
                    <MenuItem label={t("review.overlays.menuNew")} shortcut="mod+n" onSelect={() => {}} />
                    <MenuItem label={t("review.overlays.menuSave")} shortcut="mod+s" onSelect={() => {}} />
                    <MenuSeparator />
                    <Submenu
                      trigger={<SubmenuRow label={t("review.overlays.menuShare")} />}
                      back={
                        <View class="h-6 flex-row items-center gap-2 px-2">
                          <Icon name="chevron-left" size={16} class="text-muted-foreground" />
                          <Text class="text-base text-popover-foreground">{t("ui.back")}</Text>
                        </View>
                      }
                    >
                      <MenuItem label={t("review.overlays.menuCopyPath")} onSelect={() => {}} />
                    </Submenu>
                  </Menu>

                  <ContextMenu
                    trigger={
                      <Button variant="secondary" icon="more-horizontal">
                        <Text>{t("review.overlays.contextMenuHint")}</Text>
                      </Button>
                    }
                  >
                    <MenuItem label={t("review.overlays.menuCopyPath")} onSelect={() => {}} />
                    <MenuSeparator />
                    <MenuItem label={t("review.overlays.menuSave")} onSelect={() => {}} />
                  </ContextMenu>

                  <Popover
                    trigger={
                      <Button variant="secondary" icon="info">
                        <Text>{t("review.overlays.popover")}</Text>
                      </Button>
                    }
                  >
                    <View class="w-64 gap-1">
                      <Text class="text-base font-medium text-popover-foreground">
                        {t("review.popover.title")}
                      </Text>
                      <Text class="text-sm text-muted-foreground">{t("review.popover.body")}</Text>
                    </View>
                  </Popover>

                  <Button variant="secondary" icon="settings" onPress={() => dialogOpen.set(true)}>
                    <Text>{t("review.overlays.dialog")}</Text>
                  </Button>
                  <Button variant="secondary" icon="command" onPress={() => paletteOpen.set(true)}>
                    <Text>{t("review.overlays.palette")}</Text>
                  </Button>
                </View>
                <View class="flex-row items-center gap-1.5">
                  <Icon name="info" size={16} class="text-muted-foreground" />
                  <Text class="text-sm text-muted-foreground">{t("review.hints.interaction")}</Text>
                </View>
              </View>
            </Panel>
          </View>

          <View class="flex-1 flex-col gap-3">
            <Panel header={<Text class="text-base font-medium text-foreground">{t("review.sections.surfaces")}</Text>}>
              <View class="gap-3">
                <View class="flex-row items-center gap-2">
                  <Icon name="sparkles" size={16} class="text-primary" />
                  <Text class="text-base font-medium text-foreground">{t("review.surface.glassCardTitle")}</Text>
                </View>
                <Text class="text-sm text-muted-foreground">{t("review.surface.glassCardBody")}</Text>
                <View class="relative h-40 overflow-hidden rounded-(--radius-control) border border-border bg-card">
                  <View style={{ translate: [0, offset] }} class="flex-col">
                    <Each of={STRIP_ROWS} key={(index) => index}>
                      {(index) => (
                        <View
                          class={cn(
                            "h-6 flex-row items-center gap-3 px-3",
                            BANDS[index() % BANDS.length],
                          )}
                        >
                          <View class={cn("h-1.5 rounded-(--radius-pill) bg-foreground/25", BAR_WIDTHS[index() % BAR_WIDTHS.length])} />
                          <Text class="text-sm text-foreground/70">{movingLabel(index())}</Text>
                          <View class="flex-1" />
                        </View>
                      )}
                    </Each>
                  </View>
                  <Glass
                    variant="overlay"
                    corner="bar"
                    class="absolute right-2 top-2 h-(--findbar-height) flex-row items-center gap-2 px-2.5"
                  >
                    <Icon name="search" size={16} class="text-muted-foreground" />
                    <Text class="text-sm text-foreground">{t("review.surface.findBar")}</Text>
                    <Kbd>{t("shell.palette.keyEscape")}</Kbd>
                  </Glass>
                  <Glass
                    variant="surface"
                    corner="panel"
                    class="absolute right-2 bottom-2 flex-row items-center gap-1.5 px-2.5 py-1.5"
                  >
                    <Icon name="sparkles" size={16} class="text-primary" />
                    <Text class="text-sm font-medium text-foreground">{t("review.surface.glassCardTitle")}</Text>
                  </Glass>
                  <Glass
                    variant="interactive"
                    corner="control"
                    class="absolute left-2 bottom-2 h-(--button-height) flex-row items-center gap-1.5 px-2.5"
                    accessibilityLabel={t("review.surface.glassButton")}
                    onPress={() => {}}
                  >
                    <Icon name="sparkles" size={16} class="text-foreground" />
                    <Text class="text-base text-foreground">{t("review.surface.glassButton")}</Text>
                  </Glass>
                </View>
              </View>
            </Panel>

            <Panel header={<Text class="text-base font-medium text-foreground">{t("review.sections.data")}</Text>}>
              <View class="gap-3">
                <View class="gap-1.5">
                  <Text class="text-sm text-foreground">{t("review.data.progressLabel")}</Text>
                  <Progress value={64} accessibilityLabel={t("review.data.progress")} />
                  <Progress indeterminate accessibilityLabel={t("review.data.progress")} />
                </View>
                <View class="gap-1">
                  <Text class="text-sm font-medium text-foreground">{t("review.data.scrollbar")}</Text>
                  <View class="relative h-28 overflow-hidden rounded-(--radius-control) border border-border bg-muted">
                    <Scroll
                      ref={listScroll}
                      class="flex-1"
                      scrollbar={false}
                      contentClass="p-1 gap-0.5 flex-col"
                      accessibilityLabel={t("review.data.scrollbar")}
                    >
                      <Each of={LIST_ROWS} key={(index) => index}>
                        {(index) => (
                          <View class="h-(--tree-row) flex-row items-center rounded-(--radius-control) px-2">
                            <Text class="text-base text-foreground">{t("review.data.item", { n: String(index() + 1) })}</Text>
                          </View>
                        )}
                      </Each>
                    </Scroll>
                    <Scrollbar
                      scroll={listScroll!}
                      mode="always"
                      accessibilityLabel={t("review.data.scrollbar")}
                    />
                  </View>
                </View>
                <View class="gap-1">
                  <Text class="text-sm font-medium text-foreground">{t("review.sections.data")}</Text>
                  <View class="h-32 overflow-hidden rounded-(--radius-control) border border-border bg-muted">
                    <Split axis="horizontal">
                      <SplitPane size={150} minSize={90}>
                        <View class="flex-1 p-3">
                          <Text class="text-base text-foreground">{t("review.data.splitLeft")}</Text>
                        </View>
                      </SplitPane>
                      <SplitPane>
                        <View class="flex-1 p-3">
                          <Text class="text-base text-foreground">{t("review.data.splitRight")}</Text>
                        </View>
                      </SplitPane>
                    </Split>
                  </View>
                </View>
              </View>
            </Panel>

            <Panel header={<Text class="text-base font-medium text-foreground">{t("shell.settings.modules.title")}</Text>}>
              <View class="gap-3">
                <Each of={modules.list()} key={(module) => module.id}>
                  {(module) => (
                    <Switch
                      checked={module().enabled}
                      onChange={({ checked }) => modules.setEnabled(module().id, checked)}
                      label={resolveText(module().title)}
                    />
                  )}
                </Each>
              </View>
            </Panel>

            <Panel variant="muted" padding="none" class="min-h-40">
              <EmptyState
                icon="folder"
                title={t("review.data.emptyTitle")}
                description={t("review.data.emptyBody")}
                action={
                  <Button variant="secondary" size="sm" icon="folder-open" onPress={() => {}}>
                    <Text>{t("review.data.emptyAction")}</Text>
                  </Button>
                }
              />
            </Panel>
          </View>
        </View>
      </Scroll>

      <Dialog
        open={dialogOpen()}
        onOpenChange={({ open }) => dialogOpen.set(open)}
        title={t("review.dialog.title")}
        description={t("review.dialog.description")}
        footer={
          <View class="flex-row justify-end gap-(--button-gap)">
            <Button variant="secondary" onPress={() => dialogOpen.set(false)}>
              <Text>{t("review.dialog.cancel")}</Text>
            </Button>
            <Button variant="primary" onPress={() => dialogOpen.set(false)}>
              <Text>{t("review.dialog.save")}</Text>
            </Button>
          </View>
        }
      >
        <Field
          label={t("review.dialog.nameLabel")}
          value={dialogName()}
          onChange={dialogName.set}
          placeholder={t("review.dialog.namePlaceholder")}
        />
      </Dialog>
    </View>
  );
}
