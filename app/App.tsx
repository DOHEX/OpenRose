import { createMotion, mount, View } from "nsh";
import { Window } from "nsh/desktop";
import { DeviceShell } from "./src/components/DeviceShell";
import { initLanguage } from "./src/i18n";
import { route, type Route } from "./src/nav";
import { DeviceHome } from "./src/pages/DeviceHome";
import { DeviceList } from "./src/pages/DeviceList";
import { Diagnostics } from "./src/pages/Diagnostics";
import { MoreSettings } from "./src/pages/MoreSettings";
import { motion } from "./src/ui";

await initLanguage();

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

mount(() => <Window id="main">{App}</Window>);
