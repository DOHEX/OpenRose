import { mount, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import { Window } from "nsh/desktop";
import { I5 } from "nsh-linux-ble-native";

// Spike screen: one button, one result line. The BLE work is in Rust.
function App() {
  const result = signal("Not read yet");
  const busy = signal(false);

  async function read() {
    busy.set(true);
    result.set("Reading...");
    try {
      const b = await I5.readBattery();
      result.set(`Battery: ${b.summary} (via ${b.foundVia}, ${b.address})`);
    } catch (e) {
      result.set(`Error: ${e}`);
    } finally {
      busy.set(false);
    }
  }

  return (
    <View class="flex-1 items-center justify-center gap-4 bg-background">
      <Button
        onPress={read}
        disabled={busy()}
        class="rounded-(--radius) bg-primary px-5 py-3 active:opacity-90"
      >
        <Text class="text-primary-foreground">Read battery</Text>
      </Button>
      <Text class="text-foreground">{result()}</Text>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
