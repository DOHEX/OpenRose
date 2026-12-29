import { View } from "nsh";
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
import { PreferenceChoice } from "../../components/Choice";

/**
 * The appearance settings: the color mode (the system's, light or dark), the compact bottom tab bar's look (floating
 * OS4 capsule or docked full-width bar), and — where the host supports backdrop blur — global frosted glass blur.
 */
export function AppearanceControl() {
  return (
    <Section title={t("appearance.title")} testID="appearance">
      <PreferenceChoice
        icon="LightDarkMode"
        title={t("appearance.colorMode")}
        options={colorModes.map((value) => ({ value, label: t(`appearance.colorMode.${value}`) }))}
        value={colorMode()}
        placeholder={t("choice.placeholder")}
        testID="color-mode-choice"
        onChange={chooseColorMode}
      />
      <HorizontalDivider />
      <PreferenceChoice
        icon="BottomSplitScreen1"
        title={t("appearance.tabBar")}
        options={tabBarStyles.map((value) => ({ value, label: t(`appearance.tabBar.${value}`) }))}
        value={tabBarStyle()}
        placeholder={t("choice.placeholder")}
        rowTestID="tab-bar-style"
        testID="tab-bar-style-choice"
        onChange={chooseTabBarStyle}
      />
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
