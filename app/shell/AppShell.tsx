import {
  Animated,
  appInfo,
  createAnimatedValue,
  Easing,
  effect,
  keymap,
  LayoutAnimation,
  platform,
  reduceMotion,
  signal,
  Text,
  View,
} from "nsh";
import { t } from "nsh/i18n";
import {
  BottomPanel,
  CommandPalette,
  EmptyState,
  Icon,
  IconButton,
  Sidebar,
  Split,
  SplitPane,
  StatusBar,
  TabStrip,
  WindowControls,
  installScrollbarTheme,
} from "../ui";
import { durations } from "../ui/motion";
import { commands } from "./commands";
import { panels } from "./panels";
import { resolveText } from "./types";
import { bottomOpen, paletteOpen, sidebarOpen, viewMode } from "./state";
import { ReviewView } from "./ReviewView";

const SIDEBAR_DEFAULT_WIDTH = 300;
const SIDEBAR_MIN_WIDTH = 170;
const SIDEBAR_GAP_HALF = 3;
const BOTTOM_DEFAULT_HEIGHT = 200;
const BOTTOM_MIN_HEIGHT = 80;

function topBarInsets(): { left: number; right: number } {
  return { left: platform.os === "macos" ? 84 : 8, right: 8 };
}

function layoutAnimation() {
  return {
    duration: durations.panel,
    create: { type: "easeOut" as const, property: "opacity" as const, duration: durations.panel },
    update: { type: "easeInEaseOut" as const, duration: durations.panel },
    delete: { type: "easeIn" as const, property: "opacity" as const, duration: durations.panel },
  };
}

function initialsOf(name: string): string {
  const letters = name.replace(/[^A-Za-z0-9]/g, "");
  return (letters.slice(0, 2) || "W").toUpperCase();
}

