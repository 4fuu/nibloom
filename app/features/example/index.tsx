import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { settings } from "../../shell/settings";
import { jobs, type JobState } from "../../shell/jobs";
import { Icon } from "../../ui/Icon";
import { defineFeature } from "../../shell/api";

export const GREETING_SETTING_KEY = "example.greeting";

function jobStateKey(state: JobState) {
  return state === "running"
    ? "example.job.states.running"
    : state === "done"
      ? "example.job.states.done"
      : state === "cancelled"
        ? "example.job.states.cancelled"
        : "example.job.states.failed";
}

function ExampleSidebar() {
  return (
    <View class="gap-3 p-1">
      <View class="flex-row items-center gap-2">
        <Icon name="puzzle" size={16} class="text-primary" />
        <Text class="text-base font-medium text-foreground">{t("example.sidebar.title")}</Text>
      </View>
      <Text class="text-sm text-muted-foreground">{t("example.sidebar.description")}</Text>
      <View class="gap-1 rounded-(--radius-control) border border-border bg-background/60 p-2">
        <Text class="text-xs text-muted-foreground">{t("example.settings.greeting.title")}</Text>
        <Text class="text-base text-foreground">{settings.get<string>(GREETING_SETTING_KEY)}</Text>
      </View>
      <If when={jobs.list().some((job) => job.moduleId === "example")}>
        <View class="gap-1">
          <Text class="text-xs text-muted-foreground">{t("example.title")}</Text>
          <Each of={jobs.list().filter((job) => job.moduleId === "example")} key={(job) => job.id}>
            {(job) => (
              <View class="flex-row items-center gap-2 rounded-(--radius-panel) bg-muted px-2 py-1.5">
                <Icon name="loader" size={16} class="text-muted-foreground" />
                <Text class="flex-1 text-sm text-foreground">{job().title}</Text>
                <Text class="text-xs text-muted-foreground">{t(jobStateKey(job().state))}</Text>
              </View>
            )}
          </Each>
        </View>
      </If>
    </View>
  );
}

function ExampleBottom() {
  return (
    <View class="p-3">
      <Text class="text-sm text-muted-foreground">{t("example.bottom.body")}</Text>
    </View>
  );
}

/** The complete example feature area: one command, two panels, one setting and one job. */
export const exampleFeature = defineFeature({
  id: "example",
  title: () => t("example.title"),
  icon: "puzzle",
  setup(api) {
    api.settings("example", () => t("example.title"), [
      {
        key: GREETING_SETTING_KEY,
        type: "string",
        default: t("example.settings.greeting.default"),
        title: () => t("example.settings.greeting.title"),
        description: () => t("example.settings.greeting.description"),
      },
    ]);
    api.panel({
      id: "example.sidebar",
      title: () => t("example.sidebar.title"),
      icon: "puzzle",
      placement: "sidebar",
      content: () => <ExampleSidebar />,
    });
    api.panel({
      id: "example.bottom",
      title: () => t("example.bottom.title"),
      icon: "terminal",
      placement: "bottom",
      content: () => <ExampleBottom />,
    });
    api.command({
      id: "example.ping",
      title: () => t("example.commands.ping"),
      scope: "global",
      run: () => {
        api.startJob({
          title: () => t("example.job.running"),
          run: async ({ signal, progress, report }) => {
            report(t("example.job.running"));
            progress(20);
            await new Promise<void>((resolve, reject) => {
              const timer = setTimeout(resolve, 800);
              signal.addEventListener("abort", () => {
                clearTimeout(timer);
                reject(new DOMException("Aborted", "AbortError"));
              });
            });
            progress(100);
            report(t("example.job.done"));
          },
        });
      },
    });
  },
});

