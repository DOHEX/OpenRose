import { t } from "nsh/i18n";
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
  Switch,
} from "shadcn-nsh";
import { chooseProblemPrompt, problemPromptOn } from "../report";
import { AppIcon, cardRow } from "../ui";

/** The 反馈 card: whether a setting that did not take offers to report it (`report.ts`). */
export function FeedbackControl() {
  return (
    <Card testID="feedback">
      <CardHeader>
        <CardTitle>{t("feedback.title")}</CardTitle>
      </CardHeader>
      <CardContent>
        <Item size="sm" style={cardRow}>
          <ItemMedia class="size-6">
            <AppIcon name="alert" size="md" tone="muted" />
          </ItemMedia>
          <ItemContent>
            <ItemTitle>{t("feedback.prompt")}</ItemTitle>
            <ItemDescription>{t(problemPromptOn() ? "feedback.promptOn" : "feedback.promptOff")}</ItemDescription>
          </ItemContent>
          <ItemActions>
            <Switch
              checked={problemPromptOn()}
              accessibilityLabel={t("feedback.prompt")}
              testID="feedback-prompt"
              onCheckedChange={(checked) => chooseProblemPrompt(checked)}
            />
          </ItemActions>
        </Item>
      </CardContent>
    </Card>
  );
}
