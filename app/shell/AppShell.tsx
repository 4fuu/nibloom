import {
  Animated,
  appInfo,
  createAnimatedValue,
  Easing,
  effect,
  keymap,
  platform,
  reduceMotion,
  signal,
  Text,
  View,
} from "nsh";
import { t } from "nsh/i18n";
import {
  BottomPanel,
  Button,
  CommandPalette,
  EmptyState,
  Icon,
  IconButton,
  Sidebar,
  StatusBar,
  TabStrip,
  installScrollbarTheme,
} from "../ui";
import { durations } from "../ui/motion";
import { commands } from "./commands";
import { panels } from "./panels";
import { resolveText } from "./types";
import { bottomOpen, paletteOpen, sidebarOpen, viewMode } from "./state";
import { ReviewView } from "./ReviewView";

function resolveTitle(title: string | (() => string)): string {
  return typeof title === "function" ? title() : title;
}

export function AppShell() {
  installScrollbarTheme();

  const sidebarShown = signal(sidebarOpen());
  const sidebarOpacity = createAnimatedValue(sidebarOpen() ? 1 : 0);
  const sidebarTranslateX = createAnimatedValue(sidebarOpen() ? 0 : -12);
  let sidebarAnimation: ReturnType<typeof Animated.parallel> | undefined;
  effect(() => {
    const open = sidebarOpen();
    const reduced = reduceMotion();
    sidebarAnimation?.stop();
    if (open) {
      sidebarShown.set(true);
      if (reduced) {
        sidebarOpacity.set(1);
        sidebarTranslateX.set(0);
        return;
      }
      sidebarAnimation = Animated.parallel([
        Animated.timing(sidebarOpacity, {
          toValue: 1,
          duration: durations.panel,
          easing: Easing.out(Easing.cubic),
        }),
        Animated.timing(sidebarTranslateX, {
          toValue: 0,
          duration: durations.panel,
          easing: Easing.out(Easing.cubic),
        }),
      ]);
      sidebarAnimation.start();
    } else if (reduced) {
      sidebarOpacity.set(0);
      sidebarTranslateX.set(-12);
      sidebarShown.set(false);
    } else {
      sidebarAnimation = Animated.parallel([
        Animated.timing(sidebarOpacity, {
          toValue: 0,
          duration: durations.panel,
          easing: Easing.in(Easing.cubic),
        }),
        Animated.timing(sidebarTranslateX, {
          toValue: -12,
          duration: durations.panel,
          easing: Easing.in(Easing.cubic),
        }),
      ]);
      sidebarAnimation.start(({ finished }) => {
        if (finished && !sidebarOpen()) sidebarShown.set(false);
      });
    }
  });

  const bottomStart = bottomOpen() && panels.list("bottom").length > 0;
  const bottomShown = signal(bottomStart);
  const bottomOpacity = createAnimatedValue(bottomStart ? 1 : 0);
  const bottomTranslateY = createAnimatedValue(bottomStart ? 0 : 12);
  let bottomAnimation: ReturnType<typeof Animated.parallel> | undefined;
  effect(() => {
    const open = bottomOpen() && panels.list("bottom").length > 0;
    const reduced = reduceMotion();
    bottomAnimation?.stop();
    if (open) {
      bottomShown.set(true);
      if (reduced) {
        bottomOpacity.set(1);
        bottomTranslateY.set(0);
        return;
      }
      bottomAnimation = Animated.parallel([
        Animated.timing(bottomOpacity, {
          toValue: 1,
          duration: durations.panel,
          easing: Easing.out(Easing.cubic),
        }),
        Animated.timing(bottomTranslateY, {
          toValue: 0,
          duration: durations.panel,
          easing: Easing.out(Easing.cubic),
        }),
      ]);
      bottomAnimation.start();
    } else if (reduced) {
      bottomOpacity.set(0);
      bottomTranslateY.set(12);
      bottomShown.set(false);
    } else {
      bottomAnimation = Animated.parallel([
        Animated.timing(bottomOpacity, {
          toValue: 0,
          duration: durations.panel,
          easing: Easing.in(Easing.cubic),
        }),
        Animated.timing(bottomTranslateY, {
          toValue: 12,
          duration: durations.panel,
          easing: Easing.in(Easing.cubic),
        }),
      ]);
      bottomAnimation.start(({ finished }) => {
        if (finished && !(bottomOpen() && panels.list("bottom").length > 0)) bottomShown.set(false);
      });
    }
  });

  effect(() => {
    // Bind command shortcuts in reverse so higher-priority commands bind last
    // (the newest binding of a keystroke wins) and disappear with the module.
    const list = commands.list();
    const stops: (() => void)[] = [];
    for (const command of [...list].reverse()) {
      for (const key of command.keys) {
        stops.push(
          keymap.bind(key, () => {
            if (commands.canRun(command.id)) {
              void commands.run(command.id).catch((error) => console.error("winc: command failed", error));
            }
          }),
        );
      }
    }
    return () => stops.forEach((stop) => stop());
  });

  const tabs = () => [
    {
      id: "welcome",
      title: () => t("shell.editor.welcomeTab"),
      icon: "file-text" as const,
    },
    ...(viewMode() === "review"
      ? [{ id: "review", title: () => t("review.title"), icon: "sliders" as const }]
      : []),
  ];

  const paletteItems = () =>
    commands.list().map((command) => ({
      id: command.id,
      label: command.title,
      shortcut: command.keys[0],
      keywords: command.keys,
    }));

  const switchSidebarPanel = (id: string) => {
    panels.setActive("sidebar", id);
    panels.setFocusedPlacement("sidebar");
    commands.setFocus("panel");
  };

  const activeSidebarId = () => panels.activeId("sidebar");
  const activeBottomId = () => panels.activeId("bottom");

  return (
    <View class="flex-1 overflow-hidden bg-background text-foreground" testID="shell-root">
      <View
        class={`h-10 flex-row items-center gap-2 border-b border-border bg-background ${platform.os === "macos" ? "pl-20 pr-3" : platform.os === "windows" ? "pl-3 pr-36" : "pl-3 pr-28"}`}
        desktop={{ windowDrag: true }}
      >
        <Icon name="app-window" size={16} class="text-muted-foreground" />
        <Text class="text-base font-medium text-foreground">{appInfo().name ?? ""}</Text>
        <View class="flex-1" />
        <IconButton
          icon="command"
          variant="ghost"
          size="sm"
          accessibilityLabel={t("shell.commands.openPalette")}
          tooltip={t("shell.commands.openPalette")}
          onPress={() => paletteOpen.set(true)}
          testID="open-command-palette"
          desktop={{ windowDrag: false }}
        />
      </View>

      <View class="flex-1 relative overflow-hidden bg-background">
        {viewMode() === "review" ? (
          <ReviewView />
        ) : (
          <View class="absolute inset-0 bg-background">
            <View class="flex-1 flex-col items-center justify-center gap-3 pl-[276px] pr-4 pt-14 pb-56">
              <EmptyState
                icon="app-window"
                title={t("shell.editor.welcomeTitle")}
                description={t("shell.editor.welcomeBody")}
                action={
                  <View class="flex-row items-center gap-2 rounded-(--radius-pill) border border-border bg-muted px-3 py-1">
                    <Icon name="command" size={16} class="text-muted-foreground" />
                    <Text class="text-xs text-muted-foreground">
                      {t("shell.commands.openPalette")}
                    </Text>
                  </View>
                }
              />
            </View>
          </View>
        )}

        <If when={sidebarShown()}>
          <View
            class="absolute left-3 top-3 bottom-3 z-10 w-64"
            style={{ opacity: sidebarOpacity, translate: [sidebarTranslateX, 0] }}
            onFocusIn={() => {
              panels.setFocusedPlacement("sidebar");
              commands.setFocus("panel");
            }}
          >
            <Sidebar
              testID="shell-sidebar"
              class="h-full w-full"
              header={
                <View class="flex-1 flex-row items-center gap-1">
                  <Icon name="panel-right-open" size={16} class="text-muted-foreground" />
                  <Each of={panels.list("sidebar")} key={(panel) => panel.id}>
                    {(panel) => (
                      <Button
                        variant={activeSidebarId() === panel().id ? "secondary" : "ghost"}
                        size="sm"
                        onPress={() => switchSidebarPanel(panel().id)}
                      >
                        <Text class="text-xs">{resolveText(panel().title)}</Text>
                      </Button>
                    )}
                  </Each>
                </View>
              }
            >
              <Each of={panels.list("sidebar")} key={(panel) => panel.id}>
                {(panel) => (
                  <View classList={{ hidden: activeSidebarId() !== panel().id }} class="flex-col">
                    {panel().content()}
                  </View>
                )}
              </Each>
              <If when={panels.list("sidebar").length === 0}>
                <EmptyState icon="sidebar" title={t("shell.sidebar.panels")} />
              </If>
            </Sidebar>
          </View>
        </If>

        <TabStrip
          testID="shell-tabs"
          class="absolute top-3 left-[276px] right-3 z-20"
          tabs={tabs()}
          activeId={viewMode() === "review" ? "review" : "welcome"}
          onSelect={({ id }) => viewMode.set(id === "review" ? "review" : "editor")}
          accessibilityLabel={t("shell.tabs.label")}
          trailing={
            <IconButton
              icon="command"
              variant="ghost"
              size="sm"
              accessibilityLabel={t("shell.commands.openPalette")}
              tooltip={t("shell.commands.openPalette")}
              onPress={() => paletteOpen.set(true)}
              testID="open-command-palette-tab"
            />
          }
        />

        <If when={bottomShown()}>
          <View
            class="absolute left-[276px] right-3 bottom-[48px] h-40 z-10"
            style={{ opacity: bottomOpacity, translate: [0, bottomTranslateY] }}
            onFocusIn={() => {
              panels.setFocusedPlacement("bottom");
              commands.setFocus("panel");
            }}
          >
            <BottomPanel
              class="h-full"
              title={resolveText(panels.active("bottom")?.title ?? "")}
              onClose={() => bottomOpen.set(false)}
            >
              <Each of={panels.list("bottom")} key={(panel) => panel.id}>
                {(panel) => (
                  <View classList={{ hidden: activeBottomId() !== panel().id }} class="flex-1 flex-col">
                    {panel().content()}
                  </View>
                )}
              </Each>
            </BottomPanel>
          </View>
        </If>

        <StatusBar
          testID="shell-status"
          class="absolute bottom-3 left-[276px] right-3 z-10"
          left={
            <View class="flex-row items-center gap-1.5">
              <Icon name="git-branch" size={16} class="text-muted-foreground" />
              <Text class="text-xs text-muted-foreground">{t("shell.status.branch")}</Text>
            </View>
          }
          right={
            <View class="flex-row items-center gap-3">
              <Text class="text-xs text-muted-foreground">{t("shell.status.position")}</Text>
              <Text class="text-xs text-muted-foreground">{t("shell.status.encoding")}</Text>
              <Text class="text-xs text-muted-foreground">{t("shell.status.ready")}</Text>
            </View>
          }
        />
      </View>

      <CommandPalette
        open={paletteOpen()}
        onOpenChange={({ open }) => paletteOpen.set(open)}
        items={paletteItems()}
        onSelect={({ id }) => {
          paletteOpen.set(false);
          void commands.run(id).catch((error) => console.error("winc: command failed", error));
        }}
      />
    </View>
  );
}