export function AppShell() {
  installScrollbarTheme();
  const insets = topBarInsets();
  const ownWindowControls = platform.os !== "macos";
  const info = appInfo();
  const projectName = info.name ?? "";
  const projectInitials = initialsOf(projectName);

  const sidebarShown = signal(sidebarOpen());
  const sidebarWidth = signal(SIDEBAR_DEFAULT_WIDTH);
  const sidebarOpacity = createAnimatedValue(sidebarOpen() ? 1 : 0);
  const sidebarTranslateX = createAnimatedValue(sidebarOpen() ? 0 : -12);
  let sidebarAnimation: ReturnType<typeof Animated.parallel> | undefined;
  let sidebarStarted = false;
  effect(() => {
    const open = sidebarOpen();
    if (!sidebarStarted) {
      sidebarStarted = true;
      sidebarShown.set(open);
      return;
    }
    const reduced = reduceMotion();
    sidebarAnimation?.stop();
    if (reduced) {
      sidebarOpacity.set(open ? 1 : 0);
      sidebarTranslateX.set(open ? 0 : -12);
      sidebarShown.set(open);
      return;
    }
    if (open) {
      LayoutAnimation.configureNext(layoutAnimation());
      sidebarShown.set(true);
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
      return;
    }
    if (!sidebarShown()) return;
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
      if (finished && !sidebarOpen()) {
        LayoutAnimation.configureNext(layoutAnimation());
        sidebarShown.set(false);
      }
    });
  });

  const hasBottom = () => bottomOpen() && panels.list("bottom").length > 0;
  const bottomShown = signal(bottomOpen() && panels.list("bottom").length > 0);
  const bottomHeight = signal(BOTTOM_DEFAULT_HEIGHT);
  const bottomOpacity = createAnimatedValue(bottomShown() ? 1 : 0);
  const bottomTranslateY = createAnimatedValue(bottomShown() ? 0 : 12);
  let bottomAnimation: ReturnType<typeof Animated.parallel> | undefined;
  let bottomStarted = false;
  effect(() => {
    const open = hasBottom();
    if (!bottomStarted) {
      bottomStarted = true;
      bottomShown.set(open);
      return;
    }
    const reduced = reduceMotion();
    bottomAnimation?.stop();
    if (reduced) {
      bottomOpacity.set(open ? 1 : 0);
      bottomTranslateY.set(open ? 0 : 12);
      bottomShown.set(open);
      return;
    }
    if (open) {
      LayoutAnimation.configureNext(layoutAnimation());
      bottomShown.set(true);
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
      return;
    }
    if (!bottomShown()) return;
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
      if (finished && !hasBottom()) {
        LayoutAnimation.configureNext(layoutAnimation());
        bottomShown.set(false);
      }
    });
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

  const sidebarToggle = () => (
    <IconButton
      icon={sidebarOpen() ? "panel-left-close" : "panel-left-open"}
      variant="ghost"
      size="md"
      accessibilityLabel={t("shell.commands.toggleSidebar")}
      tooltip={t("shell.commands.toggleSidebar")}
      onPress={() => sidebarOpen.update((open) => !open)}
      testID="sidebar-toggle"
      desktop={{ windowDrag: false }}
    />
  );

  return (
    <View class="flex-1 flex-col overflow-hidden bg-background text-foreground" testID="shell-root">
      <View class="flex-1 flex-row px-(--frame-margin) pt-(--frame-margin) overflow-hidden">
        <Split
          class="flex-1"
          handleClass="bg-transparent group-hover:bg-primary/40 group-active:bg-primary group-focus-visible:bg-primary"
          handleThumbClass={null}
          handleAccessibilityLabel={t("shell.sidebar.resize")}
        >
          <SplitPane
            size={sidebarWidth() + SIDEBAR_GAP_HALF}
            minSize={SIDEBAR_MIN_WIDTH + SIDEBAR_GAP_HALF}
            maxSize={520}
            visible={sidebarShown()}
            onResize={({ size }) =>
              sidebarWidth.set(Math.max(SIDEBAR_MIN_WIDTH, Math.round(size - SIDEBAR_GAP_HALF)))
            }
          >
            <If when={sidebarShown()}>
              <View class="h-full w-full pr-(--frame-gap-half)" style={{ opacity: sidebarOpacity, translate: [sidebarTranslateX, 0] }}>
                <Sidebar
                  testID="shell-sidebar"
                  class="h-full w-full"
                  header={
                    <View class="flex-col shrink-0">
                      <View
                        class="h-(--topbar-height) shrink-0 flex-row items-center gap-(--button-gap) pr-2"
                        style={{ paddingLeft: insets.left }}
                        desktop={{ windowDrag: true }}
                      >
                        {sidebarToggle()}
                        <View class="flex-1" />
                        <Each of={panels.list("sidebar")} key={(panel) => panel.id}>
                          {(panel) => (
                            <IconButton
                              icon={panel().icon}
                              variant="ghost"
                              size="md"
                              selected={activeSidebarId() === panel().id}
                              accessibilityLabel={resolveText(panel().title)}
                              tooltip={resolveText(panel().title)}
                              onPress={() => switchSidebarPanel(panel().id)}
                              desktop={{ windowDrag: false }}
                            />
                          )}
                        </Each>
                      </View>
                      <View class="h-(--sidebar-header) shrink-0 flex-row items-center justify-between gap-2 px-2">
                        <View class="flex-row items-center gap-1.5">
                          <View class="size-5 items-center justify-center rounded-(--radius-control) bg-primary-fill">
                            <Text class="text-xs font-semibold text-primary-foreground">{projectInitials}</Text>
                          </View>
                          <Text class="text-base font-medium text-foreground">{projectName}</Text>
                          <Icon name="chevron-down" size={16} class="text-muted-foreground" />
                        </View>
                        <View class="flex-row items-center gap-1">
                          <Icon name="git-branch" size={16} class="text-muted-foreground" />
                          <Text class="text-sm text-muted-foreground">{t("shell.status.branch")}</Text>
                          <Icon name="chevron-down" size={16} class="text-muted-foreground" />
                        </View>
                      </View>
                    </View>
                  }
                >
                  <Each of={panels.list("sidebar")} key={(panel) => panel.id}>
                    {(panel) => (
                      <View
                        classList={{ hidden: activeSidebarId() !== panel().id }}
                        class="flex-1 flex-col gap-(--sidebar-gap)"
                      >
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
          </SplitPane>

          <SplitPane minSize={300}>
            <View class="h-full w-full" classList={{ "pl-0.5": sidebarShown() }}>
              <View class="h-full w-full flex-col overflow-hidden rounded-(--radius-panel) bg-card text-card-foreground">
                <View
                  class="h-(--topbar-height) shrink-0 flex-row items-center"
                  style={{ paddingRight: insets.right }}
                  desktop={{ windowDrag: true }}
                >
                  <If when={!sidebarShown()}>
                    <View class="h-full flex-row items-center" style={{ paddingLeft: insets.left }}>
                      {sidebarToggle()}
                    </View>
                  </If>
                  <TabStrip
                    testID="shell-tabs"
                    class="flex-1"
                    tabs={tabs()}
                    activeId={viewMode() === "review" ? "review" : "welcome"}
                    onSelect={({ id }) => viewMode.set(id === "review" ? "review" : "editor")}
                    accessibilityLabel={t("shell.tabs.label")}
                    trailing={
                      <IconButton
                        icon="command"
                        variant="ghost"
                        size="md"
                        accessibilityLabel={t("shell.commands.openPalette")}
                        tooltip={t("shell.commands.openPalette")}
                        onPress={() => paletteOpen.set(true)}
                        testID="open-command-palette"
                        desktop={{ windowDrag: false }}
                      />
                    }
                  />
                  <If when={ownWindowControls}>
                    <WindowControls />
                  </If>
                </View>

                <View class="flex-1 min-h-0 overflow-hidden">
                  <Split
                    axis="vertical"
                    class="flex-1"
                    handleClass="bg-border transition-colors duration-[120ms] ease-out group-hover:bg-primary/60 group-active:bg-primary group-focus-visible:bg-primary"
                    handleThumbClass={null}
                    handleAccessibilityLabel={t("ui.split.resize")}
                  >
                    <SplitPane class="overflow-hidden">
                      <View class="h-full w-full relative overflow-hidden bg-card">
                        {viewMode() === "review" ? (
                          <ReviewView />
                        ) : (
                          <View class="absolute inset-0 flex-col items-center justify-center bg-card px-6">
                            <EmptyState
                              icon="app-window"
                              title={t("shell.editor.welcomeTitle")}
                              description={t("shell.editor.welcomeBody")}
                              action={
                                <View class="h-6 flex-row items-center gap-1.5 rounded-(--radius-control) border border-border bg-muted px-2">
                                  <Icon name="command" size={16} class="text-muted-foreground" />
                                  <Text class="text-sm text-muted-foreground">
                                    {t("shell.commands.openPalette")}
                                  </Text>
                                </View>
                              }
                            />
                          </View>
                        )}
                      </View>
                    </SplitPane>

                    <SplitPane
                      size={bottomHeight()}
                      minSize={BOTTOM_MIN_HEIGHT}
                      maxSize={480}
                      visible={bottomShown()}
                      onResize={({ size }) => bottomHeight.set(Math.round(size))}
                      class="overflow-hidden"
                    >
                      <If when={bottomShown()}>
                        <View class="h-full w-full" style={{ opacity: bottomOpacity, translate: [0, bottomTranslateY] }}>
                          <BottomPanel
                            class="h-full w-full"
                            title={resolveText(panels.active("bottom")?.title ?? "")}
                            onClose={() => bottomOpen.set(false)}
                          >
                            <Each of={panels.list("bottom")} key={(panel) => panel.id}>
                              {(panel) => (
                                <View
                                  classList={{ hidden: activeBottomId() !== panel().id }}
                                  class="flex-1 flex-col"
                                >
                                  {panel().content()}
                                </View>
                              )}
                            </Each>
                          </BottomPanel>
                        </View>
                      </If>
                    </SplitPane>
                  </Split>
                </View>
              </View>
            </View>
          </SplitPane>
        </Split>
      </View>

      <StatusBar
        testID="shell-status"
        left={
          <View class="flex-row items-center gap-1.5">
            <Icon name="git-branch" size={16} class="text-muted-foreground" />
            <Text class="text-sm text-muted-foreground">{t("shell.status.branch")}</Text>
          </View>
        }
        right={
          <View class="flex-row items-center gap-3.5">
            <Text class="text-sm text-muted-foreground">{t("shell.status.position")}</Text>
            <Text class="text-sm text-muted-foreground">{t("shell.status.encoding")}</Text>
            <Text class="text-sm text-muted-foreground">{t("shell.status.ready")}</Text>
          </View>
        }
      />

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
