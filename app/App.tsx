import { host, mount } from "nsh";
import { Window } from "nsh/desktop";
import { selectTheme } from "shadcn-nsh/theme";
import apple from "shadcn-nsh/themes/apple";
import { AppShell } from "./src/components/AppShell";
import { initLanguage } from "./src/i18n";
import { followNav } from "./src/nav";
import { initPrompt } from "./src/prompt";
import { QuickPanel } from "./src/pages/QuickPanel";
import { follow, synced } from "./src/rose/store";

selectTheme(apple);

// The quick panel's activity hosts the same bundle with `host.params.panel`: there the root is the panel alone, on a
// transparent window. The root shows once the store holds Rust's state (at once with Rust).
mount(() => {
  initLanguage();
  initPrompt();
  follow();
  followNav();
  return host.params.panel ? (
    <If when={synced()}>
      <QuickPanel />
    </If>
  ) : (
    <Window id="main">
      {() => (
        <If when={synced()}>
          <AppShell />
        </If>
      )}
    </Window>
  );
});
