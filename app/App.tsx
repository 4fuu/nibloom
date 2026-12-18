import { appInfo, mount, platform } from "nsh";
import { Window } from "nsh/desktop";
import { AppShell } from "./shell/AppShell";
import { registerFeatures } from "./features";
import { language } from "./shell/language";
import { registerShellCommands } from "./shell/shellCommands";
import { settings } from "./shell/settings";
import { theme } from "./shell/theme";

function App() {
  theme.start();
  language.start();
  registerFeatures();
  registerShellCommands();
  void settings.load();
  const info = appInfo();
  return (
    <Window
      id="main"
      title={info.name ?? ""}
      defaultSize={{ width: 1280, height: 800 }}
      minSize={{ width: 900, height: 600 }}
      titleBar={{
        style: "hidden",
        height: 40,
        controls: platform.os === "macos" ? "system" : "app",
        controlsOffset: platform.os === "macos" ? { x: 20, y: 19 } : { x: 12, y: 13 },
      }}
    >
      <AppShell />
    </Window>
  );
}

mount(() => <App />);
