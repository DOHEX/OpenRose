import { appInfo, createMotion, openUrl, signal, Text, View } from "nsh";
import { Link } from "nsh/base";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { CircleX, ExternalLink, Headphones } from "nsh-icon-lucide";
import { BasicComponent, HorizontalDivider } from "nsh-miuix";
import { devSandboxHost } from "../rose/native";
import { Alert, motion, Page, Section } from "../ui";

const LICENSE = "GPL-3.0-or-later";
const REPO_URL = "https://github.com/DOHEX/OpenRose";
const ISSUES_URL = "https://github.com/DOHEX/OpenRose/issues";

interface CreditItem {
  id: string;
  name: string;
  descriptionKey:
    | "about.credit.oppopods"
    | "about.credit.nsh"
    | "about.credit.nshMiuix"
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
    id: "nsh-miuix",
    name: "nsh-miuix",
    descriptionKey: "about.credit.nshMiuix",
    url: "https://github.com/ShintoKosei/nsh-miuix",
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
      class="hover:bg-muted active:bg-muted"
      style={{ alignSelf: "stretch" }}
      onOpen={({ href }) => props.onOpen(href)}
    >
      <BasicComponent
        interactive={false}
        title={props.label}
        summary={props.description}
        endAction={<Icon icon={ExternalLink} size={16} class="text-muted-foreground" />}
      />
    </Link>
  );
}

function OpenError() {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style}>
      <Alert variant="destructive" icon={CircleX} title={t("about.openFailed")} testID="about-open-error" />
    </View>
  );
}

/** About page: OpenRose metadata, repository and issue links, and open-source acknowledgements. */
export function AboutPage() {
  const openErrorSeq = signal(0);
  const devHost = devSandboxHost();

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
      <Section testID="about-project" padded={false}>
        <BasicComponent
          interactive={false}
          title={t("app.name")}
          summary={t("about.description")}
          startAction={
            <View class="size-10 items-center justify-center rounded-(--radius-md) bg-accent">
              <Icon icon={Headphones} size={24} class="text-primary" />
            </View>
          }
        />
        <HorizontalDivider />
        <BasicComponent
          testID="about-version-row"
          interactive={devHost !== null}
          title={t("about.version")}
          summary={devHost?.summary()}
          onPress={devHost ? () => devHost.tap() : undefined}
          endAction={
            <Text testID="about-version" class="text-sm tabular-nums text-muted-foreground">
              {appInfo().version ?? "—"}
            </Text>
          }
        />
        <HorizontalDivider />
        <BasicComponent
          interactive={false}
          title={t("about.license")}
          endAction={
            <Text testID="about-license" class="text-sm text-muted-foreground">
              {LICENSE}
            </Text>
          }
        />
        <HorizontalDivider />
        <LinkRow
          testID="about-link-repo"
          label={t("about.repo")}
          description="github.com/DOHEX/OpenRose"
          href={REPO_URL}
          onOpen={(href) => void openExternal(href)}
        />
        <HorizontalDivider />
        <LinkRow
          testID="about-link-issues"
          label={t("about.issues")}
          description="github.com/DOHEX/OpenRose/issues"
          href={ISSUES_URL}
          onOpen={(href) => void openExternal(href)}
        />
      </Section>
      <If when={openErrorSeq() > 0}>
        <OpenError />
      </If>
      <Section title={t("about.creditsTitle")} testID="about-credits" padded={false}>
        <Each of={credits} key={(item) => item.id}>
          {(item, index) => (
            <>
              <If when={index() > 0}>
                <HorizontalDivider />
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
      </Section>
    </Page>
  );
}
