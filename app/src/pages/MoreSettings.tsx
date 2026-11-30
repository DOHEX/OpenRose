import {
  AncCycleSection,
  FindSection,
  PromptSection,
  ReadOnlySection,
  SpatialSection,
  TapSection,
  TouchSection,
  WearSection,
} from "../components/MoreSections";
import { Page } from "../ui";

/** More settings: touch actions per slot, prompt volume, ear detection, the ANC cycle, find device. */
export function MoreSettings() {
  return (
    <Page testID="more">
      <TouchSection />
      <TapSection />
      <AncCycleSection />
      <PromptSection />
      <WearSection />
      <SpatialSection />
      <ReadOnlySection />
      <FindSection />
    </Page>
  );
}
