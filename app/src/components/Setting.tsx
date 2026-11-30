import { Text, View, type JSX } from "nsh";
import { t } from "nsh/i18n";
import type { Cap } from "openrose";
import { isExperimental } from "../rose/model";
import { isPending, model, progress } from "../rose/store";
import { Badge, Row, type IconName } from "../ui";
import { computed } from "nsh";
import { WriteStatus } from "./WriteStatus";

/** True while the session can take writes: the device answered at least once. */
export const canWrite = computed(() => progress() === "connected" || progress() === "loaded");

/** The 实验性 badge of a capability no device has confirmed even a read for. */
export function ExperimentalBadge(props: { cap: Cap }) {
  return (
    <If when={isExperimental(model(), props.cap)}>
      <Badge variant="warning" icon="flask" testID={`experimental-${props.cap}`}>
        {t("experimental")}
      </Badge>
    </If>
  );
}

export interface SettingProps {
  /** The capability the row controls: pending state, outcomes and the experimental badge follow it. */
  cap: Cap;
  icon?: IconName;
  title: string;
  description?: string;
  /** The end lane: a switch or a value. */
  trailing?: JSX.Element;
  /** The device has not reported this value (shown once loading is over). */
  unreported?: boolean;
  testID?: string;
  /** The control under the text. */
  children?: JSX.Element;
}

/** One setting of the device: a row with its capability's badge, its control and its write status. */
export function Setting(props: SettingProps) {
  return (
    <Row
      testID={props.testID ?? `setting-${props.cap}`}
      icon={props.icon}
      title={props.title}
      description={props.description}
      badge={<ExperimentalBadge cap={props.cap} />}
      trailing={props.trailing}
    >
      <View class="gap-2">
        {props.children}
        <If when={props.unreported && progress() === "loaded"}>
          <Text class="text-xs text-muted-foreground">{t("setting.unreported")}</Text>
        </If>
        <WriteStatus cap={props.cap} />
      </View>
    </Row>
  );
}

export { isPending };
