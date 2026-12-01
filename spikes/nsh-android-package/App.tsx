import { host, mount, signal, Text, View } from "nsh";
import { Spike } from "openrose-package-spike-native";

// Spike: the same Rust statics as SpikeService's core. `host.params.panel` is set when
// QuickPanelActivity hosts this bundle in its own NshView.
function App() {
  const ticks = signal(Spike.ticks());
  const startedBy = signal(Spike.startedBy());
  // Spike only: a timer instead of a pushed feed.
  setInterval(() => {
    ticks.set(Spike.ticks());
    startedBy.set(Spike.startedBy());
  }, 500);
  const where = host.params.panel ? "QuickPanelActivity" : "AppActivity";
  return (
    <View
      style={{
        flex: 1,
        paddingTop: "env(safe-area-inset-top)",
        paddingBottom: "env(safe-area-inset-bottom)",
        alignItems: "center",
        justifyContent: "center",
        gap: 12,
      }}
      class="bg-background"
    >
      <Text class="text-foreground" style={{ fontSize: 20 }} testID="where">{where}</Text>
      <Text class="text-foreground" testID="pid">{`UI pid ${Spike.pid()}`}</Text>
      <Text class="text-foreground" testID="started">{startedBy() || "core not started"}</Text>
      <Text class="text-foreground" testID="ticks">{`ticks ${ticks()}`}</Text>
    </View>
  );
}

mount(App);
