import { host, mount, signal, Text, View } from "nsh";

// Spike item 2: a TSX bundle inside NshView that calls a Kotlin handler
// registered with `nsh.handle("ping", ...)` (MainActivity.kt).
function App() {
  const status = signal("calling host...");

  const ping = async () => {
    try {
      const reply = (await host.call("ping", { from: "tsx" })) as { pong: boolean; sdk: number };
      status.set(`pong=${reply.pong} sdk=${reply.sdk}`);
    } catch (error) {
      status.set(`ping failed: ${String(error)}`);
    }
  };
  ping();

  return (
    <View
      style={{
        flex: 1,
        paddingTop: "env(safe-area-inset-top)",
        paddingBottom: "env(safe-area-inset-bottom)",
        alignItems: "center",
        justifyContent: "center",
        gap: 16,
      }}
    >
      <Text style={{ fontSize: 20 }}>OpenRose android-host spike</Text>
      <Text onPress={ping} style={{ fontSize: 16 }}>Ping Kotlin</Text>
      <Text onPress={() => host.call("service.start")} style={{ fontSize: 16 }}>Start foreground service</Text>
      <Text onPress={() => host.call("service.stop")} style={{ fontSize: 16 }}>Stop foreground service</Text>
      <Text style={{ fontSize: 14 }}>{status()}</Text>
    </View>
  );
}

mount(App);
