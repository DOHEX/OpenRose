import { Text, View, signal } from "nsh";
import { Badge, Button, Empty, Icon, IconButton, Notice, Page, Row, Section, Segmented, Select, Separator, Skeleton, Slider, Spinner, Surface, Switch, type BadgeVariant, type ButtonVariant } from "../ui";

const variants: ButtonVariant[] = ["default", "primary", "secondary", "outline", "ghost", "danger"];
const badges: BadgeVariant[] = ["neutral", "outline", "primary", "success", "warning", "destructive"];

/** Every `ui` component in every variant, size and state: where a new control is reviewed before a screen uses it. */
export function Gallery() {
  const on = signal(true);
  const seg = signal<string>("b");
  const sel = signal<string | null>(null);
  const level = signal(3);
  return (
    <Page testID="gallery">
      <Section title="Button">
        <View class="gap-3 p-4">
          <Each of={["sm", "md", "lg"] as const} key={(s) => s}>
            {(size) => (
              <View class="flex-row flex-wrap items-center gap-2">
                <Each of={variants} key={(v) => v}>
                  {(variant) => (
                    <Button variant={variant()} size={size()} icon="check">
                      {variant()}
                    </Button>
                  )}
                </Each>
              </View>
            )}
          </Each>
          <View class="flex-row flex-wrap items-center gap-2">
            <Button disabled>disabled</Button>
            <Button loading>loading</Button>
            <IconButton icon="refresh" accessibilityLabel="Refresh" />

          </View>
        </View>
      </Section>
      <Section title="Badge">
        <View class="flex-row flex-wrap gap-2 p-4">
          <Each of={badges} key={(b) => b}>
            {(b) => <Badge variant={b()} icon="info">{b()}</Badge>}
          </Each>
        </View>
      </Section>
      <Section title="Controls">
        <Row icon="bluetooth" title="Switch" description="Checked and unchecked" trailing={<Switch checked={on()} accessibilityLabel="Switch" onChange={(v) => on.set(v)} />} />
        <Row icon="sliders" title="Segmented">
          <Segmented items={[{ value: "a", label: "One" }, { value: "b", label: "Two" }, { value: "c", label: "Three" }]} value={seg()} accessibilityLabel="Segmented" onChange={(v) => seg.set(v)} />
        </Row>
        <Row icon="equalizer" title="Select">
          <Select options={[{ value: "x", title: "Alpha" }, { value: "y", title: "Beta" }]} value={sel()} placeholder="Choose" accessibilityLabel="Select" onChange={(v) => sel.set(v)} />
        </Row>
        <Row icon="volume" title="Slider">
          <Slider min={1} max={5} value={level()} accessibilityLabel="Slider" onChange={(v) => level.set(v)} />
        </Row>
        <Row icon="equalizer" title="Vertical slider">
          <View class="flex-row gap-6">
            <Slider axis="vertical" min={-12} max={12} value={3} accessibilityLabel="Signed" />
            <Slider axis="vertical" min={0} max={24} value={16} accessibilityLabel="Positive" />
          </View>
        </Row>
        <Row icon="chevron-right" title="Pressable row" onPress={() => {}} />
        <Row icon="alert" title="Disabled row" disabled onPress={() => {}} />
      </Section>
      <Section title="Feedback">
        <View class="gap-3 p-4">
          <Notice title="Info" description="A message that needs attention now" />
          <Notice variant="warning" title="Warning" />
          <Notice variant="destructive" title="Destructive" />
          <View class="flex-row items-center gap-3">
            <Spinner />
            <Skeleton class="h-6 flex-1" />
          </View>
          <Separator />
          <Surface variant="inset" class="p-3"><Text class="text-sm text-muted-foreground">Inset surface</Text></Surface>
          <View class="flex-row gap-3">
            <Icon name="headphones" size="lg" />
            <Icon name="battery-charging" size="lg" tone="success" />
            <Icon name="alert" size="lg" tone="warning" />
            <Icon name="circle-x" size="lg" tone="destructive" />
          </View>
        </View>
        <Empty icon="headphones" title="Empty state" description="What is missing and the next step" />
      </Section>
    </Page>
  );
}
