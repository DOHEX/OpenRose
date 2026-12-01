import { computed, Text, View, type JSX } from "nsh";
import { t } from "nsh/i18n";
import type { Cap } from "openrose";
import { Badge } from "shadcn-nsh";
import { isExperimental } from "../rose/model";
import { isPending, model, progress } from "../rose/store";
import { AppIcon, type IconName } from "../ui";
import { WriteStatus } from "./WriteStatus";

/** True while the session can take writes: the device answered at least once. */
export const canWrite = computed(() => progress() === "connected" || progress() === "loaded");

/** The 实验性 badge of a capability no device has confirmed even a read for. */
export function ExperimentalBadge(props: { cap: Cap }) {
  return (
    <If when={isExperimental(model(), props.cap)}>
      <Badge tone="warning" testID={`experimental-${props.cap}`}>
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

/** One setting of the device: title row, full-width control, unreported note, and write status. */
export function Setting(props: SettingProps) {
  return (
    <View testID={props.testID ?? `setting-${props.cap}`} class="gap-2.5">
      <View class="flex-row items-center gap-3">
        <If when={props.icon}>
          {(name) => (
            <View class="size-6 items-center justify-center">
              <AppIcon name={name()} size="md" tone="muted" />
            </View>
          )}
        </If>
        <View class="min-w-0 flex-1 gap-0.5">
          <View class="flex-row flex-wrap items-center gap-2">
            <Text class="text-sm font-medium text-foreground">{props.title}</Text>
            <ExperimentalBadge cap={props.cap} />
          </View>
          <If when={props.description}>{(d) => <Text class="text-xs text-muted-foreground">{d()}</Text>}</If>
        </View>
        {props.trailing}
      </View>
      <If when={props.children || (props.unreported && progress() === "loaded")}>
        <View class="gap-2">
          {props.children}
          <If when={props.unreported && progress() === "loaded"}>
            <Text class="text-xs text-muted-foreground">{t("setting.unreported")}</Text>
          </If>
        </View>
      </If>
      <WriteStatus cap={props.cap} />
    </View>
  );
}

export { isPending };
