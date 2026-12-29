import { createMotion, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Battery } from "nsh-icon-lucide";
import { Button } from "nsh-miuix";
import { persisted } from "../persisted";
import { openBatterySettings, state } from "../rose/store";
import { Alert, motion } from "../ui";

/**
 * The first-use guide where the battery saver freezes the app in the background (HyperOS): it explains why the
 * notification would stop updating and opens the app's battery settings. It goes away once the system reports the
 * app unrestricted, or for good when the user says not to show it again; the 通知 card keeps the setting.
 */
export function BackgroundGuide() {
  const dismissed = persisted(
    "batteryGuideDismissed",
    { parse: (saved) => (saved === "1" ? true : undefined), format: (on) => (on ? "1" : "0") },
    false,
    { initial: true },
  );
  void dismissed.load();
  const failed = signal<string | null>(null);
  return (
    <If when={state().batteryRestricted === true && !dismissed()}>
      <Guide
        failed={failed()}
        onOpen={() => void openBatterySettings().then(failed.set)}
        onDismiss={() => dismissed.set(true)}
      />
    </If>
  );
}

function Guide(props: { failed: string | null; onOpen: () => void; onDismiss: () => void }) {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style}>
      <Alert icon={Battery} title={t("background.title")} testID="background-guide">
        <Text class="text-xs text-muted-foreground">{props.failed ?? t("background.body")}</Text>
        <View class="flex-row flex-wrap gap-2">
          <Button size="sm" variant="primary" testID="background-open" onPress={props.onOpen}>
            {t("background.open")}
          </Button>
          <Button size="sm" variant="ghost" testID="background-dismiss" onPress={props.onDismiss}>
            {t("background.dismiss")}
          </Button>
        </View>
      </Alert>
    </View>
  );
}
