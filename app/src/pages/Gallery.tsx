import { signal, View } from "nsh";
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Badge,
  Button,
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
  IconButton,
  Progress,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Separator,
  Skeleton,
  Slider,
  Spinner,
  Switch,
  Tabs,
  TabsList,
  TabsTrigger,
  type ButtonVariant,
} from "shadcn-nsh";
import { colors, type Tone } from "shadcn-nsh/theme";
import { AppIcon, Page } from "../ui";

const variants: ButtonVariant[] = ["default", "secondary", "outline", "ghost", "destructive"];
const tones: Tone[] = ["neutral", "accent", "success", "warning", "destructive"];

/** Every `shadcn-nsh` component in the Apple theme: where a new control is reviewed before a screen uses it. */
export function Gallery() {
  const on = signal(true);
  const seg = signal("b");
  const sel = signal<string | null>(null);
  const level = signal(3);
  return (
    <Page testID="gallery">
      <Card>
        <CardHeader>
          <CardTitle>Button</CardTitle>
        </CardHeader>
        <CardContent>
          <Each of={["sm", "default", "lg"] as const} key={(s) => s}>
            {(size) => (
              <View class="flex-row flex-wrap items-center gap-2">
                <Each of={variants} key={(v) => v}>
                  {(variant) => (
                    <Button variant={variant()} size={size()}>
                      {variant()}
                    </Button>
                  )}
                </Each>
              </View>
            )}
          </Each>
          <View class="flex-row flex-wrap items-center gap-2">
            <Button disabled>disabled</Button>
            <Button busy>loading</Button>
            <IconButton variant="ghost" accessibilityLabel="Refresh">
              <AppIcon name="refresh" size="md" />
            </IconButton>
          </View>
        </CardContent>
      </Card>
      <Card>
        <CardHeader>
          <CardTitle>Badge</CardTitle>
        </CardHeader>
        <CardContent>
          <View class="flex-row flex-wrap gap-2">
            <Each of={tones} key={(t) => t}>
              {(tone) => <Badge tone={tone()}>{tone()}</Badge>}
            </Each>
            <Badge variant="outline" tone="neutral">
              outline
            </Badge>
          </View>
        </CardContent>
      </Card>
      <Card>
        <CardHeader>
          <CardTitle>Controls</CardTitle>
        </CardHeader>
        <CardContent>
          <Switch checked={on()} accessibilityLabel="Switch" onChange={({ checked }) => on.set(checked)}>
            Switch
          </Switch>
          <Tabs value={seg()} onValueChange={seg.set}>
            <TabsList fill accessibilityLabel="Segmented">
              <TabsTrigger value="a">One</TabsTrigger>
              <TabsTrigger value="b">Two</TabsTrigger>
              <TabsTrigger value="c">Three</TabsTrigger>
            </TabsList>
          </Tabs>
          <Select value={sel()} placeholder="Choose" onChange={({ value }) => sel.set(value)}>
            <SelectTrigger accessibilityLabel="Select">
              <SelectValue placeholder="Choose" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="x">Alpha</SelectItem>
              <SelectItem value="y">Beta</SelectItem>
            </SelectContent>
          </Select>
          <Progress value={72} height={6} tone="accent" />
          <Slider
            min={1}
            max={5}
            value={level()}
            accessibilityLabel="Slider"
            onChange={({ value }) => typeof value === "number" && level.set(value)}
          />
          <View class="flex-row gap-6">
            <Slider axis="vertical" min={-12} max={12} value={3} accessibilityLabel="Signed" />
            <Slider axis="vertical" min={0} max={24} value={16} accessibilityLabel="Positive" />
          </View>
        </CardContent>
      </Card>
      <Card>
        <CardHeader>
          <CardTitle>Feedback</CardTitle>
        </CardHeader>
        <CardContent>
          <Alert>
            <AppIcon name="info" size="sm" tone="muted" />
            <AlertTitle>Info</AlertTitle>
            <AlertDescription>A message that needs attention now</AlertDescription>
          </Alert>
          <Alert variant="destructive">
            <AppIcon name="circle-x" size="sm" tone="destructive" />
            <AlertTitle>Destructive</AlertTitle>
            <AlertDescription>Something failed</AlertDescription>
          </Alert>
          <View class="flex-row items-center gap-3">
            <Spinner tint={colors.mutedForeground} />
            <Skeleton class="h-6 flex-1" />
          </View>
          <Separator />
          <Empty>
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <AppIcon name="headphones" size="lg" tone="muted" />
              </EmptyMedia>
              <EmptyTitle>Empty state</EmptyTitle>
              <EmptyDescription>What is missing and the next step</EmptyDescription>
            </EmptyHeader>
          </Empty>
        </CardContent>
      </Card>
    </Page>
  );
}
