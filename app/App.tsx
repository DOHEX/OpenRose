import { createMotion, host, mount, View } from "nsh";
import { Window } from "nsh/desktop";
import { selectTheme } from "shadcn-nsh/theme";
import apple from "shadcn-nsh/themes/apple";
import { DeviceShell } from "./src/components/DeviceShell";
import { initLanguage } from "./src/i18n";
import { initPrompt } from "./src/prompt";
import { route, type Route } from "./src/nav";
import { DeviceHome } from "./src/pages/DeviceHome";
import { DeviceList } from "./src/pages/DeviceList";
import { Diagnostics } from "./src/pages/Diagnostics";
import { MoreSettings } from "./src/pages/MoreSettings";
import { QuickPanel } from "./src/pages/QuickPanel";
import { follow } from "./src/rose/store";
import { motion } from "./src/ui";

selectTheme(apple);
await initLanguage();
await initPrompt();

/** One section of a device; sibling sections cross-fade. */
function Section(props: { route: Route }) {
  const enter = createMotion({ enter: motion.enter.fade });
  return (
    <View class="flex-1" style={enter.style}>
      {props.route === "home" ? <DeviceHome /> : props.route === "more" ? <MoreSettings /> : <Diagnostics />}
    </View>
  );
}

/** The device screens share one shell, so the section selection slides instead of rebuilding. */
function DeviceScreens() {
  const enter = createMotion({ enter: motion.enter.forward });
  return (
    <View class="flex-1" style={enter.style}>
      <DeviceShell>
        <Each of={[route()]} key={(r) => r}>
          {(r) => <Section route={r()} />}
        </Each>
      </DeviceShell>
    </View>
  );
}

function ListScreen() {
  const enter = createMotion({ enter: motion.enter.back });
  return (
    <View class="flex-1" style={enter.style}>
      <DeviceList />
    </View>
  );
}

function App() {
  // Going between the list and a device is forward / back; only that switch rebuilds the shell.
  return (
    <View class="flex-1 bg-background">
      <Each of={[route() === "devices" ? "devices" : "device"]} key={(k) => k}>
        {(k) => (k() === "devices" ? <ListScreen /> : <DeviceScreens />)}
      </Each>
    </View>
  );
}

// The quick panel's activity hosts the same bundle with `host.params.panel`: there the root is the panel alone, on a
// transparent window.
mount(() => {
  follow();
  return host.params.panel ? <QuickPanel /> : <Window id="main">{App}</Window>;
});
