import { effect, Scroll, signal, View, type ScrollRef } from "nsh";
import { isAvailable as isDesktopAvailable } from "nsh/desktop";
import { t, type TranslationKey } from "nsh/i18n";
import { BasicComponent, Button, CheckboxPreference, Dialog, HorizontalDivider, Icon, IconButton, ProgressIndicator, Tooltip } from "nsh-miuix";
import type { ScopeApp } from "openrose";
import { state } from "../../rose/store";
import { restartScope, type ScopeAppState, type ScopeRestart, scopeApps } from "../../state/scope";
import { Alert } from "../../ui";

const stateLook = {
  restarted: { icon: "CheckmarkWithCircleBottom", tone: "text-success", text: "scope.state.restarted" },
  stopped: { icon: "Ok", tone: "text-muted-foreground", text: "scope.state.stopped" },
  notRunning: { icon: "Ok", tone: "text-muted-foreground", text: "scope.state.notRunning" },
  partial: { icon: "Error1", tone: "text-warning", text: "scope.state.partial" },
} as const satisfies Record<ScopeAppState, { icon: string; tone: string; text: TranslationKey }>;

/**
 * The settings header's 重启作用域 button (Android, while the LSPosed module is enabled): restarts the system apps the
 * module is injected into, reporting each app's outcome in the Miuix dialog.
 */
export function ScopeRestartButton() {
  return (
    <If when={state().lsposed === true}>
      <ScopeRestartDialog />
    </If>
  );
}

function ScopeRestartDialog() {
  const open = signal(false);
  const apps = signal<ScopeApp[]>([]);
  const picked = signal<ReadonlySet<string>>(new Set());
  const loading = signal(false);
  const running = signal(false);
  const outcome = signal<ScopeRestart | null>(null);
  let listScroll: ScrollRef | null = null;

  const show = async () => {
    outcome.set(null);
    loading.set(true);
    const answer = await scopeApps();
    loading.set(false);
    if ("failed" in answer) {
      apps.set([]);
      outcome.set({ kind: "failed", reason: answer.failed });
    } else {
      apps.set(answer.apps);
      picked.set(new Set(answer.apps.map((app) => app.package)));
    }
    open.set(true);
    listScroll?.scrollTo({ y: 0, animated: false });
  };
  const toggle = (name: string, on: boolean) => {
    const next = new Set(picked());
    if (on) next.add(name);
    else next.delete(name);
    picked.set(next);
  };
  const restart = async () => {
    outcome.set(null);
    running.set(true);
    const ended = await restartScope(apps().map((app) => app.package).filter((name) => picked().has(name)));
    running.set(false);
    outcome.set(ended);
  };
  const done = () => {
    const last = outcome();
    return last?.kind === "done" ? last : null;
  };
  const problem = () => {
    const last = outcome();
    if (last === null || last.kind === "done") return null;
    if (last.kind === "noSu") return { title: t("scope.noSu.title"), body: t("scope.noSu.body") };
    if (last.kind === "denied") return { title: t("scope.denied.title"), body: t("scope.denied.body") };
    return { title: t("scope.failed"), body: last.reason };
  };
  effect(() => {
    if (problem() !== null) listScroll?.scrollTo({ y: 0, animated: false });
  });
  const reporting = () => running() || done() !== null;
  const stateOf = (name: string) => done()?.apps.find((app) => app.package === name)?.state;
  const statusText = (name: string) => {
    if (!picked().has(name)) return t("scope.skipped");
    const s = stateOf(name);
    return s ? t(stateLook[s].text) : t("scope.running");
  };

  return (
    <View>
      <Tooltip
        trigger={
          <IconButton
            icon={loading() ? undefined : "Refresh"}
            size={isDesktopAvailable ? "sm" : "md"}
            disabled={loading()}
            accessibilityLabel={t("scope.restart")}
            testID="scope-restart"
            onPress={() => void show()}
          >
            <If when={loading()}>
              <ProgressIndicator variant="infinite" />
            </If>
          </IconButton>
        }
      >
        {t("scope.restart")}
      </Tooltip>
      <Dialog
        open={open()}
        title={t("scope.confirmTitle")}
        summary={t("scope.confirmBody")}
        fullBleedBody
        maxWidth={360}
        closeOnEscape={!running()}
        closeOnBackdropPress={!running()}
        onOpenChange={({ open: next }) => !running() && open.set(next)}
      >
        <View class="min-h-0 gap-3" style={{ flexShrink: 1 }} testID="scope-dialog">
          <Scroll
            testID="scope-list"
            ref={(el) => {
              listScroll = el;
            }}
            class="min-h-0"
            style={{ flexShrink: 1, maxHeight: 280 }}
          >
            <View class="gap-3">
              <If when={problem()}>
                {(p) => (
                  <View class="px-6">
                    <Alert
                      variant="destructive"
                      icon="CloseSetCircleBottom"
                      title={p().title}
                      description={p().body}
                      testID="scope-problem"
                    />
                  </View>
                )}
              </If>
              <View>
                <Each of={apps()} key={(app) => app.package}>
                  {(app, index) => (
                    <>
                      <If when={index() > 0}>
                        <HorizontalDivider />
                      </If>
                      <If
                        when={reporting()}
                        else={
                          <CheckboxPreference
                            title={app().label ?? app().package}
                            checked={picked().has(app().package)}
                            testID={`scope-app-${app().package}`}
                            onChange={({ checked }) => toggle(app().package, checked)}
                          />
                        }
                      >
                        <BasicComponent
                          interactive={false}
                          testID={`scope-app-${app().package}`}
                          title={app().label ?? app().package}
                          summary={statusText(app().package)}
                          startAction={
                            <View class="size-6 items-center justify-center">
                              <If
                                when={picked().has(app().package)}
                                else={<Icon name="Close1" pixelSize={20} class="text-muted-foreground" />}
                              >
                                <If when={stateOf(app().package)} else={<ProgressIndicator variant="infinite" />}>
                                  {(s) => <Icon name={stateLook[s()].icon} pixelSize={20} class={stateLook[s()].tone} />}
                                </If>
                              </If>
                            </View>
                          }
                        />
                      </If>
                    </>
                  )}
                </Each>
              </View>
            </View>
          </Scroll>
          <View class="shrink-0 flex-row gap-3 px-6 pt-1">
            <If
              when={done()}
              else={
                <>
                  <Button
                    disabled={running()}
                    testID="scope-cancel"
                    style={{ flex: 1 }}
                    onPress={() => open.set(false)}
                  >
                    {t("cancel")}
                  </Button>
                  <Button
                    variant="destructive"
                    loading={running()}
                    disabled={picked().size === 0 || apps().length === 0}
                    testID="scope-confirm"
                    style={{ flex: 1 }}
                    onPress={() => void restart()}
                  >
                    {t(problem() !== null && apps().length > 0 ? "scope.retry" : "scope.confirm")}
                  </Button>
                </>
              }
            >
              <Button
                variant="primary"
                testID="scope-finish"
                style={{ flex: 1 }}
                onPress={() => open.set(false)}
              >
                {t("scope.finish")}
              </Button>
            </If>
          </View>
        </View>
      </Dialog>
    </View>
  );
}
