import { appInfo, locale, platform, Text } from "nsh";
import { t } from "nsh/i18n";
import {
  Card,
  CardContent,
  Item,
  ItemActions,
  ItemContent,
  ItemMedia,
  ItemTitle,
  Pressable,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "shadcn-nsh";
import { AppearanceControl } from "../components/AppearanceControl";
import { FeedbackControl } from "../components/FeedbackControl";
import { HandoffControl } from "../components/HandoffControl";
import { NotifyControl } from "../components/NotifyControl";
import { ScopeControl } from "../components/ScopeControl";
import { chooseLanguage, languages } from "../i18n";
import { pushSettings } from "../nav";
import { AppIcon, cardRow, Page } from "../ui";

/** App-wide settings: appearance, language, Android notification/background controls, handoff, the LSPosed scope (Android), feedback, and about info. */
export function AppSettings() {
  return (
    <Page testID="settings">
      <AppearanceControl />
      <Card testID="settings-language">
        <CardContent>
          <Item size="sm" style={cardRow}>
            <ItemMedia class="size-6">
              <AppIcon name="languages" size="md" tone="muted" />
            </ItemMedia>
            <ItemContent>
              <ItemTitle>{t("language.title")}</ItemTitle>
            </ItemContent>
            <ItemActions>
              <Select
                value={locale()}
                placeholder={t("choice.placeholder")}
                onChange={({ value }) => {
                  const picked = languages.find((lang) => lang === value);
                  if (picked) chooseLanguage(picked);
                }}
              >
                <SelectTrigger
                  testID="language-choice"
                  accessibilityLabel={t("language.title")}
                  style={{ minWidth: 140 }}
                >
                  <SelectValue placeholder={t("choice.placeholder")} />
                </SelectTrigger>
                <SelectContent>
                  <Each of={languages} key={(lang) => lang}>
                    {(lang) => <SelectItem value={lang()}>{t("language.name", { locale: lang() })}</SelectItem>}
                  </Each>
                </SelectContent>
              </Select>
            </ItemActions>
          </Item>
        </CardContent>
      </Card>
      <NotifyControl />
      <HandoffControl />
      <If when={platform.os === "android"}>
        <ScopeControl />
      </If>
      <FeedbackControl />
      <Card testID="about">
        <CardContent>
          <Pressable
            testID="settings-about"
            class="-mx-2 rounded-(--radius) px-2 py-1.5"
            onPress={() => pushSettings({ id: "about" })}
          >
            <Item size="sm" style={cardRow} selectable={false}>
              <ItemMedia class="size-6">
                <AppIcon name="info" size="md" tone="muted" />
              </ItemMedia>
              <ItemContent>
                <ItemTitle>{t("about.title")}</ItemTitle>
              </ItemContent>
              <ItemActions>
                <Text class="text-sm tabular-nums text-muted-foreground">{appInfo().version ?? "—"}</Text>
                <AppIcon name="chevron-right" size="sm" tone="muted" />
              </ItemActions>
            </Item>
          </Pressable>
        </CardContent>
      </Card>
    </Page>
  );
}
