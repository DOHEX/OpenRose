import { createMotion, LayoutAnimation, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { ChevronRight, CircleX, Link, Plus, X } from "nsh-icon-lucide";
import type { PeerView } from "openrose";
import {
  Alert,
  AlertTitle,
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  IconButton,
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemMedia,
  ItemTitle,
  Pressable,
  Separator,
} from "shadcn-nsh";
import { colors } from "shadcn-nsh/theme";
import { pushSettings } from "../nav";
import { peerStatusLine } from "../rose/handoff";
import { handoffForget, state } from "../rose/store";
import { cardRow, confirm, motion } from "../ui";

function PeerRow(props: { peer: () => PeerView; status: () => string; onRemove: (peer: PeerView) => void }) {
  const entrance = createMotion({ enter: motion.enter.row(0) });
  return (
    <Item size="sm" style={[cardRow, entrance.style]} testID={`handoff-peer-${props.peer().id}`}>
      <ItemMedia class="size-6">
        <Icon icon={Link} class="text-muted-foreground" />
      </ItemMedia>
      <ItemContent>
        {/* An offline device's name is muted too. */}
        <ItemTitle style={props.peer().online ? undefined : { color: colors.mutedForeground }}>{props.peer().name}</ItemTitle>
        <ItemDescription testID={`handoff-peer-status-${props.peer().id}`}>{props.status()}</ItemDescription>
      </ItemContent>
      <ItemActions>
        <IconButton
          variant="ghost"
          size="sm"
          testID={`handoff-remove-${props.peer().id}`}
          accessibilityLabel={t("handoff.removeLabel", { name: props.peer().name })}
          onPress={() => props.onRemove(props.peer())}
        >
          <Icon icon={X} class="text-muted-foreground" />
        </IconButton>
      </ItemActions>
    </Item>
  );
}

function RemoveError() {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style}>
      <Alert variant="destructive" testID="handoff-remove-error">
        <Icon icon={CircleX} class="text-destructive" />
        <AlertTitle>{t("handoff.removeFailed")}</AlertTitle>
      </Alert>
    </View>
  );
}

/**
 * The handoff card in Settings: this device's name, paired devices (removable after confirmation),
 * and the entry to pair another device.
 */
export function HandoffControl() {
  const removeFailed = signal(false);
  const handoff = () => state().handoff ?? null;
  const peers = () => handoff()?.peers ?? [];

  const removePeer = async (peer: PeerView) => {
    removeFailed.set(false);
    const ok = await confirm({
      title: t("handoff.removeTitle", { name: peer.name }),
      description: t("handoff.removeBody"),
      confirmLabel: t("handoff.remove"),
      cancelLabel: t("cancel"),
    });
    if (!ok) return;
    LayoutAnimation.easeInEaseOut();
    const err = await handoffForget(peer.id);
    if (err) removeFailed.set(true);
  };

  return (
    <If when={handoff() != null}>
      <Card testID="settings-handoff">
        <CardHeader>
          <CardTitle>{t("handoff.title")}</CardTitle>
        </CardHeader>
        <CardContent class="gap-3">
          <If
            when={!handoff()?.error}
            else={
              <Alert variant="destructive" testID="handoff-unavailable">
                <Icon icon={CircleX} class="text-destructive" />
                <AlertTitle>{t("handoff.unavailable")}</AlertTitle>
              </Alert>
            }
          >
            <Item size="sm" style={cardRow}>
              <ItemContent>
                <ItemTitle>{t("handoff.thisDevice")}</ItemTitle>
              </ItemContent>
              <ItemActions>
                <Text testID="handoff-self-name" class="text-sm text-muted-foreground">
                  {handoff()?.name ?? ""}
                </Text>
              </ItemActions>
            </Item>
            <Separator />
            <If
              when={peers().length > 0}
              else={
                <Text testID="handoff-empty" class="text-xs text-muted-foreground">
                  {t("handoff.emptyHint")}
                </Text>
              }
            >
              <View class="gap-1" testID="handoff-peers">
                <Each of={peers()} key={(p) => p.id}>
                  {(peer, index) => (
                    <>
                      <If when={index() > 0}>
                        <Separator />
                      </If>
                      <PeerRow
                        peer={peer}
                        status={() => peerStatusLine(peer(), handoff()!)}
                        onRemove={(p) => void removePeer(p)}
                      />
                    </>
                  )}
                </Each>
              </View>
            </If>
            <If when={removeFailed()}>
              <RemoveError />
            </If>
            <Separator />
            <Pressable
              testID="handoff-add"
              class="-mx-2 rounded-(--radius) px-2 py-1.5"
              onPress={() => pushSettings({ id: "pair" })}
            >
              <Item size="sm" style={cardRow} selectable={false}>
                <ItemMedia class="size-6">
                  <Icon icon={Plus} class="text-primary" />
                </ItemMedia>
                <ItemContent>
                  <ItemTitle>{t("handoff.addDevice")}</ItemTitle>
                </ItemContent>
                <ItemActions>
                  <Icon icon={ChevronRight} class="text-muted-foreground" />
                </ItemActions>
              </Item>
            </Pressable>
          </If>
        </CardContent>
      </Card>
    </If>
  );
}
