import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Card, CardContent, CardHeader, CardTitle, Switch } from "shadcn-nsh";
import { chooseProblemPrompt, problemPromptOn } from "../report";
import { AppIcon } from "../ui";

/** The 反馈 card: whether a setting that did not take offers to report it (`report.ts`). */
export function FeedbackControl() {
  return (
    <Card testID="feedback">
      <CardHeader>
        <CardTitle>{t("feedback.title")}</CardTitle>
      </CardHeader>
      <CardContent>
        <View class="flex-row items-center gap-3">
          <View class="size-6 items-center justify-center">
            <AppIcon name="alert" size="md" tone="muted" />
          </View>
          <View class="min-w-0 flex-1 gap-0.5">
            <Text class="text-sm font-medium text-foreground">{t("feedback.prompt")}</Text>
            <Text class="text-xs text-muted-foreground">
              {t(problemPromptOn() ? "feedback.promptOn" : "feedback.promptOff")}
            </Text>
          </View>
          <Switch
            checked={problemPromptOn()}
            accessibilityLabel={t("feedback.prompt")}
            testID="feedback-prompt"
            onChange={({ checked }) => chooseProblemPrompt(checked)}
          />
        </View>
      </CardContent>
    </Card>
  );
}
