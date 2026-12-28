import { platform, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Blend, Contrast, PanelBottom } from "nsh-icon-lucide";
import {
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemMedia,
  ItemTitle,
  Separator,
  Switch,
} from "shadcn-nsh";
import {
  barBlur,
  barBlurAvailable,
  chooseBarBlur,
  chooseColorMode,
  chooseTabBarStyle,
  colorMode,
  colorModes,
  tabBarStyle,
  tabBarStyles,
} from "../appearance";
import { cardRow } from "../ui";
import { Choice } from "./Choice";

/**
 * The appearance settings: the color mode (the system's, light or dark), and on Android the bottom tab bar's look
 * (floating or docked) and, from API 31 where Android draws `backdropFilter`, a shared switch for top and bottom bar
 * frosted blur. iOS keeps the system's tab bar and the desktops a docked one, so those rows are Android's alone.
 */
export function AppearanceControl() {
  return (
    <Card testID="appearance">
      <CardHeader>
        <CardTitle>{t("appearance.title")}</CardTitle>
      </CardHeader>
      <CardContent class="gap-3">
        <View class="gap-2.5">
          <Item size="sm" style={cardRow}>
            <ItemMedia class="size-6">
              <Icon icon={Contrast} size={20} class="text-muted-foreground" />
            </ItemMedia>
            <ItemContent>
              <ItemTitle>{t("appearance.colorMode")}</ItemTitle>
            </ItemContent>
          </Item>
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
            <Item size="sm" style={cardRow}>
              <ItemMedia class="size-6">
                <Icon icon={PanelBottom} size={20} class="text-muted-foreground" />
              </ItemMedia>
              <ItemContent>
                <ItemTitle>{t("appearance.tabBar")}</ItemTitle>
              </ItemContent>
            </Item>
            <Choice
              options={tabBarStyles.map((value) => ({ value, label: t(`appearance.tabBar.${value}`) }))}
              value={tabBarStyle()}
              accessibilityLabel={t("appearance.tabBar")}
              placeholder={t("choice.placeholder")}
              testID="tab-bar-style-choice"
              onChange={chooseTabBarStyle}
            />
          </View>
          <If when={barBlurAvailable}>
            <Separator />
            <Item size="sm" style={cardRow} testID="bar-blur">
              <ItemMedia class="size-6">
                <Icon icon={Blend} size={20} class="text-muted-foreground" />
              </ItemMedia>
              <ItemContent>
                <ItemTitle>{t("appearance.barBlur")}</ItemTitle>
                <ItemDescription>{t("appearance.barBlur.hint")}</ItemDescription>
              </ItemContent>
              <ItemActions>
                <Switch
                  checked={barBlur()}
                  accessibilityLabel={t("appearance.barBlur")}
                  testID="bar-blur-switch"
                  onCheckedChange={(checked) => chooseBarBlur(checked)}
                />
              </ItemActions>
            </Item>
          </If>
        </If>
      </CardContent>
    </Card>
  );
}
