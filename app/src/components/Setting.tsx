import { computed, Text, View, type JSX } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-miuix";
import type { Cap } from "openrose";
import { useSource } from "../rose/source";
import { isPending, progress } from "../rose/store";
import { WriteStatus } from "./WriteStatus";

/** True while the session can take writes: the device answered at least once. */
export const canWrite = computed(() => progress() === "connected" || progress() === "loaded");

export interface SettingProps {
  /** The capability the row controls: pending state and outcomes follow it. */
  cap: Cap;
  icon?: string;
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
  const src = useSource();
  return (
    <View testID={props.testID ?? `setting-${props.cap}`} class="gap-2.5">
      <View class="flex-row items-center gap-3">
        <If when={props.icon}>
          {(icon) => (
            <View class="size-6 shrink-0 items-center justify-center">
              <Icon name={icon()} pixelSize={20} class="text-muted-foreground" />
            </View>
          )}
        </If>
        <View class="min-w-0 flex-1 gap-0.5">
          <Text class="text-sm font-medium text-foreground">{props.title}</Text>
          <If when={props.description}>
            {(d) => <Text class="text-xs text-muted-foreground">{d()}</Text>}
          </If>
        </View>
        <If when={props.trailing}>
          <View class="shrink-0">{props.trailing}</View>
        </If>
      </View>
      <If when={props.children || (props.unreported && src.loaded())}>
        <View class="gap-2">
          {props.children}
          <If when={props.unreported && src.loaded()}>
            <Text class="text-xs text-muted-foreground">{t("setting.unreported")}</Text>
          </If>
        </View>
      </If>
      <WriteStatus cap={props.cap} />
    </View>
  );
}

export { isPending };
