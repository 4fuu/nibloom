import { expect, test } from "nsh/test";
import { View } from "nsh";
import { registerFeature, type FeatureApi } from "./api";
import { commands } from "./commands";
import { jobs } from "./jobs";
import { modules } from "./modules";
import { panels } from "./panels";
import { settings } from "./settings";

test("commands order a focused editor, then the active panel, then global", () => {
  registerFeature({
    id: "test.order",
    title: "Order",
    setup(api) {
      api.panel({
        id: "test.order.panel",
        title: "Order panel",
        icon: "puzzle",
        placement: "sidebar",
        content: () => <View />,
      });
      api.command({ id: "test.order.global", title: "Global", scope: "global", run: () => {} });
      api.command({
        id: "test.order.panel",
        title: "Panel",
        scope: "panel",
        panelId: "test.order.panel",
        run: () => {},
      });
      api.command({ id: "test.order.editor", title: "Editor", scope: "editor", run: () => {} });
    },
  });
  panels.setActive("sidebar", "test.order.panel");
  panels.setFocusedPlacement("sidebar");

  commands.setFocus("editor");
  const withEditor = commands.list().map((command) => command.id);
  expect(withEditor[0]).toBe("test.order.editor");

  commands.setFocus("panel");
  const withPanel = commands.list().map((command) => command.id);
  expect(withPanel[0]).toBe("test.order.panel");
  expect(withPanel.indexOf("test.order.editor")).toBeLessThan(withPanel.indexOf("test.order.global"));

  commands.setFocus("global");
  const withGlobal = commands.list().map((command) => command.id);
  expect(withGlobal[withGlobal.length - 1]).toBe("test.order.global");
});

test("a disabled module contributes no commands, panels or jobs", () => {
  let api: FeatureApi | undefined;
  let signal: AbortSignal | undefined;
  registerFeature({
    id: "test.off",
    title: "Off",
    setup(feature) {
      api = feature;
      feature.panel({
        id: "test.off.panel",
        title: "Off panel",
        icon: "puzzle",
        placement: "sidebar",
        content: () => <View />,
      });
      feature.command({ id: "test.off.command", title: "Off command", run: () => {} });
    },
  });
  expect(commands.list().some((command) => command.id === "test.off.command")).toBe(true);
  expect(panels.list("sidebar").some((panel) => panel.id === "test.off.panel")).toBe(true);

  api!.startJob({
    title: "Off job",
    run: (context) => {
      signal = context.signal;
      return new Promise(() => {});
    },
  });
  expect(jobs.list().some((job) => job.moduleId === "test.off")).toBe(true);

  modules.setEnabled("test.off", false);
  expect(commands.list().some((command) => command.id === "test.off.command")).toBe(false);
  expect(panels.list("sidebar").some((panel) => panel.id === "test.off.panel")).toBe(false);
  expect(jobs.list().some((job) => job.moduleId === "test.off")).toBe(false);
  expect(signal?.aborted).toBe(true);
  expect(() => api!.startJob({ title: "Refused", run: () => {} })).toThrow("disabled");
});

test("settings register typed values, notify subscribers and reject bad values", () => {
  settings.registerArea("test", "Test settings", [
    {
      key: "test.greeting",
      type: "string",
      default: "hello",
      title: "Greeting",
      description: "A test string",
    },
    {
      key: "test.count",
      type: "number",
      default: 1,
      title: "Count",
    },
  ]);
  expect(settings.get("test.greeting")).toBe("hello");
  const seen: unknown[] = [];
  const stop = settings.subscribe("test.greeting", (value) => seen.push(value));
  settings.set("test.greeting", "hi");
  expect(settings.get("test.greeting")).toBe("hi");
  expect(seen).toEqual(["hi"]);
  stop();
  settings.set("test.greeting", "again");
  expect(seen).toEqual(["hi"]);
  expect(() => settings.set("test.count", "not a number")).toThrow();
  expect(() => settings.set("missing.key", true)).toThrow("Unknown setting");
});
