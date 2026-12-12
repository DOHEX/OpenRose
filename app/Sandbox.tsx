// The app on a stand-in session, to see every registered model in every state without a device:
// `nsh run Sandbox.tsx` (`--target tui` in a terminal). Ctrl+K (⌘K on macOS) opens the picker.
// The stand-in is installed first: imports run in order, and the app's store reads `Rose` when it loads.
import "./sandbox/install";
import { mount, View } from "nsh";
import { Window } from "nsh/desktop";
import { selectTheme } from "shadcn-nsh/theme";
import apple from "shadcn-nsh/themes/apple";
import { SandboxPicker } from "./sandbox/Picker";
import { AppShell } from "./src/components/AppShell";
import { mainWindow } from "./src/desktop";
import { initHyperos } from "./src/hyperos";
import { initLanguage } from "./src/i18n";
import { followNav } from "./src/nav";
import { initPrompt } from "./src/prompt";
import { follow } from "./src/rose/store";

selectTheme(apple);

mount(() => {
  initLanguage();
  initPrompt();
  initHyperos();
  follow();
  followNav();
  return (
    <Window {...mainWindow}>
      {() => (
        <View class="flex-1">
          <AppShell />
          <SandboxPicker />
        </View>
      )}
    </Window>
  );
});
