import { expect, open, test, type App } from "nsh/test";

async function openApp(storage?: Record<string, string>): Promise<App> {
  return open("./App.tsx", {
    platform: "linux",
    width: 1280,
    height: 800,
    storage,
  });
}

async function openReview(app: App): Promise<void> {
  await app.press("id:open-command-palette");
  await app.waitFor("text:Open UI review");
  await app.press("text:Open UI review");
  await app.waitFor("text:UI foundation review");
}

test("follow system picks Winc Daylight and Winc Night Flight", async () => {
  const light = await open("./App.tsx", { platform: "linux", width: 1280, height: 800, colorScheme: "light" });
  await light.waitFor("text:Welcome to Winc");
  expect(light.spanStyle("text:Welcome to Winc").color.toLowerCase()).toBe("#24272eff");
  const dark = await open("./App.tsx", { platform: "linux", width: 1280, height: 800, colorScheme: "dark" });
  await dark.waitFor("text:Welcome to Winc");
  expect(dark.spanStyle("text:Welcome to Winc").color.toLowerCase()).toBe("#d4d8dfff");
});

test("the app opens with the shell", async () => {
  const app = await openApp();
  await app.waitFor("text:Welcome to Winc");
  expect(app.texts()).toContain("Example");
  expect(app.texts()).toContain("Ready");
});

test("the review state opens from the command palette", async () => {
  const app = await openApp();
  await app.waitFor("text:Welcome to Winc");
  await openReview(app);
  expect(app.texts()).toContain("UI foundation review");
  expect(app.texts()).toContain("Every control and surface over moving content, in the current theme.");
});

test("the command palette opens from its keyboard shortcut", async () => {
  const app = await openApp();
  await app.waitFor("text:Welcome to Winc");
  await app.keyboard.press("mod+k");
  await app.waitFor("text:Open UI review");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.texts().includes("Open UI review"));
});

test("the shell panels hide and return through their commands", async () => {
  const app = await openApp();
  await app.waitFor("text:Welcome to Winc");
  await app.press("id:open-command-palette");
  await app.waitFor("text:Toggle sidebar");
  await app.press("text:Toggle sidebar");
  await app.waitUntil(() => !app.texts().includes("This panel, its command, settings and"));
  await app.press("id:open-command-palette");
  await app.waitFor("text:Toggle bottom panel");
  await app.press("text:Toggle bottom panel");
  await app.waitUntil(() => !app.texts().includes("Example output"));
  await app.press("id:open-command-palette");
  await app.waitFor("text:Toggle sidebar");
  await app.press("text:Toggle sidebar");
  await app.waitUntil(() => app.texts().includes("This panel, its command, settings and job come from the example module."));
});

test("language switches through translations and persists", async () => {
  const first = await openApp();
  await first.waitFor("text:Welcome to Winc");
  await openReview(first);
  await first.scroll("id:review-scroll", 320);
  await first.press("label:Interface language");
  await first.waitFor("text:简体中文");
  await first.press("text:简体中文");
  await first.waitFor("text:界面基础审查");
  await first.waitUntil(() => {
    const raw = first.storage()["winc.settings.v1"];
    return !!raw && raw.includes('"appearance.language":"zh-CN"');
  });
  const saved = first.storage();

  const second = await openApp(saved);
  await second.waitFor("text:欢迎使用 Winc");
  expect(second.storage()["winc.settings.v1"]).toContain('"appearance.language":"zh-CN"');
});

test("settings persist across restarts", async () => {
  const first = await openApp();
  await first.waitFor("text:Welcome to Winc");
  await openReview(first);
  await first.scroll("id:review-scroll", 320);
  await first.press("label:Theme");
  await first.waitFor("text:Winc Night Flight");
  await first.press("text:Winc Night Flight");
  await first.waitUntil(() => first.spanStyle("text:UI foundation review >> nth=1").color.toLowerCase() === "#d4d8dfff");
  await first.waitUntil(() => {
    const raw = first.storage()["winc.settings.v1"];
    return !!raw && raw.includes('"appearance.theme":"winc-night-flight"');
  });
  const saved = first.storage();

  const second = await openApp(saved);
  await second.waitFor("text:Welcome to Winc");
  await openReview(second);
  await second.waitUntil(() => second.texts().includes("Winc Night Flight"));
  expect(second.storage()["winc.settings.v1"]).toContain('"appearance.theme":"winc-night-flight"');
});
