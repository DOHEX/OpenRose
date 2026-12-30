import { View } from "nsh";
import { t } from "nsh/i18n";
import { Icon, SwitchPreference } from "nsh-miuix";
import { chooseProblemPrompt, problemPromptOn } from "../../state/report";
import { Section } from "../../ui";

/** The 反馈 card: whether a setting that did not take offers to report it (`report.ts`). */
export function FeedbackControl() {
  return (
    <Section title={t("feedback.title")} testID="feedback">
      <SwitchPreference
        testID="feedback-prompt"
        title={t("feedback.prompt")}
        summary={t(problemPromptOn() ? "feedback.promptOn" : "feedback.promptOff")}
        startAction={
          <View class="size-6 items-center justify-center">
            <Icon name="Error1" pixelSize={20} class="text-muted-foreground" />
          </View>
        }
        checked={problemPromptOn()}
        accessibilityLabel={t("feedback.prompt")}
        onChange={({ checked }) => chooseProblemPrompt(checked)}
      />
    </Section>
  );
}
