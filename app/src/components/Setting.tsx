import { computed, View, type JSX } from "nsh";
import { t } from "nsh/i18n";
import { BasicComponent, DropdownPreference, SwitchPreference } from "nsh-miuix";
import type { Cap } from "openrose";
import { useSource } from "../rose/source";
import { isPending, progress } from "../rose/store";
import { Choice, type ChoiceOption } from "./Choice";
import { SettingIcon, WriteStatus } from "./WriteStatus";

/** True while the session can take writes: the device answered at least once. */
export const canWrite = computed(() => progress() === "connected" || progress() === "loaded");

/** Combines a setting's description with the unreported notice inside the preference row's own summary. */
export function summaryWithUnreported(description: string | undefined, unreported: boolean): string | undefined {
  if (!unreported) return description;
  const note = t("setting.unreported");
  return description ? `${description} · ${note}` : note;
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

/** Flush Miuix device setting: `BasicComponent` header row with morphing status icon, control body, and error callout. */
export function Setting(props: SettingProps) {
  const src = useSource();
  return (
    <View testID={props.testID ?? `setting-${props.cap}`}>
      <BasicComponent
        interactive={false}
        title={props.title}
        summary={summaryWithUnreported(props.description, Boolean(props.unreported && src.loaded()))}
        startAction={props.icon ? <SettingIcon cap={props.cap} icon={props.icon} /> : undefined}
        endAction={props.trailing}
      />
      <If when={props.children}>
        <View class="px-4 pb-3.5">{props.children}</View>
      </If>
      <WriteStatus cap={props.cap} />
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

/** Flush Miuix `SwitchPreference` backed by a device capability, with morphing status icon and error callout. */
export function SettingSwitch(props: SettingSwitchProps) {
  const src = useSource();
  return (
    <View testID={`setting-${props.cap}`}>
      <SwitchPreference
        testID={props.testID}
        title={props.title}
        summary={summaryWithUnreported(props.description, Boolean(props.unreported && src.loaded()))}
        startAction={props.icon ? <SettingIcon cap={props.cap} icon={props.icon} /> : undefined}
        checked={props.checked}
        disabled={props.disabled}
        accessibilityLabel={props.title}
        onChange={({ checked }) => props.onChange(checked)}
      />
      <WriteStatus cap={props.cap} />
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
 * `BasicComponent` header + `TabRow` for up to four options, with morphing status icon and error callout.
 */
export function SettingChoice<V extends string | number>(props: SettingChoiceProps<V>) {
  const src = useSource();
  const isUnreported = () => Boolean(props.unreported && src.loaded());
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
            placeholder={isUnreported() ? t("setting.unreportedShort") : props.placeholder}
            disabled={props.disabled}
            accessibilityLabel={props.title}
            startAction={props.icon ? <SettingIcon cap={props.cap} icon={props.icon} /> : undefined}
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
          summary={summaryWithUnreported(props.description, isUnreported())}
          startAction={props.icon ? <SettingIcon cap={props.cap} icon={props.icon} /> : undefined}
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
      <WriteStatus cap={props.cap} />
    </View>
  );
}

export { isPending };
