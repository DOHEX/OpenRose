import { appInfo, createMotion, openUrl, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { CircleX, ExternalLink, Headphones } from "nsh-icon-lucide";
import {
  Alert,
  AlertTitle,
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemTitle,
  Link,
  Separator,
} from "shadcn-nsh";
import { feedback } from "shadcn-nsh/theme";
import { cardRow, motion, Page } from "../ui";

const LICENSE = "GPL-3.0-or-later";
const REPO_URL = "https://github.com/DOHEX/OpenRose";
const ISSUES_URL = "https://github.com/DOHEX/OpenRose/issues";

interface CreditItem {
  id: string;
  name: string;
  descriptionKey:
    | "about.credit.oppopods"
    | "about.credit.nsh"
    | "about.credit.shadcnNsh"
    | "about.credit.iroh"
    | "about.credit.libxposed"
    | "about.credit.lucide";
  url: string;
}

const credits: readonly CreditItem[] = [
  {
    id: "oppopods",
    name: "OppoPods",
    descriptionKey: "about.credit.oppopods",
    url: "https://github.com/1812z/OppoPods",
  },
  {
    id: "nsh",
    name: "NSH",
    descriptionKey: "about.credit.nsh",
    url: "https://github.com/longbridge/nsh",
  },
  {
    id: "shadcn-nsh",
    name: "shadcn-nsh",
    descriptionKey: "about.credit.shadcnNsh",
    url: "https://github.com/aningdev/shadcn-nsh",
  },
  {
    id: "iroh",
    name: "iroh",
    descriptionKey: "about.credit.iroh",
    url: "https://github.com/n0-computer/iroh",
  },
  {
    id: "libxposed",
    name: "libxposed",
    descriptionKey: "about.credit.libxposed",
    url: "https://github.com/libxposed/api",
  },
  {
    id: "lucide",
    name: "Lucide",
    descriptionKey: "about.credit.lucide",
    url: "https://lucide.dev",
  },
];

function LinkRow(props: {
  testID: string;
  label: string;
  description: string;
  href: string;
  onOpen: (href: string) => void;
}) {
  return (
    <Link
      testID={props.testID}
      href={props.href}
      title={props.label}
      openWith="app"
      accessibilityLabel={props.label}
      accessibilityHint={props.description}
      class="-mx-2 rounded-(--radius) px-2 py-2"
      style={{ alignSelf: "stretch" }}
      hoverStyle={feedback.hoverStyle()}
      onOpen={({ href }) => props.onOpen(href)}
    >
      <Item size="sm" class="min-w-0 flex-1" style={cardRow} selectable={false}>
        <ItemContent>
          <ItemTitle>{props.label}</ItemTitle>
          <ItemDescription>{props.description}</ItemDescription>
        </ItemContent>
        <ItemActions>
          <Icon icon={ExternalLink} class="text-muted-foreground" />
        </ItemActions>
      </Item>
    </Link>
  );
}

function OpenError() {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style}>
      <Alert variant="destructive" testID="about-open-error">
        <Icon icon={CircleX} class="text-destructive" />
        <AlertTitle>{t("about.openFailed")}</AlertTitle>
      </Alert>
    </View>
  );
}

/** About page: OpenRose metadata, repository and issue links, and open-source acknowledgements. */
export function AboutPage() {
  const openErrorSeq = signal(0);

  const openExternal = async (href: string) => {
    openErrorSeq.set(0);
    try {
      const { opened } = await openUrl(href);
      if (!opened) openErrorSeq.update((n) => n + 1);
    } catch {
      openErrorSeq.update((n) => n + 1);
    }
  };

  return (
    <Page testID="about-page">
      <Card testID="about-project">
        <CardContent class="gap-3">
          <View class="flex-row items-center gap-3">
            <View class="size-10 items-center justify-center rounded-(--radius-lg) bg-accent">
              <Icon icon={Headphones} size={24} class="text-primary" />
            </View>
            <View class="min-w-0 flex-1 gap-0.5">
              <Text class="text-base font-semibold text-foreground">{t("app.name")}</Text>
              <Text class="text-xs text-muted-foreground">{t("about.description")}</Text>
            </View>
          </View>
          <Separator />
          <Item size="sm" style={cardRow}>
            <ItemContent>
              <ItemTitle>{t("about.version")}</ItemTitle>
            </ItemContent>
            <ItemActions>
              <Text testID="about-version" class="text-sm tabular-nums text-muted-foreground">
                {appInfo().version ?? "—"}
              </Text>
            </ItemActions>
          </Item>
          <Item size="sm" style={cardRow}>
            <ItemContent>
              <ItemTitle>{t("about.license")}</ItemTitle>
            </ItemContent>
            <ItemActions>
              <Text testID="about-license" class="text-sm text-muted-foreground">
                {LICENSE}
              </Text>
            </ItemActions>
          </Item>
          <Separator />
          <View class="gap-1">
            <LinkRow
              testID="about-link-repo"
              label={t("about.repo")}
              description="github.com/DOHEX/OpenRose"
              href={REPO_URL}
              onOpen={(href) => void openExternal(href)}
            />
            <Separator />
            <LinkRow
              testID="about-link-issues"
              label={t("about.issues")}
              description="github.com/DOHEX/OpenRose/issues"
              href={ISSUES_URL}
              onOpen={(href) => void openExternal(href)}
            />
          </View>
        </CardContent>
      </Card>
      <If when={openErrorSeq() > 0}>
        <OpenError />
      </If>
      <Card testID="about-credits">
        <CardHeader>
          <CardTitle>{t("about.creditsTitle")}</CardTitle>
        </CardHeader>
        <CardContent>
          <View class="gap-1">
            <Each of={credits} key={(item) => item.id}>
              {(item, index) => (
                <>
                  <If when={index() > 0}>
                    <Separator />
                  </If>
                  <LinkRow
                    testID={`about-credit-${item().id}`}
                    label={item().name}
                    description={t(item().descriptionKey)}
                    href={item().url}
                    onOpen={(href) => void openExternal(href)}
                  />
                </>
              )}
            </Each>
          </View>
        </CardContent>
      </Card>
    </Page>
  );
}
