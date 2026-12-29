import { appInfo, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Info, Languages } from "nsh-icon-lucide";
import { ArrowPreference, DropdownPreference } from "nsh-miuix";
import { AppearanceControl } from "../components/AppearanceControl";
import { FeedbackControl } from "../components/FeedbackControl";
import { HandoffControl } from "../components/HandoffControl";
import { NotifyControl } from "../components/NotifyControl";
import { UpdateControl } from "../components/UpdateControl";
import { chooseLanguage, languageChoice, languageChoices, languages } from "../i18n";
import { pushSettings } from "../nav";
import { Page, Section } from "../ui";

/** App-wide settings: appearance, language, Android notification/background controls, handoff, feedback, updates, and about info. */
export function AppSettings() {
  const items = () => [
    { value: "system", title: t("language.system") },
    ...languages.map((lang) => ({ value: lang, title: t("language.name", { locale: lang }) })),
  ];
  return (
    <Page testID="settings">
      <AppearanceControl />
      <Section testID="settings-language" padded={false}>
        <DropdownPreference
          testID="language-choice"
          title={t("language.title")}
          items={items()}
          value={languageChoice()}
          placeholder={t("choice.placeholder")}
          accessibilityLabel={t("language.title")}
          startAction={
            <View class="size-6 items-center justify-center">
              <Icon icon={Languages} size={20} class="text-muted-foreground" />
            </View>
          }
          onChange={({ value }) => {
            const picked = languageChoices.find((choice) => choice === value);
            if (picked) chooseLanguage(picked);
          }}
        />
      </Section>
      <NotifyControl />
      <HandoffControl />
      <FeedbackControl />
      <UpdateControl />
      <Section testID="about" padded={false}>
        <ArrowPreference
          testID="settings-about"
          title={t("about.title")}
          endText={appInfo().version ?? "—"}
          startAction={
            <View class="size-6 items-center justify-center">
              <Icon icon={Info} size={20} class="text-muted-foreground" />
            </View>
          }
          onPress={() => pushSettings({ id: "about" })}
        />
      </Section>
    </Page>
  );
}
