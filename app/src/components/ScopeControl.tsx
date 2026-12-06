import { signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import type { ScopeApp } from "openrose";
import {
  Button,
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  Checkbox,
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogTitle,
} from "shadcn-nsh";
import { restartScope, type ScopeRestart, scopeApps } from "../scope";
import { AppIcon } from "../ui";

/**
 * The LSPosed card (Android): restarts the system apps the module is injected into, so they load it again when an
 * update's hot reload did not take. The button lists the scope's apps in a dialog, all picked; the user unpicks the
 * ones to leave alone and confirms. Killing them takes root; the row under the title says how the last restart went.
 */
export function ScopeControl() {
  const open = signal(false);
  const apps = signal<ScopeApp[]>([]);
  const picked = signal<ReadonlySet<string>>(new Set());
  const loading = signal(false);
  const busy = signal(false);
  const outcome = signal<ScopeRestart | null>(null);

  const show = async () => {
    loading.set(true);
    const answer = await scopeApps();
    loading.set(false);
    if ("failed" in answer) {
      outcome.set({ kind: "failed", reason: answer.failed });
      return;
    }
    apps.set(answer.apps);
    picked.set(new Set(answer.apps.map((app) => app.package)));
    open.set(true);
  };
  const toggle = (name: string, on: boolean) => {
    const next = new Set(picked());
    if (on) next.add(name);
    else next.delete(name);
    picked.set(next);
  };
  const restart = async () => {
    busy.set(true);
    const ended = await restartScope(apps().map((app) => app.package).filter((name) => picked().has(name)));
    busy.set(false);
    open.set(false);
    outcome.set(ended);
  };
  const status = () => {
    const last = outcome();
    if (last === null) return t("scope.hint");
    if (last.kind === "done") return t("scope.done", { count: last.count });
    if (last.kind === "noRoot") return t("scope.noRoot");
    return t("scope.failed", { reason: last.reason });
  };

  return (
    <Card testID="scope">
      <CardHeader>
        <CardTitle>{t("scope.title")}</CardTitle>
      </CardHeader>
      <CardContent>
        <View class="flex-row items-center gap-3">
          <View class="size-6 items-center justify-center">
            <AppIcon name="refresh" size="md" tone={outcome()?.kind === "done" || outcome() === null ? "muted" : "warning"} />
          </View>
          <View class="min-w-0 flex-1 gap-0.5">
            <Text class="text-sm font-medium text-foreground">{t("scope.restart")}</Text>
            <Text class="text-xs text-muted-foreground" testID="scope-status">
              {status()}
            </Text>
          </View>
          <Button
            size="sm"
            variant="outline"
            busy={loading()}
            testID="scope-restart"
            accessibilityLabel={t("scope.restartLabel")}
            onPress={() => void show()}
          >
            {t("scope.restartOpen")}
          </Button>
        </View>
      </CardContent>
      <Dialog open={open()} onOpenChange={(e) => !busy() && open.set(e.open)}>
        <DialogContent width={360} testID="scope-dialog">
          <DialogTitle>{t("scope.confirmTitle")}</DialogTitle>
          <DialogDescription>{t("scope.confirmBody")}</DialogDescription>
          <View class="gap-3">
            <Each of={apps()} key={(app) => app.package}>
              {(app) => (
                <Checkbox
                  // shadcn-nsh's default Checkbox stacks the label under the box (no row style of its own).
                  class="flex-row items-center gap-3"
                  checked={picked().has(app().package)}
                  disabled={busy()}
                  testID={`scope-app-${app().package}`}
                  onChange={({ checked }) => toggle(app().package, checked)}
                >
                  {app().label ?? app().package}
                </Checkbox>
              )}
            </Each>
          </View>
          <DialogFooter>
            <DialogClose variant="outline" disabled={busy()} testID="scope-cancel" style={{ flex: 1 }}>
              {t("cancel")}
            </DialogClose>
            <Button
              variant="destructive"
              busy={busy()}
              disabled={picked().size === 0}
              testID="scope-confirm"
              style={{ flex: 1 }}
              onPress={() => void restart()}
            >
              {t("scope.confirm")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </Card>
  );
}
