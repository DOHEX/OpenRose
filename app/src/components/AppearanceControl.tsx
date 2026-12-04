import { platform, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Card, CardContent, CardHeader, CardTitle, Separator, Switch } from "shadcn-nsh";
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
import { AppIcon } from "../ui";
import { Choice } from "./Choice";

/**
 * The appearance settings: the color mode (the system's, light or dark), and on Android the bottom tab bar's look
 * (floating or docked) and, where Android blurs (API 31+), whether the bar is translucent over a blur. iOS keeps the
 * system's tab bar and the desktops a docked one, so those rows are Android's alone.
 */
export function AppearanceControl() {
  return (
    <Card testID="appearance">
      <CardHeader>
        <CardTitle>{t("appearance.title")}</CardTitle>
      </CardHeader>
      <CardContent class="gap-3">
        <View class="gap-2.5">
          <View class="flex-row items-center gap-3">
            <View class="size-6 items-center justify-center">
              <AppIcon name="contrast" size="md" tone="muted" />
            </View>
            <Text class="min-w-0 flex-1 text-sm font-medium text-foreground">{t("appearance.colorMode")}</Text>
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
          <Separator />
          <View class="gap-2.5" testID="tab-bar-style">
            <View class="flex-row items-center gap-3">
              <View class="size-6 items-center justify-center">
                <AppIcon name="panel-bottom" size="md" tone="muted" />
              </View>
              <Text class="min-w-0 flex-1 text-sm font-medium text-foreground">{t("appearance.tabBar")}</Text>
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
          <If when={tabBarBlurAvailable}>
            <Separator />
            <View class="flex-row items-center gap-3" testID="tab-bar-blur">
              <View class="size-6 items-center justify-center">
                <AppIcon name="blend" size="md" tone="muted" />
              </View>
              <View class="min-w-0 flex-1 gap-0.5">
                <Text class="text-sm font-medium text-foreground">{t("appearance.tabBarBlur")}</Text>
                <Text class="text-xs text-muted-foreground">{t("appearance.tabBarBlur.hint")}</Text>
              </View>
              <Switch
                checked={tabBarBlur()}
                accessibilityLabel={t("appearance.tabBarBlur")}
                testID="tab-bar-blur-switch"
                onChange={({ checked }) => chooseTabBarBlur(checked)}
              />
            </View>
          </If>
        </If>
      </CardContent>
    </Card>
  );
}
