import { createMotion, signal, Storage, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Battery } from "nsh-icon-lucide";
import { Alert, AlertDescription, AlertTitle, Button } from "shadcn-nsh";
import { openBatterySettings, state } from "../rose/store";
import { motion } from "../ui";

const DISMISSED = "batteryGuideDismissed";

/**
 * The first-use guide where the battery saver freezes the app in the background (HyperOS): it explains why the
 * notification would stop updating and opens the app's battery settings. It goes away once the system reports the
 * app unrestricted, or for good when the user says not to show it again; the 通知 card keeps the setting.
 */
export function BackgroundGuide() {
  const dismissed = signal(true);
  void Storage.getItem(DISMISSED).then((saved) => dismissed.set(saved === "1"));
  const failed = signal<string | null>(null);
  return (
    <If when={state().batteryRestricted === true && !dismissed()}>
      <Guide
        failed={failed()}
        onOpen={() => void openBatterySettings().then(failed.set)}
        onDismiss={() => {
          dismissed.set(true);
          void Storage.setItem(DISMISSED, "1");
        }}
      />
    </If>
  );
}

function Guide(props: { failed: string | null; onOpen: () => void; onDismiss: () => void }) {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style}>
      <Alert testID="background-guide">
        <Icon icon={Battery} class="text-warning" />
        <AlertTitle>{t("background.title")}</AlertTitle>
        <AlertDescription>
          <Text class="text-xs text-muted-foreground">{props.failed ?? t("background.body")}</Text>
          <View class="flex-row flex-wrap gap-2">
            <Button size="sm" testID="background-open" onPress={props.onOpen}>
              {t("background.open")}
            </Button>
            <Button size="sm" variant="ghost" testID="background-dismiss" onPress={props.onDismiss}>
              {t("background.dismiss")}
            </Button>
          </View>
        </AlertDescription>
      </Alert>
    </View>
  );
}
