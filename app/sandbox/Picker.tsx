// The sandbox's palette (Ctrl+K, ⌘K on macOS): the backend, every registered model, the session stage, a variant of
// the reported values, how writes end, the language and the appearance. Choosing one shows it at once and closes the
// palette.
import { keymap, setColorScheme, signal } from "nsh";
import type { CommandItem } from "nsh/base";
import { Rose as real, type EarTypeName, type FamilyName } from "openrose";
import { Command, CommandEmpty, Dialog, DialogContent } from "shadcn-nsh";
import { chooseLanguage, languages, type Language } from "../src/i18n";
import { clearWrite } from "../src/rose/store";
import { firstScene, sandbox } from "./install";
import { backends, holders, outcomes, stages, type Backend, type Holder, type Outcome, type Scene, type Stage } from "./rose";
import { presets, type Preset } from "./values";

type Scheme = "light" | "dark" | "system";
const schemes: readonly Scheme[] = ["light", "dark", "system"];

const familyLabels: Record<FamilyName, string> = { f8: "F8", zt: "ZT", rsCommon: "RS Common", rsCommonV2: "RS Common V2" };
const earLabels: Record<EarTypeName, string> = { tws: "入耳", head: "头戴" };
const backendLabels: Record<Backend, string> = { script: "脚本场景", simulator: "模拟耳机（Rust 会话，ZT 型号）" };
const stageLabels: Record<Stage, string> = {
  list: "扫描列表",
  connecting: "连接中",
  handshaking: "握手中",
  responding: "读取中",
  loaded: "已加载",
  lost: "连接断开",
  failed: "连接失败",
};
const presetLabels: Record<Preset, string> = { typical: "典型数值", lowBattery: "低电量 · 充电中", unreported: "数值未回报" };
const outcomeLabels: Record<Outcome, string> = {
  confirmed: "写入：已确认",
  mismatch: "写入：回报不符",
  unconfirmed: "写入：未确认",
  transport: "写入：发送失败",
};
const holderLabels: Record<Holder, string> = {
  peer: "耳机在另一台设备上",
  here: "耳机在本机",
  nobody: "没有设备在用耳机",
  peerOffline: "另一台设备离线",
};
const languageLabels: Record<Language, string> = { "zh-CN": "中文", en: "English" };
const schemeLabels: Record<Scheme, string> = { light: "浅色", dark: "深色", system: "跟随系统" };

// Grouped by family, then form factor, in the registry's order within a group: a group's items must be adjacent.
const familyOrder: readonly FamilyName[] = ["f8", "zt", "rsCommon", "rsCommonV2"];
const models = real
  .models()
  .map((model, index) => ({ model, index }))
  .sort(
    (a, b) =>
      familyOrder.indexOf(a.model.family) - familyOrder.indexOf(b.model.family) ||
      a.model.earType.localeCompare(b.model.earType) ||
      a.index - b.index,
  )
  .map(({ model }) => model);

// Several registry ids share a RoseLink name (`CERAMICS-X`): those show their id, branches their prefix.
const nameCount = new Map<string, number>();
for (const m of models) nameCount.set(m.displayName, (nameCount.get(m.displayName) ?? 0) + 1);

/** Shows the sandbox's first scene, binds the palette's key and draws the palette. Render once, in the window. */
export function SandboxPicker() {
  const scene = signal<Scene>(firstScene);
  const scheme = signal<Scheme>("system");
  const language = signal<Language>("zh-CN");
  const open = signal(false);
  // Each opening starts from an empty search.
  const query = signal("");
  const setOpen = (next: boolean) => {
    if (next) query.set("");
    open.set(next);
  };
  sandbox.show(firstScene);
  keymap.bind("mod+k", () => setOpen(!open()));
  console.log(`sandbox: ${keymap.label("mod+k")} 打开选择器（后端、型号、阶段、数值、写入结果、流转、语言、外观）`);

  const items = (): CommandItem[] => {
    const now = scene();
    // The scene's model, stage, values and holder are the script's: the simulator has its own session.
    const scripted = now.backend === "script";
    return [
      ...backends.map((b) => ({ id: `backend:${b}`, label: backendLabels[b], group: "后端", checked: b === now.backend })),
      ...models.map((m) => ({
        id: `model:${m.key}`,
        label: m.branch
          ? `${m.displayName} (${m.branch})`
          : nameCount.get(m.displayName)! > 1
            ? `${m.displayName} (${m.id})`
            : m.displayName,
        keywords: [m.id, m.internalName, m.key],
        group: `${familyLabels[m.family]} · ${earLabels[m.earType]}`,
        checked: scripted && m.key === now.modelKey,
      })),
      ...stages.map((s) => ({ id: `stage:${s}`, label: stageLabels[s], group: "阶段", checked: scripted && s === now.stage })),
      ...presets.map((p) => ({ id: `preset:${p}`, label: presetLabels[p], group: "数值", checked: scripted && p === now.preset })),
      ...outcomes.map((o) => ({ id: `outcome:${o}`, label: outcomeLabels[o], group: "写入", checked: o === now.outcome })),
      ...holders.map((h) => ({ id: `holder:${h}`, label: holderLabels[h], group: "流转", checked: scripted && h === now.holder })),
      ...languages.map((l) => ({ id: `language:${l}`, label: languageLabels[l], group: "语言", checked: l === language() })),
      ...schemes.map((s) => ({ id: `scheme:${s}`, label: schemeLabels[s], group: "外观", checked: s === scheme() })),
    ];
  };

  const choose = (id: string) => {
    const split = id.indexOf(":");
    const kind = id.slice(0, split);
    const value = id.slice(split + 1);
    open.set(false);
    if (kind === "language") {
      language.set(value as Language);
      chooseLanguage(value as Language);
      return;
    }
    if (kind === "scheme") {
      scheme.set(value as Scheme);
      setColorScheme(value as Scheme);
      return;
    }
    const next: Scene = { ...scene() };
    if (kind === "backend") next.backend = value as Backend;
    else if (kind !== "outcome") next.backend = "script";
    if (kind === "model") next.modelKey = value;
    else if (kind === "stage") next.stage = value as Stage;
    else if (kind === "preset") next.preset = value as Preset;
    else if (kind === "holder") next.holder = value as Holder;
    else if (kind === "outcome") next.outcome = value as Outcome;
    // A real session only changes through a connect, which forgets the outcomes shown; a new scene does the same.
    // Any model's: the simulator's session may be on another model than the scene's.
    const sessionChanged =
      next.backend !== scene().backend || (kind !== "backend" && kind !== "outcome" && kind !== "holder");
    if (sessionChanged) for (const m of models) for (const cap of m.capabilities) clearWrite(cap);
    scene.set(next);
    sandbox.show(next);
  };

  return (
    <Dialog open={open()} onOpenChange={(e) => setOpen(e.open)}>
      <DialogContent width={460} android={{ statusBarTranslucent: true }}>
        <Command
          items={items()}
          query={query()}
          onQueryChange={(e) => query.set(e.query)}
          autoFocus
          placeholder="搜索型号或设置"
          listClass="max-h-96"
          accessibilityLabel="Sandbox"
          searchAccessibilityLabel="搜索型号或设置"
          empty={<CommandEmpty label="没有匹配项" />}
          onSelect={(e) => choose(e.id)}
          onCancel={() => setOpen(false)}
        />
      </DialogContent>
    </Dialog>
  );
}
