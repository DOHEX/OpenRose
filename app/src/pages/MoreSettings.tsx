import { t } from "nsh/i18n";
import type { ModelView } from "openrose";
import {
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  Item,
  ItemActions,
  ItemContent,
  ItemMedia,
  ItemTitle,
  Pressable,
  Separator,
} from "shadcn-nsh";
import {
  AncCycleSection,
  FindSection,
  PromptSection,
  LevelsSection,
  SpatialSection,
  TapSection,
  TouchSection,
  WearSection,
} from "../components/MoreSections";
import { pushDevice } from "../nav";
import { offers } from "../rose/model";
import { model } from "../rose/store";
import { AppIcon, cardRow, Page, type IconName } from "../ui";

export function hasTouchGroup(m: ModelView | null): boolean {
  return (
    offers(m, "touchEnabled") ||
    offers(m, "touchActions") ||
    offers(m, "tapControl") ||
    (offers(m, "ancCycle") && (m?.noiseModes.length ?? 0) > 0)
  );
}

export function hasSoundGroup(m: ModelView | null): boolean {
  return (
    offers(m, "spatialAudio") ||
    (offers(m, "promptVolume") && (m?.promptVolumeLevels.length ?? 0) > 0) ||
    offers(m, "promptLanguage") ||
    offers(m, "gainLevel") ||
    offers(m, "hearingProtection")
  );
}

export function hasWearGroup(m: ModelView | null): boolean {
  return (
    offers(m, "earDetection") ||
    offers(m, "earAdaptive") ||
    offers(m, "hideSearch") ||
    offers(m, "independentMic")
  );
}

export function hasFindGroup(m: ModelView | null): boolean {
  return offers(m, "findDevice");
}

type MoreGroup = {
  id: "touch" | "sound" | "wear" | "find";
  icon: IconName;
  label: string;
};

/** Entry rows on the device home linking to capability-gated level-2 setting pages. */
export function DeviceMoreCard() {
  const rows = (): MoreGroup[] => {
    const m = model();
    const list: MoreGroup[] = [];
    if (hasTouchGroup(m)) list.push({ id: "touch", icon: "hand", label: t("more.touch") });
    if (hasSoundGroup(m)) list.push({ id: "sound", icon: "volume", label: t("more.sound") });
    if (hasWearGroup(m)) list.push({ id: "wear", icon: "ear", label: t("more.wear") });
    if (hasFindGroup(m)) list.push({ id: "find", icon: "bell", label: t("more.find") });
    return list;
  };
  return (
    <If when={rows().length > 0}>
      <Card testID="more-card">
        <CardHeader>
          <CardTitle>{t("section.more")}</CardTitle>
        </CardHeader>
        <CardContent>
          <Each of={rows()} key={(r) => r.id}>
            {(row, index) => (
              <>
                <If when={index() > 0}>
                  <Separator />
                </If>
                <Pressable
                  testID={`more-${row().id}`}
                  class="rounded-(--radius) px-2 py-2.5"
                  onPress={() => pushDevice({ id: row().id })}
                >
                  <Item size="sm" style={cardRow} selectable={false}>
                    <ItemMedia class="size-6">
                      <AppIcon name={row().icon} size="md" tone="muted" />
                    </ItemMedia>
                    <ItemContent>
                      <ItemTitle>{row().label}</ItemTitle>
                    </ItemContent>
                    <ItemActions>
                      <AppIcon name="chevron-right" size="sm" tone="muted" />
                    </ItemActions>
                  </Item>
                </Pressable>
              </>
            )}
          </Each>
        </CardContent>
      </Card>
    </If>
  );
}

/** Touch & tap gestures and the ANC cycle. */
export function TouchSettingsPage() {
  return (
    <Page testID="sub-touch">
      <TouchSection />
      <TapSection />
      <AncCycleSection />
    </Page>
  );
}

/** Spatial audio, prompt volume/language, gain level and hearing protection. */
export function SoundSettingsPage() {
  return (
    <Page testID="sub-sound">
      <SpatialSection />
      <PromptSection />
      <LevelsSection />
    </Page>
  );
}

/** Wearing detection, ear-adaptive tuning, hide-from-search, and independent microphone. */
export function WearSettingsPage() {
  return (
    <Page testID="sub-wear">
      <WearSection />
    </Page>
  );
}

/** Find device ringing controls. */
export function FindSettingsPage() {
  return (
    <Page testID="sub-find">
      <FindSection />
    </Page>
  );
}
