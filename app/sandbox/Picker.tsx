import { keymap, setColorScheme, signal } from "nsh";
import type { CommandItem } from "nsh/base";
import { Rose as real, type EarTypeName, type FamilyName } from "openrose";
import { Command, CommandEmpty, Dialog, DialogContent } from "shadcn-nsh";
import { chooseLanguage, languageChoice, languageChoices, type LanguageChoice } from "../src/i18n";
import { clearWrite, remoteWrites } from "../src/rose/store";
import { updateOffer } from "../src/update";
import type { Offer } from "../src/version";
import { firstScene, sandbox } from "./install";
import { holders, outcomes, stages, type Holder, type Outcome, type Scene, type Stage } from "./rose";
import { presets, type Preset } from "./values";

type Scheme = "light" | "dark" | "system";
const schemes: readonly Scheme[] = ["light", "dark", "system"];

const familyLabels: Record<FamilyName, string> = { f8: "F8", zt: "ZT", rsCommon: "RS Common", rsCommonV2: "RS Common V2" };
const earLabels: Record<EarTypeName, string> = { tws: "入耳", head: "头戴" };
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
  switching: "写入：耳机正在切换（仅远程）",
  offline: "写入：对方不在线（仅远程）",
  outdated: "写入：对方版本过旧（仅远程）",
};
const holderLabels: Record<Holder, string> = {
  peer: "耳机在另一台设备上（可远程控制）",
  here: "耳机在本机",
  nobody: "没有设备在用耳机",
  peerOffline: "耳机所在的设备离线",
};
const languageLabels: Record<LanguageChoice, string> = { system: "跟随系统", zh: "中文", en: "English" };
const schemeLabels: Record<Scheme, string> = { light: "浅色", dark: "深色", system: "跟随系统" };

type UpdateScene = "none" | "stable" | "beta" | "nightly";
const updateScenes: readonly UpdateScene[] = ["none", "stable", "beta", "nightly"];
const updateLabels: Record<UpdateScene, string> = {
  none: "没有新版本",
  stable: "有新正式版",
  beta: "有新测试版",
  nightly: "有新每日构建",
};
const PAGE = "https://github.com/DOHEX/OpenRose/releases/tag/";
const updateOffers: Record<UpdateScene, Offer | null> = {
  none: null,
  stable: { version: "9.0.0", channel: "stable", url: `${PAGE}v9.0.0`, publishedAt: "2099-01-01T00:00:00Z" },
  beta: { version: "9.1.0-beta.1", channel: "beta", url: `${PAGE}v9.1.0-beta.1`, publishedAt: "2099-01-02T00:00:00Z" },
  nightly: { version: "9.1.0-dev.42+g1a2b3c4", channel: "nightly", url: `${PAGE}nightly`, publishedAt: "2099-01-03T00:00:00Z" },
};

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

const nameCount = new Map<string, number>();
for (const m of models) nameCount.set(m.displayName, (nameCount.get(m.displayName) ?? 0) + 1);

/** Shows the sandbox's first scene, binds the palette's key and draws the palette. Render once, in the window. */
export function SandboxPicker() {
  const scene = signal<Scene>(firstScene);
  const scheme = signal<Scheme>("system");
  const update = signal<UpdateScene>("none");
  const open = signal(false);
  const query = signal("");
  const setOpen = (next: boolean) => {
    if (next) query.set("");
    open.set(next);
  };
  sandbox.show(firstScene);
  keymap.bind("mod+k", () => setOpen(!open()));
  console.log(`sandbox: ${keymap.label("mod+k")} 打开选择器（型号、阶段、数值、写入结果、流转、语言、外观、更新）`);

  const items = (): CommandItem[] => {
    const now = scene();
    return [
      ...models.map((m) => ({
        id: `model:${m.key}`,
        label: m.branch
          ? `${m.displayName} (${m.branch})`
          : nameCount.get(m.displayName)! > 1
            ? `${m.displayName} (${m.id})`
            : m.displayName,
        keywords: [m.id, m.internalName, m.key],
        group: `${familyLabels[m.family]} · ${earLabels[m.earType]}`,
        checked: m.key === now.modelKey,
      })),
      ...stages.map((s) => ({ id: `stage:${s}`, label: stageLabels[s], group: "阶段", checked: s === now.stage })),
      ...presets.map((p) => ({ id: `preset:${p}`, label: presetLabels[p], group: "数值", checked: p === now.preset })),
      ...outcomes.map((o) => ({ id: `outcome:${o}`, label: outcomeLabels[o], group: "写入", checked: o === now.outcome })),
      ...holders.map((h) => ({ id: `holder:${h}`, label: holderLabels[h], group: "流转", checked: h === now.holder })),
      ...languageChoices.map((l) => ({ id: `language:${l}`, label: languageLabels[l], group: "语言", checked: l === languageChoice() })),
      ...schemes.map((s) => ({ id: `scheme:${s}`, label: schemeLabels[s], group: "外观", checked: s === scheme() })),
      ...updateScenes.map((u) => ({ id: `update:${u}`, label: updateLabels[u], group: "更新", checked: u === update() })),
    ];
  };

  const choose = (id: string) => {
    const split = id.indexOf(":");
    const kind = id.slice(0, split);
    const value = id.slice(split + 1);
    open.set(false);
    if (kind === "language") {
      chooseLanguage(value as LanguageChoice);
      return;
    }
    if (kind === "update") {
      update.set(value as UpdateScene);
      updateOffer.set(updateOffers[value as UpdateScene]);
      return;
    }
    if (kind === "scheme") {
      scheme.set(value as Scheme);
      setColorScheme(value as Scheme);
      return;
    }
    const next: Scene = { ...scene() };
    if (kind === "model") next.modelKey = value;
    else if (kind === "stage") next.stage = value as Stage;
    else if (kind === "preset") next.preset = value as Preset;
    else if (kind === "holder") next.holder = value as Holder;
    else if (kind === "outcome") next.outcome = value as Outcome;
    const sessionChanged = kind !== "outcome" && kind !== "holder";
    if (sessionChanged) {
      for (const m of models) for (const cap of m.capabilities) clearWrite(cap);
      remoteWrites.clearAll();
    }
    scene.set(next);
    sandbox.show(next);
  };

  return (
    <Dialog open={open()} onOpenChange={(next) => setOpen(next)}>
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
          onSelect={(id) => choose(id)}
          onCancel={() => setOpen(false)}
        />
      </DialogContent>
    </Dialog>
  );
}
