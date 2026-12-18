import { appInfo, signal, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { CircleArrowDown, GitBranch, RefreshCw } from "nsh-icon-lucide";
import {
  Button,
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
  checkForUpdate,
  checking,
  chooseUpdateChannel,
  chooseUpdateCheck,
  lastCheck,
  openOffer,
  updateChannel,
  updateCheckOn,
  updateOffer,
} from "../update";
import { channels } from "../version";
import { cardRow } from "../ui";
import { Choice } from "./Choice";

/**
 * The 更新 card (`update.ts`): whether the app checks at launch, the channel it follows, and the newest release found
 * with the way to its page, or a button that checks now.
 */
export function UpdateControl() {
  const copied = signal(false);
  const status = () => {
    if (checking()) return t("update.checking");
    if (copied()) return t("update.copied");
    if (updateOffer()) return t(`update.channelNote.${updateOffer()!.channel}`);
    if (lastCheck() === "upToDate") return t("update.upToDate");
    if (lastCheck() === "failed") return t("update.failed");
    return t(updateCheckOn() ? "update.autoOn" : "update.autoOff");
  };
  return (
    <Card testID="update">
      <CardHeader>
        <CardTitle>{t("update.title")}</CardTitle>
      </CardHeader>
      <CardContent class="gap-3">
        <Item size="sm" style={cardRow}>
          <ItemMedia class="size-6">
            <Icon icon={RefreshCw} size={20} class="text-muted-foreground" />
          </ItemMedia>
          <ItemContent>
            <ItemTitle>{t("update.auto")}</ItemTitle>
            <ItemDescription>{t(updateCheckOn() ? "update.autoHint" : "update.autoOffHint")}</ItemDescription>
          </ItemContent>
          <ItemActions>
            <Switch
              checked={updateCheckOn()}
              accessibilityLabel={t("update.auto")}
              testID="update-auto"
              onCheckedChange={chooseUpdateCheck}
            />
          </ItemActions>
        </Item>
        <Separator />
        <View class="gap-2.5">
          <Item size="sm" style={cardRow}>
            <ItemMedia class="size-6">
              <Icon icon={GitBranch} size={20} class="text-muted-foreground" />
            </ItemMedia>
            <ItemContent>
              <ItemTitle>{t("update.channel")}</ItemTitle>
              <ItemDescription>{t(`update.channelHint.${updateChannel()}`)}</ItemDescription>
            </ItemContent>
          </Item>
          <Choice
            options={channels.map((value) => ({ value, label: t(`update.channel.${value}`) }))}
            value={updateChannel()}
            accessibilityLabel={t("update.channel")}
            placeholder={t("choice.placeholder")}
            testID="update-channel"
            onChange={chooseUpdateChannel}
          />
        </View>
        <Separator />
        <Item size="sm" style={cardRow} testID="update-status">
          <ItemMedia class="size-6">
            <Icon
              icon={CircleArrowDown}
              size={20}
              class={updateOffer() ? "text-primary" : "text-muted-foreground"}
            />
          </ItemMedia>
          <ItemContent>
            <ItemTitle>
              {updateOffer()
                ? t("update.available", { version: updateOffer()!.version })
                : t("update.current", { version: appInfo().version ?? "—" })}
            </ItemTitle>
            <ItemDescription>{status()}</ItemDescription>
          </ItemContent>
          <ItemActions>
            <If
              when={!!updateOffer()}
              else={
                <Button
                  size="sm"
                  variant="outline"
                  pending={checking()}
                  testID="update-check"
                  onPress={() => {
                    copied.set(false);
                    void checkForUpdate();
                  }}
                >
                  {t("update.check")}
                </Button>
              }
            >
              <Button
                size="sm"
                testID="update-open"
                onPress={() => void openOffer().then((result) => copied.set(result === "copied"))}
              >
                {t("update.open")}
              </Button>
            </If>
          </ItemActions>
        </Item>
      </CardContent>
    </Card>
  );
}
