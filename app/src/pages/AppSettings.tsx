import { appInfo, Text } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { ChevronRight, Info, Languages } from "nsh-icon-lucide";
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
import { UpdateControl } from "../components/UpdateControl";
import { chooseLanguage, languageChoice, languageChoices, languages } from "../i18n";
import { pushSettings } from "../nav";
import { cardRow, Page } from "../ui";

/** App-wide settings: appearance, language, Android notification/background controls, handoff, feedback, updates, and about info. */
export function AppSettings() {
  return (
    <Page testID="settings">
      <AppearanceControl />
      <Card testID="settings-language">
        <CardContent>
          <Item size="sm" style={cardRow}>
            <ItemMedia class="size-6">
              <Icon icon={Languages} size={20} class="text-muted-foreground" />
            </ItemMedia>
            <ItemContent>
              <ItemTitle>{t("language.title")}</ItemTitle>
            </ItemContent>
            <ItemActions>
              <Select
                value={languageChoice()}
                placeholder={t("choice.placeholder")}
                onValueChange={(value) => {
                  const picked = languageChoices.find((choice) => choice === value);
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
                  <SelectItem value="system">{t("language.system")}</SelectItem>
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
      <FeedbackControl />
      <UpdateControl />
      <Card testID="about">
        <CardContent>
          <Pressable
            testID="settings-about"
            class="-mx-2 rounded-(--radius) px-2 py-1.5"
            onPress={() => pushSettings({ id: "about" })}
          >
            <Item size="sm" style={cardRow} selectable={false}>
              <ItemMedia class="size-6">
                <Icon icon={Info} size={20} class="text-muted-foreground" />
              </ItemMedia>
              <ItemContent>
                <ItemTitle>{t("about.title")}</ItemTitle>
              </ItemContent>
              <ItemActions>
                <Text class="text-sm tabular-nums text-muted-foreground">{appInfo().version ?? "—"}</Text>
                <Icon icon={ChevronRight} class="text-muted-foreground" />
              </ItemActions>
            </Item>
          </Pressable>
        </CardContent>
      </Card>
    </Page>
  );
}
