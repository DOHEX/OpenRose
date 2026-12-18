import { cleanup, host, mount, signal, UrlScheme } from "nsh";
import { Window } from "nsh/desktop";
import { selectTheme } from "shadcn-nsh/theme";
import { AppShell } from "./src/components/AppShell";
import { initDesktop, mainWindow } from "./src/desktop";
import { initAppearance } from "./src/appearance";
import { initHyperos } from "./src/hyperos";
import { initLanguage } from "./src/i18n";
import { followNav, openPair } from "./src/nav";
import { pendingPairCode } from "./src/rose/handoff";
import { initPrompt } from "./src/prompt";
import { initReport } from "./src/report";
import { QuickPanel } from "./src/pages/QuickPanel";
import { follow, synced } from "./src/rose/store";
import { theme } from "./src/theme";
import { initUpdate } from "./src/update";

selectTheme(theme);

mount(() => {
  initAppearance();
  initLanguage();
  initPrompt();
  initReport();
  initHyperos();
  follow();
  followNav();
  const windowOpen = signal(true);
  if (!host.params.panel) {
    initDesktop(windowOpen);
    void initUpdate();
    const stopUrl = UrlScheme.on("open", ({ url }) => {
      const trimmed = url.trim();
      if (!trimmed.startsWith("openrose-pair:")) return;
      pendingPairCode.set(trimmed);
      openPair();
    });
    cleanup(stopUrl);
  }
  return host.params.panel ? (
    <If when={synced()}>
      <QuickPanel />
    </If>
  ) : (
    <Window {...mainWindow} open={windowOpen()} onOpenChange={({ open }) => windowOpen.set(open)}>
      {() => (
        <If when={synced()}>
          <AppShell />
        </If>
      )}
    </Window>
  );
});
