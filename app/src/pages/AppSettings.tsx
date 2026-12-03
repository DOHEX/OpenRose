import { appInfo, locale, Text, View } from "nsh";
import { t } from "nsh/i18n";
import {
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Separator,
} from "shadcn-nsh";
import { HandoffControl } from "../components/HandoffControl";
import { NotifyControl } from "../components/NotifyControl";
import { chooseLanguage, languages } from "../i18n";
import { AppIcon, Page } from "../ui";

/** App-wide settings: language, Android notification/background controls, and about info. */
export function AppSettings() {
  return (
    <Page testID="settings">
      <Card testID="settings-language">
        <CardContent>
          <View class="flex-row items-center gap-3">
            <View class="size-6 items-center justify-center">
              <AppIcon name="languages" size="md" tone="muted" />
            </View>
            <Text class="min-w-0 flex-1 text-sm font-medium text-foreground">{t("language.title")}</Text>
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
          </View>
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
