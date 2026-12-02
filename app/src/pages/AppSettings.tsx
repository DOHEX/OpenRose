import { appInfo, locale, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Card, CardContent, CardHeader, CardTitle, Separator } from "shadcn-nsh";
import { Choice } from "../components/Choice";
import { HandoffControl } from "../components/HandoffControl";
import { NotifyControl } from "../components/NotifyControl";
import { chooseLanguage, languages, type Language } from "../i18n";
import { AppIcon, Page } from "../ui";

/** App-wide settings: language, Android notification/background controls, and about info. */
export function AppSettings() {
  return (
    <Page testID="settings">
      <Card testID="settings-language">
        <CardHeader>
          <CardTitle>{t("language.title")}</CardTitle>
        </CardHeader>
        <CardContent>
          <Choice
            options={languages.map((lang) => ({ value: lang, label: t("language.name", { locale: lang }) }))}
            value={locale() as Language}
            accessibilityLabel={t("language.title")}
            placeholder={t("choice.placeholder")}
            testID="language-choice"
            onChange={chooseLanguage}
          />
        </CardContent>
      </Card>
      <NotifyControl />
      <HandoffControl />
      <Card testID="about">
        <CardHeader>
          <CardTitle>{t("about.title")}</CardTitle>
        </CardHeader>
        <CardContent class="gap-3">
          <View class="flex-row items-center gap-3">
            <View class="size-6 items-center justify-center">
              <AppIcon name="headphones" size="md" tone="primary" />
            </View>
            <View class="min-w-0 flex-1 gap-0.5">
              <Text class="text-sm font-medium text-foreground">{t("app.name")}</Text>
              <Text class="text-xs text-muted-foreground">{t("about.description")}</Text>
            </View>
          </View>
          <Separator />
          <View class="flex-row items-center justify-between gap-3">
            <Text class="text-sm text-foreground">{t("about.version")}</Text>
            <Text class="text-sm tabular-nums text-muted-foreground">{appInfo().version ?? "—"}</Text>
          </View>
        </CardContent>
      </Card>
    </Page>
  );
}
