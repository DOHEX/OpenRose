import { platform, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Blend, Contrast, PanelBottom } from "nsh-icon-lucide";
import { HorizontalDivider, SwitchPreference } from "nsh-miuix";
import {
  chooseColorMode,
  chooseTabBarBlur,
  chooseTabBarStyle,
  colorMode,
  colorModes,
  tabBarBlur,
  tabBarBlurAvailable,
  tabBarStyle,
  tabBarStyles,
} from "../appearance";
import { Section } from "../ui";
import { Choice } from "./Choice";

/**
 * The appearance settings: the color mode (the system's, light or dark), and on Android the bottom tab bar's look
 * (floating or docked) and, where Android draws frosted glass (API 33+), whether the bar wears OS4 glass. iOS keeps
 * the system's tab bar and desktops a docked one, so those rows are Android's alone.
 */
export function AppearanceControl() {
  return (
    <Section title={t("appearance.title")} testID="appearance" padded={false}>
      <View class="gap-2.5 px-4 py-3.5">
        <View class="flex-row items-center gap-3">
          <View class="size-6 items-center justify-center">
            <Icon icon={Contrast} size={20} class="text-muted-foreground" />
          </View>
          <Text class="flex-1 text-base text-foreground">{t("appearance.colorMode")}</Text>
        </View>
        <Choice
          options={colorModes.map((value) => ({ value, label: t(`appearance.colorMode.${value}`) }))}
          value={colorMode()}
          accessibilityLabel={t("appearance.colorMode")}
          placeholder={t("choice.placeholder")}
          testID="color-mode-choice"
          onChange={chooseColorMode}
        />
      </View>
      <If when={platform.os === "android"}>
        <HorizontalDivider />
        <View class="gap-2.5 px-4 py-3.5" testID="tab-bar-style">
          <View class="flex-row items-center gap-3">
            <View class="size-6 items-center justify-center">
              <Icon icon={PanelBottom} size={20} class="text-muted-foreground" />
            </View>
            <Text class="flex-1 text-base text-foreground">{t("appearance.tabBar")}</Text>
          </View>
          <Choice
            options={tabBarStyles.map((value) => ({ value, label: t(`appearance.tabBar.${value}`) }))}
            value={tabBarStyle()}
            accessibilityLabel={t("appearance.tabBar")}
            placeholder={t("choice.placeholder")}
            testID="tab-bar-style-choice"
            onChange={chooseTabBarStyle}
          />
        </View>
        <If when={tabBarBlurAvailable && tabBarStyle() === "floating"}>
          <HorizontalDivider />
          <View testID="tab-bar-blur">
            <SwitchPreference
              testID="tab-bar-blur-switch"
              title={t("appearance.tabBarBlur")}
              summary={t("appearance.tabBarBlur.hint")}
              startAction={
                <View class="size-6 items-center justify-center">
                  <Icon icon={Blend} size={20} class="text-muted-foreground" />
                </View>
              }
              checked={tabBarBlur()}
              accessibilityLabel={t("appearance.tabBarBlur")}
              onChange={({ checked }) => chooseTabBarBlur(checked)}
            />
          </View>
        </If>
      </If>
    </Section>
  );
}
