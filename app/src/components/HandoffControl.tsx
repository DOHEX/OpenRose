import { createMotion, LayoutAnimation, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import type { PeerView } from "openrose";
import { Alert, AlertTitle, Card, CardContent, CardHeader, CardTitle, IconButton, Pressable, Separator } from "shadcn-nsh";
import { pushSettings } from "../nav";
import { peerStatusLine } from "../rose/handoff";
import { handoffForget, state } from "../rose/store";
import { AppIcon, confirm, motion } from "../ui";

function PeerRow(props: { peer: () => PeerView; status: () => string; onRemove: (peer: PeerView) => void }) {
  const entrance = createMotion({ enter: motion.enter.row(0) });
  return (
    <View
      style={entrance.style}
      testID={`handoff-peer-${props.peer().id}`}
      class="flex-row items-center gap-3 py-0.5"
    >
      <View class="size-6 items-center justify-center">
        <AppIcon name="link" size="sm" tone="muted" />
      </View>
      <View class="min-w-0 flex-1 gap-0.5">
        <Text
          class={props.peer().online ? "text-sm font-medium text-foreground" : "text-sm font-medium text-muted-foreground"}
        >
          {props.peer().name}
        </Text>
        <Text testID={`handoff-peer-status-${props.peer().id}`} class="text-xs text-muted-foreground">
          {props.status()}
        </Text>
      </View>
      <IconButton
        variant="ghost"
        size="sm"
        testID={`handoff-remove-${props.peer().id}`}
        accessibilityLabel={t("handoff.removeLabel", { name: props.peer().name })}
        onPress={() => props.onRemove(props.peer())}
      >
        <AppIcon name="x" size="sm" tone="muted" />
      </IconButton>
    </View>
  );
}

function RemoveError() {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style}>
      <Alert variant="destructive" testID="handoff-remove-error">
        <AppIcon name="circle-x" size="sm" tone="destructive" />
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
                <AppIcon name="circle-x" size="sm" tone="destructive" />
                <AlertTitle>{t("handoff.unavailable")}</AlertTitle>
              </Alert>
            }
          >
            <View class="flex-row items-center justify-between gap-3">
              <Text class="text-sm text-foreground">{t("handoff.thisDevice")}</Text>
              <Text testID="handoff-self-name" class="text-sm text-muted-foreground">
                {handoff()?.name ?? ""}
              </Text>
            </View>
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
              <View class="flex-row items-center gap-3">
                <View class="size-6 items-center justify-center">
                  <AppIcon name="plus" size="sm" tone="primary" />
                </View>
                <Text class="min-w-0 flex-1 text-sm font-medium text-foreground">{t("handoff.addDevice")}</Text>
                <AppIcon name="chevron-right" size="sm" tone="muted" />
              </View>
            </Pressable>
          </If>
        </CardContent>
      </Card>
    </If>
  );
}
