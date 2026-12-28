# OpenRose app design

The NSH app for ROSE / ROSESELSA headphones (`docs/architecture.md` §3.3, §4). One TSX app, extended by the nshm in
`ext/openrose`, styled with `shadcn-nsh` (`github:aningdev/shadcn-nsh`) using its built-in **Apple** theme.

## Targets

| Target | Now | Notes |
|---|---|---|
| Desktop (Linux; macOS and Windows with the same code) | yes | Pointer and keyboard first. Compact Apple desktop controls. Own title bar (`TitleBar`, system bar hidden). Left sidebar at `≥600pt`, narrows to compact bottom bar `<600pt`. |
| Mobile (iOS, Android) | Android (in progress) | Layouts are one readable column (`Page`, `max-w-xl`), `shadcn-nsh` scales controls to touch heights on coarse pointers, a bottom tab bar floating over the root pages (in an `absolute inset-x-0 bottom-0` `box-none` wrapper: the native `UITabBar` on iOS, the app's `TabBar` on Android—a floating capsule by default, or docked in appearance settings) and `NavPage` system toolbar with predictive back / swipe back, and `Page` pads by `safeAreaInsets`, or on root pages by the floating bar's height (`bottomBarInset`). |
| Web, TUI | no | |

Window: 820 × 640 default, 340 × 480 minimum. Nothing scrolls horizontally.

On macOS the hidden-style title bar is 44pt: the 14pt traffic lights are centered in it, 15pt from the left (`controlsOffset { x: 15, y: 15 }` replaces NSH's centering).

## Product

- **Primary task:** see the state of the headphones and change a setting with confidence about what happened.
- **Navigation and object:** three top-level tabs (`设备`, `诊断`, `设置`), each backed by its own flat `NavStack` (at `horizontalSizeClass() === "regular"` a `ResizablePanelGroup` puts a 220pt sidebar beside the mounted tab stacks—preferring a plain resizable sidebar over `SplitView`, whose sidebar `NavStack` adds an unwanted Android toolbar and whose iOS detail column adopts only one `NavStack`; compact widths show a bottom bar, hidden when a tab pushes a subpage):
  - **设备:** root switches between the scan list (when disconnected) and the connected device home (a `ModelView` from the model table: battery, noise control, EQ, connection & audio, a `更多设置` card, and a full-width destructive `断开连接` button at the end, above the firmware line). On touch screens pulling the home down reads every capability again (`重新读取`); the desktops have no pull, so their header carries a `重新读取` icon button instead. The header offers `切换设备` (pushes the scan list) and, only while the HyperOS integration page applies (see below), `⋯` with `HyperOS 集成…`; `更多设置` rows push capability-gated subpages (`触控与手势`, `声音与提示音`, `佩戴与麦克风`, `查找设备`).
  - **HyperOS 集成 page** (Android, `state().lsposed`, and a model whose `noiseModes` have both `normal` and `wind`; `src/hyperos.ts`): what Xiaomi's screens mean by their noise modes on this device (docs/architecture.md 5.2). Xiaomi has 关闭 / 降噪 / 通透; 「关闭」对应 picks 关闭 (normal, the default) or 风噪, kept per device address. These are the app's choices, not the device's settings: `Item` + `Choice`, never `Setting`, so no pending and no write outcome, and they take effect at once. Later HyperOS options (the disguised model, a device left undisguised, the system's own connection pop-up) belong on this page.
  - **诊断:** root shows the link card and `换通道重连` (one button per transport this host can open the device with) while a device session is active, or the disconnected guide card leading back to `设备` otherwise, followed by the **日志与报文** entry card (total count, undecoded warning count when non-zero, and a one-line preview of the newest entry) and `报告问题` (opens the GitHub issue form filled from the session). Tapping the log card pushes the **日志与报文** subpage (`NavStack`, `hidesBottomBarWhenPushed`): header trailing holds `导出` on desktops (`FileDialog.saveFile`) or a `分享` icon button on mobile (`nsh-extra` `Share`), `复制` (copies the currently filtered/searched lines chronologically with `# summary`), and a `清空日志` icon button; a compact two-row bar above the virtualized `List` holds live search (`InputGroup` + `InputClear`) and `暂停` / `继续`, then a type `Select` (`全部` / `TX` / `RX` / `未解码` / `连接` / `远程` / `流转`, each with count), a directional sort toggle (`最新在前` / `最旧在前`), a quick `未解码` toggle when non-zero, and the match/total count. New connections and transport reconnects keep prior entries (1000-line cap) and insert a session-start `连接` boundary line at `+0 ms`, while key handoff moves and failures are recorded under `流转`. Tapping a row expands its inline detail (exact wall-clock time `HH:MM:SS.mmm`, byte count, selectable byte-grouped lowercase hex and decoded summary, plus `复制 hex` / `复制整行`).
  - **设置:** app-wide preferences — 外观 (`AppearanceControl`: color mode 跟随系统 / 浅色 / 深色 through `setColorScheme`, and on Android alone the tab bar style 悬浮 / 贴底 and, from API 31 where Android draws `backdropFilter`, a shared 顶栏与底栏模糊 switch (on by default; all in `src/appearance.ts`, kept in `Storage` under `tabBarBlur`)), language, connection notification / super island / background running (`NotifyControl`), handoff (`HandoffControl`), on Android, while the LSPosed module is enabled (`state().lsposed`), a 重启作用域 icon button in the header (`ScopeRestartButton`, see below), feedback (`FeedbackControl`: whether a setting that did not take offers a report, on by default, in `src/report.ts`, kept in `Storage`), updates (`UpdateControl`, see below), and an `关于` entry row (version + chevron) pushing the About page (OpenRose metadata, repository/issue links, and open-source acknowledgements).
  - On Android also the 快捷面板, a `Sheet` the connection notification opens (`host.params.panel`: its own activity, the same session, no navigation chrome). From Android 12, where the system's cross-window blur is on, the activity blurs what is behind its window (`host.params.blur`); the panel then lays the theme's scrim at half strength and its card fill at 0.72 (the tab bar's glass floor) over the blur. No setting: without the blur it keeps the opaque card and full scrim. The header row carries the device name, the phase badge and a `secondary` `sm` 全部设置 button (opens the full app; read aloud as 打开完整设置), as 扫描设备 sits in the device list's header; the panel runs to the screen's bottom edge, its body scrolling under the gesture bar with the safe area as the body's last padding.
  - The panel's activity hosts the same bundle with `host.params.panel`: the root is the panel alone, on a transparent window, and it shows once the store holds Rust's state (at once with Rust).
  - On the desktops, a click on the tray icon opens the same 快捷面板 content (`QuickPanelContent`) in a `popup` window beside the icon (`src/pages/TrayPanel.tsx`): below macOS's menu bar, above Windows' taskbar, placed by the window manager on Linux. Escape or losing the focus closes it, as does a second click on the icon; 全部设置 closes it and brings up the main window. The tray's menu stays on the secondary click and refreshes lazily on `onMenuOpen` right before it opens. The window is transparent and the panel wears the popup surface (overlay edge, popup corner). What shows through is the panel view's, following its round corners (a window `backdrop` would fill the square window): Liquid Glass (`glassEffect: "regular"`) on macOS 26 and later, as its menu bar popups are; the popover material behind the window on earlier macOS; on Windows 11 the system blur under the popover color at the glass floor (0.72); elsewhere the opaque overlay fill.
- **Updates** (`docs/adr/0013-update-check.md`, `src/update.ts`, `src/version.ts`). Notify only: the app never
  downloads or installs. At launch, at most once a day and while 自动检查更新 is on (default), it asks GitHub's
  Releases API for DOHEX/OpenRose's releases; the 更新渠道 (正式版 by default, 测试版, 每日构建) says which it follows.
  A newer release leads the 设备 tab's two roots (scan list and device home) with an `Alert` (`UpdateNotice`): the
  version, its channel, `查看` (opens the release page; the clipboard takes the link where no browser opens it) and
  `稍后` (closes it for that version; a newer one shows it again). The 更新 card in **设置** keeps the switch, the
  channel (`Choice`), and a last row: 当前版本 with `检查更新` (pending while it runs, then 已是最新版本 / 检查失败), or
  the offered version with `查看`. Turning the switch off forgets the offer; picking a channel checks again at once
  while 自动检查更新 is on.
- **Everything is driven by the model**, never by a model id: a control exists when `ModelView.capabilities` has it,
  its options are `ModelView`'s lists. The audio-mode / multipoint coupling notice follows
  `ModelView.audioMultipointCoupled` (`rose/model.ts`, `audioMultipointCoupled`).
- **Background running (Android, HyperOS).** Where the battery saver freezes the app (`Snapshot.batteryRestricted`),
  the device home leads with a guide to the app's battery settings (`BackgroundGuide`, dismissable for good), and the
  通知 card in **设置** keeps a 后台运行 row with the current state. Both follow what the system reports when the user returns.
- **Connection prompt (Android).** Where the system has focus notifications or the super island
  (`Snapshot.island`), the 通知 card in **设置** has a switch for popping the connection up (超级岛 / 焦点通知), and, with
  the island on, how long it stays (30 秒 / 1 分钟 / 5 分钟 / 1 小时). The app owns both (`src/prompt.ts`,
  `Storage`) and hands them to the platform at start and on each change. Off, the notification still exists (the
  foreground service needs it) but stays quiet in the shade. 系统原生弹窗 comes with model spoofing (phase 5).
- **Handoff** (`docs/architecture.md` §7). The object is *the headphones*, which one of the user's devices holds; the
  group of devices is how they move. Primary task: bring the headphones to this device. Secondary: pair a device,
  remove one.
  - **设备 tab, scan list:** a 流转 card leads the page when this device knows a headphone (`handoff.headphone`: the
    last one it connected, else the one a device holds, else the first the group knows) and has paired devices: the
    headphone's name with where it is under it (在 X 上 / 在本机 / 没有设备在用, from `heldHere` and `holder`),
    `切到本机` (pending while the claim runs), and the last move under it (`handoff.last`: moved here from X in n s /
    moved to X / X could not connect and it came back / why the claim failed). Connecting here switches the tab to the
    device home on its own (`followNav`).
  - **设置 tab:** a 流转 card: this device's name, the paired devices, each with its state under its name (在线 / 离线
    / 在线 · 正在用 <headphone>; an offline device's name is muted too) and removable after a confirmation, and
    `添加设备…`, which pushes the pairing page. With no paired device, one line says what pairing gives. Removing a
    device removes it from the whole group.
  - **添加设备 page:** this device's code as a QR code (`Canvas`, drawn from `Rose.handoffInvite`'s matrix) with
    `复制` and `刷新`, and a single-line `InputGroup` for another device's code (`粘贴`, `配对`, plus a trailing
    `ScanQrCode` button where `Scanner.available()` says a camera can scan). When the other device pairs with the shown
    code, the page says so in place.
  - **扫描配对码 page** (`pages/ScanPair.tsx`, `nsh-scanner`): the camera over the whole page, black until its picture
    shows, a square guide (`ScanArea`, scrim outside, four white corners) and one line of hint under it. Only a
    `openrose-pair:` code counts: it holds the frame, is outlined in `primary` where the held frame shows it, plays the
    success haptic, and after a beat the page pops and the 添加设备 page pairs it. Another QR code swaps the hint to
    `这不是 OpenRose 配对码` for a moment and scanning goes on. A camera error replaces the hint (denied, busy, failed)
    and adds `返回`. On a phone (shorter window side < 600) the page keeps the orientation the window had as it opened
    (`Screen` `orientations`), so nothing turns on the way in or out; larger windows turn as other pages do.
  - The QR code is drawn with dark modules on a light quiet zone in both appearances: scanners need that contrast.
  - Failures name what happened (`handoff.last.failure`), never the English details, which stay in the log.
  - **Remote control** (`docs/adr/0010-remote-control.md`). When another online device holds the headphone and sends its session (`handoff.headphone.remote`), the 流转 card adds a `远程控制` row under the claim row (the headphone's battery under it, a chevron) and a noise-mode quick switch; the row pushes the **remote device page** (`pages/RemoteDevice.tsx`). When the holder is offline (`holderOffline`) the card reads 在 X 上 · 离线 and offers `切到本机` only: no battery, no controls, no cached values.
  - **Remote device page:** the header card (name, 由 X 连接, `切到本机`), then battery (read-only), 降噪, 音效 (EQ preset with the custom slot, bass boost, no band sliders), 空间音频, 游戏模式, 查找设备 and the firmware line. Every other setting is absent, not greyed out: multipoint, audio mode, touch, prompts, gain, hearing protection, hide search, ear detection, independent mic, ANC cycle and the custom curve are for 切到本机. The controls are the device home's own, read from a `Source` (`rose/source.ts`, a `SourceContext`): the local session by default, the holder's under the remote page and the card. Writes go through `Rose.handoffSend` with their own in-flight state per capability (`remoteWrites`); a control shows what the holder reports, pending from `remote.pending` and the local in-flight write. 查找设备 asks first like the local one, with a sentence saying which device the headphone is connected to. A write that cannot run says 耳机正在切换 / 对方不在线 / 对方版本过旧; one that does not take offers the report with the holder's log lines (`WriteReport.log`) and the remote headphone's model and firmware. If the remote session goes away while the page is open, it says so in place.
- **State has one owner.** The session lives in Rust. The UI mirrors it (`rose/store.ts`) and owns only the write in
  flight per capability. A control shows the value the device *reported*, never the value just written. One
  exception: a dragged control (the custom EQ bands) stays where it was let go while its write is in flight, marked
  pending, so the release does not snap back; when the write ends it shows the reported value again, which is the
  new one only if the device took it.
  - Store start-up: Rust answers at once. A test stand-in answers with a promise: the store starts empty, `follow`'s `resync` applies the answer and `synced` turns true then. There is no top-level `await`: the development bundle (hot updates) cannot hold one.
- **Honesty about writes.** A write is pending, then one of: confirmed (the device reported the value), mismatch (it
  reported another), unconfirmed (no report), or refused (invalid, firmware, transport, closed). Nothing says "done"
  for a write alone; a command the device never reports (find device) ends `written` and shows no outcome. Every
  capability the model offers is live: there are no verification levels or experimental badges.
- **Reporting what did not take.** A mismatch or an unconfirmed write shows under its outcome, once per model and
  capability, a line asking to report it with 报告 and 不再提示. 报告 opens the GitHub `device-problem` form with the
  model, firmware, platform, app version and the newest raw log lines in its fields (the clipboard takes the link where
  no browser opens it); closing the outcome declines the offer for that capability; 不再提示 turns the 反馈 switch off
  (`src/report.ts`).

## Foundations

### Theme (`src/theme.ts` + `shadcn-nsh/themes/apple`)

`src/theme.ts` extends `shadcn-nsh`'s Apple theme (`defineTheme({ extends: apple.spec })`; follows the system accent color with `systemBlue` `#007AFF` fallback,
`continuous` corners, 0.5px hairline borders, Apple glass/surface tokens) with a 16pt container radius (cards and the
`rounded-(--radius-lg)` tiles; the Apple theme inherits 12), onto the grouped ground: `background` is
`systemGroupedBackground` (`#F2F2F7` / black) under `card`'s `secondarySystemGroupedBackground` (white / `#1C1C1E`), so
cards, the page and the header read apart. `App.tsx` and `Sandbox.tsx` activate it with `selectTheme(theme)` at startup;
`theme.json` is the build-time preset shown before that, with the same `background` and `radius-lg`.

