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
