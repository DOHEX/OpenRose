import { createMotion, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { ChevronRight, CircleCheck, CircleX, Headphones, Link, TriangleAlert } from "nsh-icon-lucide";
import type { HandoffEventView } from "openrose";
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
  Pressable,
  Separator,
} from "shadcn-nsh";
import { named } from "../i18n";
import { pushDevice } from "../nav";
import { batterySummary, canClaimHandoff, formatHandoffEvent, handoffHeadphoneName, handoffHolderLine } from "../rose/handoff";
import { remoteSource, SourceContext } from "../rose/source";
import { handoffClaim, handoffClaiming, remote, state } from "../rose/store";
import { cardRow, motion } from "../ui";
import { Choice } from "./Choice";
import { WriteStatus } from "./WriteStatus";

function eventLook(event: HandoffEventView): { icon: string; tone: string } {
  switch (event.kind) {
    case "in":
      return { icon: CircleCheck, tone: "text-success" };
    case "out":
      return { icon: Link, tone: "text-muted-foreground" };
    case "restored":
      return event.ok === false
        ? { icon: CircleX, tone: "text-destructive" }
        : { icon: TriangleAlert, tone: "text-warning" };
    case "failed":
      return { icon: CircleX, tone: "text-destructive" };
  }
}


function LastMove(props: { event: HandoffEventView }) {
  const enter = createMotion({ enter: motion.enter.rise });
  const look = () => eventLook(props.event);
  return (
    <View
      style={enter.style}
      testID={`handoff-last-${props.event.kind}`}
      role={props.event.kind === "failed" || (props.event.kind === "restored" && props.event.ok === false) ? "alert" : "text"}
      class="flex-row items-center gap-2"
    >
      <Icon icon={look().icon} class={look().tone} />
      <Text class="min-w-0 flex-1 text-xs tabular-nums text-muted-foreground">{formatHandoffEvent(props.event)}</Text>
    </View>
  );
}

/** What the card shows of a headphone another online device holds: its battery, a way into its page, the noise mode. */
function RemoteGlance() {
  const src = remoteSource;
  const mode = src.reported("noiseMode");
  const summary = () => batterySummary(src.values(), src.model());
  return (
    <SourceContext.Provider value={src}>
      <Separator />
      <Pressable
        testID="handoff-remote"
        class="rounded-(--radius) px-2 py-2.5"
        onPress={() => pushDevice({ id: "remote" })}
      >
        <Item size="sm" style={cardRow} selectable={false}>
          <ItemContent>
            <ItemTitle>{t("remote.open")}</ItemTitle>
            <If when={summary()}>
              <ItemDescription testID="handoff-remote-battery">{summary()}</ItemDescription>
            </If>
          </ItemContent>
          <ItemActions>
            <Icon icon={ChevronRight} class="text-muted-foreground" />
          </ItemActions>
        </Item>
      </Pressable>
      <If when={(src.model()?.noiseModes.length ?? 0) > 0 && mode() != null}>
        <View class="gap-2" testID="handoff-remote-noise">
          <Choice
            options={(src.model()?.noiseModes ?? []).map((value) => ({ value, label: named("noise", value) }))}
            value={mode() ?? null}
            accessibilityLabel={t("noise.mode")}
            placeholder={t("choice.placeholder")}
            disabled={!src.canWrite()}
            testID="handoff-remote-noise-mode"
            onChange={(value) => void src.write({ kind: "setNoiseMode", mode: value })}
          />
          <WriteStatus cap="noiseMode" />
        </View>
      </If>
    </SourceContext.Provider>
  );
}

function FallbackError() {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style} testID="handoff-claim-error" role="alert" class="flex-row items-center gap-2">
      <Icon icon={CircleX} class="text-destructive" />
      <Text class="min-w-0 flex-1 text-xs text-muted-foreground">{t("handoff.failedOther")}</Text>
    </View>
  );
}

/**
 * The handoff card at the top of the scan list: brings the remembered headphone to this device when paired
 * devices exist and this device is not already connected to it.
 */
export function HandoffCard() {
  const fallbackFailSeq = signal<number | null>(null);
  let localSeq = 0;

  const visible = () => canClaimHandoff(state());
  const headphoneName = () => handoffHeadphoneName(state().handoff) ?? "";
  const last = () => state().handoff?.last ?? null;

  const claim = async () => {
    fallbackFailSeq.set(null);
    const seqBefore = last()?.seq ?? null;
    const err = await handoffClaim();
    if (err && (last()?.seq ?? null) === seqBefore) {
      fallbackFailSeq.set(++localSeq);
    }
  };

  return (
    <If when={visible()}>
      <Card testID="handoff-card" sharedBounds="handoff-remote">
        <CardHeader>
          <CardTitle>{t("handoff.title")}</CardTitle>
        </CardHeader>
        <CardContent class="gap-3">
          <Item size="sm" style={cardRow}>
            <ItemMedia class="size-6">
              <View sharedElement="handoff-remote-icon">
                <Icon icon={Headphones} size={20} class="text-primary" />
              </View>
            </ItemMedia>
            <ItemContent>
              <ItemTitle>{headphoneName()}</ItemTitle>
              <ItemDescription testID="handoff-holder">
                {state().handoff ? handoffHolderLine(state().handoff!) : ""}
              </ItemDescription>
            </ItemContent>
            <ItemActions>
              <Button
                variant="default"
                size="sm"
                pending={handoffClaiming()}
                testID="handoff-claim"
                onPress={() => void claim()}
              >
                {t("handoff.claim")}
              </Button>
            </ItemActions>
          </Item>
          <If when={remote()}>
            <RemoteGlance />
          </If>
          <If when={last() != null || fallbackFailSeq() != null}>
            <Separator />
          </If>
          <If
            when={fallbackFailSeq() != null}
            else={
              <Each of={last() ? [last()!] : []} key={(e) => e.seq}>
                {(event) => <LastMove event={event()} />}
              </Each>
            }
          >
            <Each of={[fallbackFailSeq()!]} key={(n) => n}>
              {() => <FallbackError />}
            </Each>
          </If>
        </CardContent>
      </Card>
    </If>
  );
}
