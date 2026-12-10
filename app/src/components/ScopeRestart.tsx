import { signal, View } from "nsh";
import { t, type TranslationKey } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Check, CircleCheck, CircleX, RefreshCw, TriangleAlert, X } from "nsh-icon-lucide";
import type { ScopeApp } from "openrose";
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Button,
  Checkbox,
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogTitle,
  IconButton,
  Item,
  ItemContent,
  ItemDescription,
  ItemMedia,
  ItemTitle,
  Spinner,
} from "shadcn-nsh";
import { colors } from "shadcn-nsh/theme";
import { state } from "../rose/store";
import { restartScope, type ScopeAppState, type ScopeRestart, scopeApps } from "../scope";
import { cardRow } from "../ui";

/** How each outcome of an app reads: its icon and its line. */
const stateLook = {
  restarted: { icon: CircleCheck, tone: "text-success", text: "scope.state.restarted" },
  stopped: { icon: Check, tone: "text-muted-foreground", text: "scope.state.stopped" },
  notRunning: { icon: Check, tone: "text-muted-foreground", text: "scope.state.notRunning" },
  partial: { icon: TriangleAlert, tone: "text-warning", text: "scope.state.partial" },
} as const satisfies Record<ScopeAppState, { icon: string; tone: string; text: TranslationKey }>;

/**
 * The settings header's 重启作用域 button (Android, while the LSPosed module is enabled): restarts the system apps the
 * module is injected into, so they load it again when an update's hot reload did not take. It opens a dialog listing
 * the scope's apps, all picked; the user unpicks the ones to leave alone and confirms. Killing them takes root. The
 * dialog stays and turns each picked app's row into how it came out; a restart that could not run says why (no su,
 * su refused) above the list, which stays pickable for 重试.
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
  // The rows turn from checkboxes into outcomes once a restart runs, and back when it could not.
  const reporting = () => running() || done() !== null;
  const stateOf = (name: string) => done()?.apps.find((app) => app.package === name)?.state;

  return (
    <View>
      <IconButton
        variant="ghost"
        disabled={loading()}
        accessibilityLabel={t("scope.restart")}
        testID="scope-restart"
        onPress={() => void show()}
      >
        <If when={loading()} else={<Icon icon={RefreshCw} size={20} class="text-foreground" />}>
          <Spinner size="sm" tint={colors.mutedForeground} />
        </If>
      </IconButton>
      <Dialog open={open()} onOpenChange={(next) => !running() && open.set(next)}>
        {/* The scrim over the status bar too (app/DESIGN.md, UI Components). */}
        <DialogContent width={360} testID="scope-dialog" android={{ statusBarTranslucent: true }}>
          <DialogTitle>{t("scope.confirmTitle")}</DialogTitle>
          <DialogDescription>{t("scope.confirmBody")}</DialogDescription>
          <If when={problem()}>
            {(p) => (
              <Alert variant="destructive" testID="scope-problem">
                <Icon icon={CircleX} class="text-destructive" />
                <AlertTitle>{p().title}</AlertTitle>
                <AlertDescription>{p().body}</AlertDescription>
              </Alert>
            )}
          </If>
          <View class="gap-3">
            <Each of={apps()} key={(app) => app.package}>
              {(app) => (
                <If
                  when={reporting()}
                  else={
                    <Checkbox
                      // shadcn-nsh's default Checkbox stacks the label under the box (no row style of its own).
                      class="flex-row items-center gap-3"
                      checked={picked().has(app().package)}
                      testID={`scope-app-${app().package}`}
                      onCheckedChange={(checked) => toggle(app().package, checked === true)}
                    >
                      {app().label ?? app().package}
                    </Checkbox>
                  }
                >
                  <Item size="sm" style={cardRow} testID={`scope-app-${app().package}`}>
                    <ItemMedia class="size-6">
                      <If
                        when={picked().has(app().package)}
                        else={<Icon icon={X} size={20} class="text-muted-foreground" />}
                      >
                        <If when={stateOf(app().package)} else={<Spinner size="sm" tint={colors.mutedForeground} />}>
                          {(s) => <Icon icon={stateLook[s()].icon} size={20} class={stateLook[s()].tone} />}
                        </If>
                      </If>
                    </ItemMedia>
                    <ItemContent>
                      <ItemTitle>{app().label ?? app().package}</ItemTitle>
                      <ItemDescription testID={`scope-state-${app().package}`}>
                        {!picked().has(app().package)
                          ? t("scope.skipped")
                          : (() => {
                              const s = stateOf(app().package);
                              return s ? t(stateLook[s].text) : t("scope.running");
                            })()}
                      </ItemDescription>
                    </ItemContent>
                  </Item>
                </If>
              )}
            </Each>
          </View>
          <DialogFooter>
            <If
              when={done()}
              else={
                <>
                  <DialogClose variant="outline" disabled={running()} testID="scope-cancel" style={{ flex: 1 }}>
                    {t("cancel")}
                  </DialogClose>
                  <Button
                    variant="destructive"
                    pending={running()}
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
              <DialogClose testID="scope-finish" style={{ flex: 1 }}>
                {t("scope.finish")}
              </DialogClose>
            </If>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </View>
  );
}
