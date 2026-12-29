import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { HorizontalDivider, Icon, SwitchPreference } from "nsh-miuix";
import {
  blur,
  blurAvailable,
  chooseBlur,
  chooseColorMode,
  chooseTabBarStyle,
  colorMode,
  colorModes,
  tabBarStyle,
  tabBarStyles,
} from "../../state/appearance";
import { Section } from "../../ui";
import { Choice } from "../../components/Choice";

/**
 * The appearance settings: the color mode (the system's, light or dark), the compact bottom tab bar's look (floating
 * OS4 capsule or docked full-width bar), and — where the host supports backdrop blur — global frosted glass blur.
 */
export function AppearanceControl() {
  return (
    <Section title={t("appearance.title")} testID="appearance">
      <View class="gap-2.5 px-4 py-3.5">
        <View class="flex-row items-center gap-3">
          <View class="size-6 items-center justify-center">
            <Icon name="LightDarkMode" pixelSize={20} class="text-muted-foreground" />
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
      <HorizontalDivider />
      <View class="gap-2.5 px-4 py-3.5" testID="tab-bar-style">
        <View class="flex-row items-center gap-3">
          <View class="size-6 items-center justify-center">
            <Icon name="BottomSplitScreen1" pixelSize={20} class="text-muted-foreground" />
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
      <If when={blurAvailable}>
        <HorizontalDivider />
        <View testID="appearance-blur">
          <SwitchPreference
            testID="appearance-blur-switch"
            title={t("appearance.blur")}
            summary={t("appearance.blur.hint")}
            startAction={
              <View class="size-6 items-center justify-center">
                <Icon name="CinematicEffect" pixelSize={20} class="text-muted-foreground" />
              </View>
            }
            checked={blur()}
            accessibilityLabel={t("appearance.blur")}
            onChange={({ checked }) => chooseBlur(checked)}
          />
        </View>
      </If>
    </Section>
  );
}