### UI Components (`shadcn-nsh` + minimal `src/ui/` helpers)

Pages and feature components import standard shadcn-named UI primitives directly from `shadcn-nsh`:
`NavStack`, `NavPage`, `createNavStack`, `Card` (`CardHeader`, `CardTitle`, `CardContent`, `CardFooter`), `Button`, `IconButton`, `Switch`, `Slider`, `Tabs`
(`TabsList`, `TabsTrigger`), `Select` (`SelectTrigger`, `SelectValue`, `SelectContent`, `SelectItem`), `Menu`
(`MenuTrigger`, `MenuContent`, `MenuItem`, `MenuCheckboxItem`, `MenuLabel`), `Alert` (`AlertTitle`, `AlertDescription`),
`Item` (`ItemMedia`, `ItemContent`, `ItemTitle`, `ItemDescription`, `ItemActions`: every row of icon, title, description and trailing control, `size="sm"` with `style={cardRow}` (`src/ui/row.ts`: the item's own padding and least height are in its `style`, which a class does not override) inside a card, whose spacing and separators stay the card's; a pressable row keeps its `Pressable` with a `selectable={false}` item inside), `Dialog` (`DialogContent`, `DialogTitle`, `DialogDescription`, `DialogFooter`, `DialogClose`; every `DialogContent` passes `android={{ statusBarTranslucent: true }}`, since `shadcn-nsh`'s leaves NSH's modal below the status bar, whose strip then stays undimmed while Android's own dialogs dim it), `Checkbox`, `Badge`, `Progress`, `Separator`, `Skeleton`, `Spinner`, `Pressable`, `Empty` (`EmptyHeader`, `EmptyMedia`, `EmptyTitle`,
`EmptyDescription`, `EmptyContent`), `InputGroup` (`InputGroupInput`, `InputGroupAddon`, `InputGroupButton`), `ResizablePanelGroup` (`ResizablePanel`), and `Sheet` (`SheetContent`). Icons come from `nsh-icon` (`<Icon>`) and `nsh-icon-lucide`, tinted through theme text classes (`text-muted-foreground`, `text-primary`, etc.).

Two layout facts of the primitives: `shadcn-nsh`'s default `Checkbox` stacks its label under the box (no row style of its own), so a row with a checkbox beside its label passes `class="flex-row items-center gap-3"`. An NSH tab list is as wide as its tabs unless told otherwise: `w-full` lets each `flex: 1` tab take its share.

`src/ui/` keeps only OpenRose-specific helpers that complement `shadcn-nsh`:
- `AppBar`: window title bar (`TitleBar` + `IconButton` + safe-area insets + 0.5px hairline).
- `Screen`: `shadcn-nsh` `NavPage` with `AppBar` (`TitleBar`) in its `header` slot on the desktops and the web, and the native toolbar (`headerStyle`) on mobile. On Android 12+ (API 31+) when bar blur is on (unless `blurHeader={false}`, as on `ScanPairPage`), `NavPage` uses `headerTransparent` with a `pointerEvents: "none"` frosted backdrop (`frostedChromeStyle()` in `src/ui/blur.ts`: `blur(12px)` over translucent chrome fill at 0.46 light / 0.54 dark, plus bottom hairline) behind the transparent native toolbar, and exposes its height through `useTopBarInset()`.
- `Page`: centered `max-w-xl` scrollable container with safe-area padding, top `contentInset` from `useTopBarInset()` so content starts below a blurred Android top bar and scrolls cleanly behind it (keeping pull-to-refresh and scrollbars clear of the bar), and a 24pt bottom fading edge (`fadingEdgeLength`) while a floating bottom bar sits over it.
- `confirm`: native `AlertDialog.show` confirmation helper.
- `TabBar`: the app's bottom tab bar on `nsh/base` `Tabs` / `Tab`: `docked` (desktop compact widths, and Android when the user picks 贴底: chrome strip, top hairline; on touch its tabs take the capsule's 64pt height and 24pt icons, and a press or hover washes only a pill behind the icon, 64×32 on touch and 48×24 on desktop, as Material's navigation bar does) or `floating` (Android's default: a capsule with the overlay surface's shadow and edge, off the edges, a selection pill gliding between tabs, entering and leaving through `nsh-presence` `Presence`). Its fill is opaque (card for the capsule, chrome for the strip) unless `blur`: then on Android 12+ either look wears frosted `backdropFilter` blur (`src/ui/blur.ts`: `blur(12px)` over translucent `popover` for the capsule or translucent `chrome` for the strip, 0.46 light / 0.54 dark). A change of `variant` rebuilds the bar; `blur` changes in place.
- `cardRow`: the style that takes an `Item`'s own padding and least height off inside a card.
- `motion`: spring entrance motion specs (`spring.snappy`, `spring.gentle`) and `nsh-presence` transition specs (`presence.rise`) for list row staggers, alerts, and write outcomes.

## Copy

zh and en are complete; the app follows the system's language (`src/i18n.ts`) until the user picks one. Keys describe intent (`write.unconfirmed`), never a screen coordinate.

## Sandbox (`Sandbox.tsx`, `sandbox/`)

`nsh run Sandbox.tsx` (`--target tui` over SSH) runs the app on a stand-in session (`sandbox/rose.ts`, installed on
`globalThis.__openroseSandbox` before the store loads) to see every registered model in every state without a device.
Ctrl+K (⌘K) opens a `Command` palette in a `Dialog`: the model (all of `Rose.models()`, grouped by family
and form factor), the stage (scan list, connecting, handshaking, responding, loaded, lost, failed), the reported values
(typical, low battery and charging, unreported), how writes end (confirmed, mismatch, unconfirmed, send failed), the
handoff holder, the language, the appearance and an update offer (none, or a newer stable, beta or nightly release: `update.ts`'s offer, so no check runs). Values come from each model's capabilities and option lists
(`sandbox/values.ts`). The stand-in answers every call itself; only `Rose.model` and `Rose.models` reach the nshm (the
model table), so the sandbox never touches Bluetooth or the app's handoff state.
Development only: `App.tsx` never imports `sandbox/`, and its labels are not translated. Its connected snapshots count
the LSPosed module as enabled, so the HyperOS integration page shows for the models it applies to.

Install order: `Sandbox.tsx` imports `sandbox/install` first. Imports run in order and the app's store reads `Rose` (`src/rose/native.ts`) when it loads, so the stand-in must be installed before any app module. The model list in the palette is grouped by family, then form factor, in table order within a group, because a `Command` group's items must be adjacent; model ids that share one RoseLink name (`CERAMICS-X`) show their id, and branches their prefix. The stand-in does what the device does: writing a custom EQ curve first selects the custom preset slot.

Live screens: `nsh test .live/screens.test.tsx --target linux`, from `app/`, connects to the i5 near the machine (read-only: handshake and refresh, no setters) and saves a screenshot of every screen in light and dark under `.live/shots/`. It lives in a hidden directory so the plain headless `nsh test` (no hardware) does not pick it up.

## Motion inventory

### Navigation & Adaptive Shell

| Change | Motion | Reduced motion |
|---|---|---|
| Top-level tab / sidebar switch | Cross-fade (`TabLayer`): the incoming tab's stack rises to the top and fades in over the outgoing one (`motion.base`), which stays put under it and leaves layout (`display: none`) once covered, keeping its pages. Sibling sections fade rather than slide (Design Guides) | Instant swap |
| Push / pop inside `NavStack` | Platform-native `NavStack` transition | Platform default |
| Sidebar / compact tab press & hover | `Pressable` / theme wash (`instant`, ease-out); app `TabBar` tabs: the theme's ghost press tint (no scale under the Apple theme), across the tab in `floating` and on the icon pill in `docked`, which fades in and out over `motion.state`; hover wash on desktop | Instant |
| App `TabBar` selection moves | Icon and label cross from muted to `primary` (`motion.base`); floating: the selection pill glides natively to the tab; Android selection haptic | Instant |
| Bottom bar hide / show on level-2 push | iOS: system `hidesBottomBarWhenPushed` slide with the push / pop, the pushed page filling the full height under it. Android floating: `nsh-presence` `Presence` slides the capsule down 112pt and fades (`spring(360, 32, 1)`), then unmounts it; returns the same way. Docked (desktop compact, Android 贴底): the bar leaves at once | Floating: instant |
| Page scroll reaches its top / bottom | Platform overscroll (`Scroll` `bounces` default) | Platform default |

### 外观 card

| Change | Motion | Reduced motion |
|---|---|---|
| Color mode picked | `Tabs` sliding selection, `base`; the whole app switches appearance at once (`setColorScheme`, the theme's `themeSwitch` where the theme draws one) | Instant |
| Tab bar style picked (Android) | `Tabs` sliding selection; the bar is rebuilt in the other look in place, no transition | Same |
| 顶栏与底栏模糊 toggled (Android 12+) | `shadcn-nsh` `Switch`; the top bar switches between opaque native toolbar and transparent toolbar over a frosted `backdropFilter` backdrop in place (zero content jump as `contentInset.top` swaps with `headerTransparent`), and the bottom bar's fill and `backdropFilter` swap in place, no transition | Same |
| Below Android 12 (API 31) | Android draws no `backdropFilter`: no blur switch, and both bars stay opaque. The headless test runtime reports API level 0 | Same |

### 语言 card: language select

| Change | Motion | Reduced motion |
|---|---|---|
| Trigger pressed / list opens & closes | `shadcn-nsh` `Select`: popover fade on desktop, bottom sheet slide on mobile | Instant |
| Language picked | Copy and trigger label update in place, no motion | Same |
| 跟随系统 picked, or the system's language changes while it is | Same: the app shows the first of the system's preferred languages it has (any Chinese → 简体中文, otherwise English): `setLocale(null)`, with the Chinese tag `zh` so `zh-Hans-CN` and `zh-TW` reach it | Same |

### 通知 card: connection prompt

| Change | Motion | Reduced motion |
|---|---|---|
| Switch pressed / toggled | `shadcn-nsh` `Switch`: thumb slides, track tints, `fast` | Instant |
| Hint under the switch changes (弹出 / 只留在通知栏) | Text swap in place, no motion: the switch beside it already moves | Same |
| Island time row appears / leaves with the switch | `LayoutAnimation.easeInEaseOut()` for that update: the rows below glide, the row fades, `base` | Instant |
| Island time selection moves | `Tabs` sliding selection, `base` | Instant |
| Card appears when the platform reports the system | None: the snapshot arrives with the first frame of the page | Same |

### Write outcome: report offer

| Change | Motion | Reduced motion |
|---|---|---|
| Offer appears under a mismatch / unconfirmed outcome | Rises 4pt and fades in with `nsh-presence` `Presence` (`motion.presence.rise`) | Instant |
| 报告 pressed → 已打开 / 已复制 | Text swap in place, the buttons leave with it, no motion | Same |
| 不再提示 pressed, or the outcome closed | Drops 4pt and fades out through `nsh-presence` `Presence` (`motion.presence.rise`, `fast`) | Instant |

### Handoff: 流转 card on the scan list

| Change | Motion | Reduced motion |
|---|---|---|
| `切到本机` pressed | `shadcn-nsh` `Button` press scale, `fast`, soft settle | No scale |
| Claim running | `Button` `pending`: the label stays, a spinner takes the leading slot | Spinner rests |
| Last move changes (a new `last.seq`) | The status line rises 4pt and fades in (`motion.enter.rise`, `fast`, ease-out), keyed by `seq` | Instant |
| Card appears / leaves (headphone learnt, connected here) | None: it follows the snapshot; connecting here leaves the list for the device home through `followNav` | Same |
| Where the headphone is changes (holder moves, a device goes offline) | None: the line under the name swaps its text in place | Same |

### Handoff: 流转 card in settings

| Change | Motion | Reduced motion |
|---|---|---|
| `添加设备…` row pressed / hovered | `Pressable` wash (`instant`), then the `NavStack` push | Wash instant |
| Remove button pressed | `IconButton` press scale 0.95, `fast` | No scale |
| Removal confirmed | Native `AlertDialog`; then `LayoutAnimation.easeInEaseOut()` for that update: the row leaves, rows below glide, `base` | Instant |
| A device joins (paired here or from the other side) | Its row rises 8pt and fades in (`motion.enter.row(0)`, `slow`, ease-out) | Instant |
| A device's state changes (online, offline, using the headphone) | None: the line under its name swaps its text in place, the name's tone follows | Same |

### Handoff: remote control

| Change | Motion | Reduced motion |
|---|---|---|
| Remote row appears / leaves with the holder's session | None: it follows the snapshot | Same |
| Row pressed / hovered | `Pressable` wash (`instant`), then the `NavStack` push | Wash instant |
| Noise-mode quick switch moved | `Tabs` sliding selection, `base`; the write shows pending, then its outcome rising 4pt and fading in (`motion.enter.rise`) | Instant |
| Remote page opens / pops back | Shared element transition (`animation="shared"`): `HandoffCard` morphs (`sharedBounds="handoff-remote"`, icon `sharedElement="handoff-remote-icon"`) into `RemoteDevicePage`'s header card and shrinks back on back / swipe / predictive back; iOS 18+ uses `zoomTransition`; `QuickPanelContent` isolates its copy with `sharedScope="quick-panel"` | Instant / platform reduced motion |
| Holder moves the headphone while the page is open | The controls swap in place for the notice, no motion | Same |

### Handoff: 添加设备 page

| Change | Motion | Reduced motion |
|---|---|---|
| Page opens | `NavStack` push | Platform default |
| Code loading | A square `Skeleton` the size of the code, pulsing | Static |
| Code arrives / `刷新` | The QR code rises 4pt and fades in over the skeleton's place (`motion.enter.rise`), keyed by the code | Instant |
| `复制` → `已复制` (2 s, then back) | Glyph swap copy → check and label change, `base` (`Button` content swap) | Instant |
| `配对` running | `Button` `pending` | Spinner rests |
| Scanner's camera picture shows | Scrim lightens from black to 60%; corners pop in (`motion.enter.swap`), then breathe: all four draw 4pt toward the center and back, together, 1.6 s each way (`motion.breathe`) | Corners appear and rest |
| Pairing code read | Corners leave; the code's outline pops in at its place in the held frame (`motion.enter.swap`), success haptic, page pops after 420 ms | Outline appears; same haptic and pop |
| Code rejected before sending (not a pairing code) | The `InputGroup` shakes once (native `"shake"`) and edges in the danger tone | No shake, edge only |
| Paired from the other side while the code shows | The code card's content swaps to the paired state, rising in (`motion.enter.rise`) | Instant |

### Settings header: 重启作用域 (Android, module enabled)

The header's icon button opens a `Dialog` listing the scope's apps as checkboxes, all picked; 重启 kills the picked ones as root. The dialog stays: each picked app's row turns into its outcome (已重启 / 已结束，下次使用时启动 / 未在运行，下次启动时载入模块 / 部分进程未能结束), an unpicked one reads 已跳过, and 完成 closes it. A restart that could not run puts an `Alert` above the list, which stays pickable, and 重启 becomes 重试: no su to run (no root, or KernelSU / APatch not granted, which ask nothing) says to grant OpenRose superuser access in the manager; su refusing or not answering says to allow OpenRose in the root manager.

| Change | Motion | Reduced motion |
|---|---|---|
| Header button pressed | The icon turns into a `Spinner` while the scope loads, then the `Dialog` fades in over the scrim | Dialog instant, spinner rests |
| An app unpicked / picked | `shadcn-nsh` `Checkbox` mark, `fast`; 重启 disables with none picked | Instant |
| 重启 confirmed | The checkboxes swap in place for rows with a `Spinner` (正在重启…), the button `pending`, the dialog not dismissable, until su answers (it may wait for the root prompt) and the system has had 2 s to start the apps again | Spinner rests |
| Outcomes arrive | Each row's spinner and line swap in place to its outcome icon (`success`, `muted`, `warning`) and text; the footer becomes 完成; no motion | Same |
| Restart could not run | The `Alert` appears above the list, the checkboxes return, no motion | Same |

### Updates: notice and 更新 card

| Change | Motion | Reduced motion |
|---|---|---|
| Notice appears on the 设备 tab (a check found a newer release) | Rises 4pt and fades in through `nsh-presence` `Presence` (`motion.presence.rise`) | Instant |
| `稍后` pressed | Drops 4pt and fades out through `nsh-presence` `Presence` (`motion.presence.rise`, `fast`) | Instant |
| `查看` → link copied (no browser) | The line under the title swaps its text in place | Same |
| `检查更新` running | `Button` `pending`: spinner in the leading slot, then the row's line swaps its text | Spinner rests |
| Check found a release | The row's title and line swap their text, `检查更新` becomes `查看`, no motion | Same |
| Channel picked | `Tabs` sliding selection, `base`; the hint under 更新渠道 swaps its text | Instant |
| 自动检查更新 toggled | `shadcn-nsh` `Switch`, `fast`; the hint swaps its text | Instant |

### About: 关于 page

| Change | Motion | Reduced motion |
|---|---|---|
| `关于` row in settings pressed / hovered | `Pressable` wash (`instant`), then the `NavStack` push | Wash instant |
| Page opens / pops back | Platform-native `NavStack` transition | Platform default |
| Project or credit link row hovered / pressed | `Link` hover wash and press dim, `fast` | Instant |
| Link fails to open | `Alert` rises 4pt and fades in (`motion.enter.rise`, `fast`, ease-out) | Instant |

### 快捷面板 (Android)

| Change | Motion | Reduced motion |
|---|---|---|
| Panel opens / closes (notification, swipe down, scrim, back) | `shadcn-nsh` `Sheet` slide over its scrim. With the window blur, the blur radius grows to 32dp with the slide in (300ms) and starts shrinking (200ms) the moment the sheet starts closing (`panel.unblur`), so it is gone with the sheet | Sheet instant; the blur follows the system animator scale, so it is instant too when animations are off |

### 快捷面板 (desktop tray)

| Change | Motion | Reduced motion |
|---|---|---|
| Panel opens / closes (icon click, Escape, focus lost, 全部设置) | The platform's own popup window show and hide (`kind: "popup"`); nothing of the app's | Platform default |

### Sandbox palette

| Change | Motion | Reduced motion |
|---|---|---|
| Palette opens / closes (Ctrl+K, Escape, a choice) | `DialogContent` default `fade` over the scrim | Instant |
| Scene changes after a choice | The app's own transitions for that change (`NavStack`, outcomes); nothing of the sandbox's | Same |

### Diagnostics: overview and 日志与报文 page

| Change | Motion | Reduced motion |
|---|---|---|
| Log entry card pressed / hovered on overview | `Pressable` wash (`instant`), then platform-native `NavStack` push (`hidesBottomBarWhenPushed` slides the bottom bar away on mobile) | Wash instant; platform default push |
| Header `复制` → `已复制` (2 s, then back) | `Button` press scale (`fast`, soft settle), icon swap `Copy` → `Check` and label change (`base`) | No scale, instant swap |
| Header `清空日志` icon button pressed | `IconButton` press scale (`fast`, soft settle); clears buffer and swaps list to empty state | No scale, instant |
| Sort button (`最新在前` ↔ `最旧在前`) pressed | `Button` press scale (`fast`, soft settle); sort icon (`ArrowDownWideNarrow` ↔ `ArrowUpNarrowWide`) and label swap in place | No scale, instant |
| Type `Select` opens / closes | `shadcn-nsh` `Select`: popover fade on desktop, bottom sheet on mobile | Instant |
| `暂停` ↔ `继续` pressed | `Button` press scale (`fast`, soft settle); pause status banner rises 4pt and fades in (`motion.enter.rise`) while paused | No scale, instant banner |
| `未解码 N` quick filter pill pressed | `Button` press scale (`fast`, soft settle); variant swaps in place | No scale, instant |
| Log row pressed / hovered | `CollapsibleTrigger` (`listRow`: hover wash + active fill, no scale/stretch); chevron rotates 180° (`instant`); `CollapsibleContent` reveals detail height on `motion.revealSpring` | Wash instant; chevron & detail swap instantly |
| Live log entries arrive | None: dense live protocol stream updates in place (or stays frozen while paused and increments the paused count) | Same |

### Device home: read again, disconnect, HyperOS integration

| Change | Motion | Reduced motion |
|---|---|---|
| Pull down (touch screens) | The platform's pull-to-refresh spinner stays while the read-back runs (`Page` `refreshing`) | Same |
| 重新读取 pressed (desktops) | The icon turns into a `Spinner` and the button disables until the read-back ends | Spinner rests |
| 断开连接 pressed | The Device tab returns to the scan list with the stack's own transition | Instant |
| `⋯` → HyperOS 集成… | The page pushes like the `更多设置` subpages; a pick moves the `Tabs` indicator, no outcome | Instant |

## Decisions and open points

- The nshm feeds Rust state to TSX with listeners (`onState`, `onScan`, `onLog`, each returning a stop) plus
  `snapshot()` getters; the store reads the getters again after every call it makes.
- `gainLevel` (0..=2, labelled 1..=3) and `hearingProtection` (0..=6) take their ranges from the encoders, as the
  model table has no option list for them; labels are numbers until RoseLink's names for the steps are known.
- Tap control binds only double and triple taps, the only slots `3c` has; touch keeps every slot the model lists.
- An RS Common V2 preset of 5 (bass boost) is picked by writing bass boost at the reported level, or the first one.
- The model table has no "audio mode and multipoint share one state" flag; see `audioMultipointCoupled`.
