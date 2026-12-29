import { computed, Text, View, type JSX } from "nsh";
import { t } from "nsh/i18n";
import { BasicComponent, DropdownPreference, Icon, SwitchPreference } from "nsh-miuix";
import type { Cap } from "openrose";
import { useSource } from "../rose/source";
import { isPending, progress } from "../rose/store";
import { Choice, type ChoiceOption } from "./Choice";
import { WriteStatus } from "./WriteStatus";

/** True while the session can take writes: the device answered at least once. */
export const canWrite = computed(() => progress() === "connected" || progress() === "loaded");

function iconSlot(name: string | undefined) {
  return name ? (
    <View class="size-6 items-center justify-center">
      <Icon name={name} pixelSize={20} class="text-muted-foreground" />
    </View>
  ) : undefined;
}

function SettingFooter(props: { cap: Cap; unreported?: boolean }) {
  const src = useSource();
  const visible = () =>
    (props.unreported && src.loaded()) || src.writeOf(props.cap) != null || src.isPending(props.cap);
  return (
    <If when={visible()}>
      <View class="gap-2 px-4 pb-3.5">
        <If when={props.unreported && src.loaded()}>
          <Text class="text-xs text-muted-foreground">{t("setting.unreported")}</Text>
        </If>
        <WriteStatus cap={props.cap} />
      </View>
    </If>
  );
}

export interface SettingProps {
  /** The capability the row controls: pending state and outcomes follow it. */
  cap: Cap;
  icon?: string;
  title: string;
  description?: string;
  /** The end lane: a badge or trailing control. */
  trailing?: JSX.Element;
  /** The device has not reported this value (shown once loading is over). */
  unreported?: boolean;
  testID?: string;
  /** The control under the header row. */
  children?: JSX.Element;
}

/** Flush Miuix device setting: `BasicComponent` header row, optional control body, unreported note, and write status. */
export function Setting(props: SettingProps) {
  return (
    <View testID={props.testID ?? `setting-${props.cap}`}>
      <BasicComponent
        interactive={false}
        title={props.title}
        summary={props.description}
        startAction={iconSlot(props.icon)}
        endAction={props.trailing}
      />
      <If when={props.children}>
        <View class="px-4 pb-3.5">{props.children}</View>
      </If>
      <SettingFooter cap={props.cap} unreported={props.unreported} />
    </View>
  );
}

export interface SettingSwitchProps {
  cap: Cap;
  icon?: string;
  title: string;
  description?: string;
  checked: boolean;
  unreported?: boolean;
  disabled?: boolean;
  testID?: string;
  onChange: (checked: boolean) => void;
}

/** Flush Miuix `SwitchPreference` backed by a device capability, with unreported note and write status below. */
export function SettingSwitch(props: SettingSwitchProps) {
  return (
    <View testID={`setting-${props.cap}`}>
      <SwitchPreference
        testID={props.testID}
        title={props.title}
        summary={props.description}
        startAction={iconSlot(props.icon)}
        checked={props.checked}
        disabled={props.disabled}
        accessibilityLabel={props.title}
        onChange={({ checked }) => props.onChange(checked)}
      />
      <SettingFooter cap={props.cap} unreported={props.unreported} />
    </View>
  );
}

export interface SettingChoiceProps<V extends string | number> {
  cap: Cap;
  icon?: string;
  title: string;
  description?: string;
  options: ChoiceOption<V>[];
  value: V | null | undefined;
  placeholder: string;
  unreported?: boolean;
  disabled?: boolean;
  rowTestID?: string;
  testID?: string;
  onChange: (value: V) => void;
}

/**
 * Flush Miuix choice backed by a device capability: `DropdownPreference` for more than four options, or
 * `BasicComponent` header + `TabRow` for up to four options, followed by unreported note and write status.
 */
export function SettingChoice<V extends string | number>(props: SettingChoiceProps<V>) {
  return (
    <View testID={props.rowTestID ?? `setting-${props.cap}`}>
      <If
        when={props.options.length <= 4}
        else={
          <DropdownPreference
            testID={props.testID}
            title={props.title}
            summary={props.description}
            items={props.options.map((o) => ({ value: String(o.value), title: o.label }))}
            value={props.value == null ? null : String(props.value)}
            placeholder={props.placeholder}
            disabled={props.disabled}
            accessibilityLabel={props.title}
            startAction={iconSlot(props.icon)}
            onChange={({ value }) => {
              const picked = props.options.find((o) => String(o.value) === value);
              if (picked) props.onChange(picked.value);
            }}
          />
        }
      >
        <BasicComponent
          interactive={false}
          title={props.title}
          summary={props.description}
          startAction={iconSlot(props.icon)}
        />
        <View class="px-4 pb-3.5">
          <Choice
            options={props.options}
            value={props.value}
            accessibilityLabel={props.title}
            placeholder={props.placeholder}
            disabled={props.disabled}
            testID={props.testID}
            onChange={props.onChange}
          />
        </View>
      </If>
      <SettingFooter cap={props.cap} unreported={props.unreported} />
    </View>
  );
}

export { isPending };
