import { createMotion, LayoutAnimation, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { CircleX, Link, Plus } from "nsh-icon-lucide";
import { ArrowPreference, BasicComponent, HorizontalDivider, IconButton } from "nsh-miuix";
import type { PeerView } from "openrose";
import { pushSettings } from "../nav";
import { peerStatusLine } from "../rose/handoff";
import { handoffForget, state } from "../rose/store";
import { Alert, confirm, motion, Section } from "../ui";

function PeerRow(props: { peer: () => PeerView; status: () => string; onRemove: (peer: PeerView) => void }) {
  const entrance = createMotion({ enter: motion.enter.row(0) });
  return (
    <View style={entrance.style}>
      <BasicComponent
        interactive={false}
        testID={`handoff-peer-${props.peer().id}`}
        title={props.peer().name}
        summary={props.status()}
        disabled={!props.peer().online}
        startAction={
          <View class="size-6 items-center justify-center">
            <Icon icon={Link} class="text-muted-foreground" />
          </View>
        }
        endAction={
          <IconButton
            icon="Close1"
            size="sm"
            testID={`handoff-remove-${props.peer().id}`}
            accessibilityLabel={t("handoff.removeLabel", { name: props.peer().name })}
            onPress={() => props.onRemove(props.peer())}
          />
        }
      />
    </View>
  );
}

function RemoveError() {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style} class="px-4 pb-3">
      <Alert variant="destructive" icon={CircleX} title={t("handoff.removeFailed")} testID="handoff-remove-error" />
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
      <Section title={t("handoff.title")} testID="settings-handoff" padded={false}>
        <If
          when={!handoff()?.error}
          else={
            <View class="p-4">
              <Alert variant="destructive" icon={CircleX} title={t("handoff.unavailable")} testID="handoff-unavailable" />
            </View>
          }
        >
          <BasicComponent
            interactive={false}
            title={t("handoff.thisDevice")}
            endAction={
              <Text testID="handoff-self-name" class="text-sm text-muted-foreground">
                {handoff()?.name ?? ""}
              </Text>
            }
          />
          <HorizontalDivider />
          <If
            when={peers().length > 0}
            else={
              <View class="px-4 py-3.5">
                <Text testID="handoff-empty" class="text-xs text-muted-foreground">
                  {t("handoff.emptyHint")}
                </Text>
              </View>
            }
          >
            <View testID="handoff-peers">
              <Each of={peers()} key={(p) => p.id}>
                {(peer, index) => (
                  <>
                    <If when={index() > 0}>
                      <HorizontalDivider />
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
          <HorizontalDivider />
          <ArrowPreference
            testID="handoff-add"
            title={t("handoff.addDevice")}
            startAction={
              <View class="size-6 items-center justify-center">
                <Icon icon={Plus} size={20} class="text-primary" />
              </View>
            }
            onPress={() => pushSettings({ id: "pair" })}
          />
        </If>
      </Section>
    </If>
  );
}
