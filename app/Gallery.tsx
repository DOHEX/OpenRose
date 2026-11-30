// The `ui` gallery on its own: `nsh run Gallery.tsx`.
import { mount, View } from "nsh";
import { Window } from "nsh/desktop";
import { initLanguage } from "./src/i18n";
import { Gallery } from "./src/pages/Gallery";
import { AppBar } from "./src/ui";

await initLanguage();

mount(() => (
  <Window id="main">
    {() => (
      <View class="flex-1 bg-background">
        <AppBar title="ui gallery" />
        <Gallery />
      </View>
    )}
  </Window>
));
