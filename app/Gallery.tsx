// The `ui` gallery on its own: `nsh run Gallery.tsx`.
import { mount, View } from "nsh";
import { Window } from "nsh/desktop";
import { selectTheme } from "shadcn-nsh/theme";
import apple from "shadcn-nsh/themes/apple";
import { initLanguage } from "./src/i18n";
import { Gallery } from "./src/pages/Gallery";
import { AppBar } from "./src/ui";

selectTheme(apple);
await initLanguage();

mount(() => (
  <Window id="main">
    {() => (
      <View class="flex-1 bg-background">
        <AppBar title="shadcn-nsh · Apple" />
        <Gallery />
      </View>
    )}
  </Window>
));
