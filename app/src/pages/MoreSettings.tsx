import { View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Bell, Ear, Hand, Volume2 } from "nsh-icon-lucide";
import { ArrowPreference, HorizontalDivider } from "nsh-miuix";
import type { ModelView } from "openrose";
import {
  AncCycleSection,
  FindSection,
  LevelsSection,
  PromptSection,
  SpatialSection,
  TapSection,
  TouchSection,
  WearSection,
} from "../components/MoreSections";
import { pushDevice } from "../nav";
import { offers } from "../rose/model";
import { model } from "../rose/store";
import { Page, Section } from "../ui";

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
  icon: string;
  label: string;
};

/** Entry rows on the device home linking to capability-gated level-2 setting pages. */
export function DeviceMoreCard() {
  const rows = (): MoreGroup[] => {
    const m = model();
    const list: MoreGroup[] = [];
    if (hasTouchGroup(m)) list.push({ id: "touch", icon: Hand, label: t("more.touch") });
    if (hasSoundGroup(m)) list.push({ id: "sound", icon: Volume2, label: t("more.sound") });
    if (hasWearGroup(m)) list.push({ id: "wear", icon: Ear, label: t("more.wear") });
    if (hasFindGroup(m)) list.push({ id: "find", icon: Bell, label: t("more.find") });
    return list;
  };
  return (
    <If when={rows().length > 0}>
      <Section title={t("section.more")} testID="more-card" padded={false}>
        <Each of={rows()} key={(r) => r.id}>
          {(row, index) => (
            <>
              <If when={index() > 0}>
                <HorizontalDivider />
              </If>
              <ArrowPreference
                testID={`more-${row().id}`}
                title={row().label}
                startAction={
                  <View class="size-6 items-center justify-center">
                    <Icon icon={row().icon} size={20} class="text-muted-foreground" />
                  </View>
                }
                onPress={() => pushDevice({ id: row().id })}
              />
            </>
          )}
        </Each>
      </Section>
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
