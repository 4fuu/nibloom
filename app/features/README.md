# Feature areas

Each feature area lives in its own folder under `app/features/<area>/` and
registers everything it contributes in one entry module. Nothing outside the
area imports its internals. Add the area's feature definition to
`app/features/index.ts`; the shell mounts it automatically.

A feature area uses only `app/ui` components and the shell services. It never
imports `nsh/base` controls directly and never writes colors or radii.

## Registration API

```tsx
import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Button } from "../../ui";
import { defineFeature } from "../../shell/api";

export const myFeature = defineFeature({
  id: "myarea",                       // stable module id, e.g. "git"
  title: () => t("myarea.title"),     // module list name
  icon: "puzzle",                     // Kubai icon name from assets/icons
  defaultEnabled: true,
  setup(api) {
    // Settings: typed schema per area.
    api.settings("myarea", () => t("myarea.settings.title"), [
      {
        key: "myarea.enabledFeature",
        type: "boolean",              // string | boolean | number | select
        default: true,
        title: () => t("myarea.settings.enabled.title"),
        description: () => t("myarea.settings.enabled.description"),
      },
    ]);

    // Panels: sidebar or bottom; content is rendered inside the glass panel.
    api.panel({
      id: "myarea.sidebar",
      title: () => t("myarea.sidebar.title"),
      icon: "panel-right-open",
      placement: "sidebar",           // "sidebar" | "bottom"
      content: () => (
        <View class="p-2">
          <Text class="text-sm text-foreground">{t("myarea.sidebar.body")}</Text>
        </View>
      ),
    });

    // Commands: id, title, optional keys/when/scope/panelId, run.
    api.command({
      id: "myarea.ping",
      title: () => t("myarea.command.ping"),
      keys: "mod+alt+p",
      scope: "global",                // "editor" | "panel" | "global"
      when: ({ focus, activePanelId }) => focus !== "global" || activePanelId !== null,
      run: () => {
        const job = api.startJob({
          title: () => t("myarea.job.title"),
          run: async ({ signal, progress, report }) => {
            progress(25);
            report(t("myarea.job.running"));
            // cancellable work; when the module is switched off the signal aborts
            await work(signal);
            progress(100);
          },
        });
        void job.done;
      },
    });
  },
});
```

The shell exposes these services, used through `FeatureApi` or imported from
its module under `app/shell/` when reading state:

| Service | Module | API |
| --- | --- | --- |
| Commands | `app/shell/commands.ts` | `commands.register`, `commands.list()`, `commands.run(id)`, `commands.canRun(id)`, `commands.matchKey(key)`, `commands.setFocus("editor" \| "panel" \| "global")` |
| Panels | `app/shell/panels.ts` | `panels.register`, `panels.list(placement?)`, `panels.setActive(placement, id)`, `panels.active(placement)`, `panels.activeId(placement)`, `panels.setFocusedPlacement` |
| Settings | `app/shell/settings.ts` | `settings.registerArea`, `settings.get(key)`, `settings.set(key, value)`, `settings.subscribe(key, listener)`, `settings.load()`, `settings.ready()` |
| Modules | `app/shell/modules.ts` | `modules.register`, `modules.enabled(id)`, `modules.setEnabled(id, on)`, `modules.list()`, `modules.onDisabled(listener)` |
| Jobs | `app/shell/jobs.ts` | `jobs.start(moduleId, { title, run })`, `jobs.cancel(id)`, `jobs.list()` |
| Theme | `app/shell/theme.ts` | `theme.mode()`, `theme.effective()`, `theme.setMode("system" \| "light" \| "dark")` |
| Language | `app/shell/language.ts` | `language.mode()`, `language.current()`, `language.setMode("system" \| "en" \| "zh-CN" \| "zh-TW")` |

## Rules

- Read `settings.get(key)` in JSX or a closure so the binding follows changes.
- Every visible string goes through `t()` with a key in `locales/`. Add the key
  to `locales/en.json`, `locales/zh-CN.json` and `locales/zh-TW.json`; `nsh check`
  reports missing keys.
- Command order is decided by the registry: commands scoped `"editor"` come
  first when the editor has focus, then commands scoped `"panel"` for the active
  panel, then global commands. `when` receives the current focus context.
- A module that is switched off contributes no commands and no panels, its
  running jobs are cancelled and removed, and `api.startJob` refuses new jobs.
- Use `api.settings` for persistent state; it is stored under
  `winc.settings.v1` through `Storage` and survives restarts.
- Use `api.panel` content inside the shell's glass container; do not render
  another `Glass` surface inside a panel (never nest glass inside glass).
- Motion durations and easings live in `app/ui/motion.ts`. Interactive views
  use its classes; reduced motion is honored by CSS and `reduceMotion()`.
