import { cleanup, host, mount, signal, UrlScheme, View, type JSX } from "nsh";
import { Window } from "nsh/desktop";
import { ThemeScope } from "nsh-miuix";
import { blurEnabled, initAppearance } from "../state/appearance";
import { AppShell } from "./AppShell";
import { initDesktop, mainWindow } from "./desktop";
import { initHyperos } from "../state/hyperos";
import { initLanguage } from "./i18n";
import { followNav, openPair } from "./nav";
import { QuickPanel } from "../pages/QuickPanel";
import { initPrompt } from "../state/prompt";
import { initReport } from "../state/report";
import { deliverPairCode } from "../rose/handoff";
import { follow, synced } from "../rose/store";
import { colors } from "./theme";
import { initUpdate } from "../state/update";

/** Options for development entries (`sandbox/Dev.tsx`, `sandbox/Sandbox.tsx`). Release `App.tsx` passes none. */
export interface MountAppOptions {
  /** Optional overlay rendered inside the main window alongside `AppShell`. */
  overlay?: () => JSX.Element;
  /** Skips desktop tray/window integration and background GitHub update checks (for standalone sandbox runs). */
  standaloneSandbox?: boolean;
}

/** Mounts OpenRose: shared by `App.tsx` (release) and development entries so initialisation never drifts. */
export function mountApp(options: MountAppOptions = {}) {
  mount(() => {
    initAppearance();
    initLanguage();
    initPrompt();
    initReport();
    initHyperos();
    follow();
    followNav();
    const windowOpen = signal(true);
    if (!host.params.panel && !options.standaloneSandbox) {
      initDesktop(windowOpen);
      void initUpdate();
      const stopUrl = UrlScheme.on("open", ({ url }) => {
        const trimmed = url.trim();
        if (!trimmed.startsWith("openrose-pair:")) return;
        deliverPairCode(trimmed);
        openPair();
      });
      cleanup(stopUrl);
    }
    const themeStyle = () => (blurEnabled() ? "os4" : "os3");
    const themeTokens = () => (!blurEnabled() ? { "glass-nav-bar-background": colors.card } : undefined);
    return host.params.panel ? (
      <ThemeScope
        class="w-full h-full flex-1 min-h-0 flex-col"
        themeStyle={themeStyle()}
        tokens={themeTokens()}
      >
        <If when={synced()}>
          <QuickPanel />
        </If>
      </ThemeScope>
    ) : (
      <Window {...mainWindow} open={windowOpen()} onOpenChange={({ open }) => windowOpen.set(open)}>
        {() => (
          <ThemeScope
            class="w-full h-full flex-1 min-h-0 flex-col"
            surface
            themeStyle={themeStyle()}
            tokens={themeTokens()}
          >
            <If when={synced()}>
              {options.overlay ? (
                <View class="flex-1">
                  <AppShell />
                  {options.overlay()}
                </View>
              ) : (
                <AppShell />
              )}
            </If>
          </ThemeScope>
        )}
      </Window>
    );
  });
}
