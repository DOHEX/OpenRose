# OpenRose app design

The NSH app for ROSE / ROSESELSA headphones (`docs/architecture.md` §3.3, §4). One TSX app, extended by the nshm in
`ext/openrose`, styled with `nsh-miuix` (Xiaomi HyperOS 4 / Miuix native Rust nshm).

## Targets

| Target | Now | Notes |
|---|---|---|
| Desktop (Linux; macOS and Windows with the same code) | yes | Pointer and keyboard first. Miuix controls with `ThemeScope` (`surface`, `themeStyle` `"os4"` when global blur is active or `"os3"` otherwise). Own title bar (`TitleBar`, system bar hidden, 52pt matching Miuix `TopAppBar`). Single persistent Miuix `Scaffold`: floating OS4 frosted glass `NavigationRail` (`250pt`, collapsible to centered `TopNavigationCapsule`) when blur is active or docked solid `NavigationRail` (`240pt`) when blur is off / unavailable (Linux) at `≥600pt`, narrows to Miuix `NavigationBar` (`floating` capsule by default, or `docked` in appearance settings) `<600pt`. |
| Mobile (iOS, Android) | Android (in progress) | Layouts are one readable column (`Page`, `max-w-xl`, Miuix `ScrollArea`), `nsh-miuix` scales controls to touch heights, `NavPage` hides the system toolbar (`headerVisible={false}`) while keeping predictive back / swipe back and renders Miuix `ScrollSync` + `TopAppBar` (large collapsing title on root tabs, following `ThemeScope`'s `themeStyle` for OS4 `progressiveBlur` + auto-glass `IconButton`s vs OS3 solid fill), and the bottom tab bar shares the same single Miuix `Scaffold` + `NavigationBar` (`floatingBottomBar` capsule by default, or `docked` in appearance settings), with root `Page`s reserving 78pt above the floating capsule (docked bars sit in normal flow) and using Miuix default 12px spacing with `ScrollArea` default fading edges (`0`). |
| Web, TUI | no | |

Window: 820 × 640 default, 340 × 480 minimum. Nothing scrolls horizontally.

On macOS the hidden-style title bar is 52pt (matching Miuix `TopAppBar` and vertically centering `TopNavigationCapsule`): the 14pt traffic lights sit inside the floating glass rail's top-left padding (`controlsOffset { x: 24, y: 19 }`).

## Product

- **Primary task:** see the state of the headphones and change a setting with confidence about what happened.
- **Navigation and object:** three top-level tabs (`设备`, `诊断`, `设置`), each backed by its own flat `NavStack` (at `horizontalSizeClass() === "regular"` Miuix `Scaffold` with `floatingNavigationRail` floats a 250pt OS4 frosted glass `NavigationRail` over the full-width mounted tab stacks—keeping `12pt` outer margin so `railInset` is `262pt`, with no vertical divider line—and collapses via its `◫` toggle or `⌘\`/`Ctrl+\` into a centered top frosted glass `TopNavigationCapsule`; the rail's header aligns its `◫` icon center and app title on the exact vertical spines of the `NavigationRailItem` icon and label below, using Miuix symbols throughout, and its footer shows the connected device as a flat divider-separated status row that becomes an accessible `BaseButton` only when navigating back from another tab or subpage; compact widths show a bottom bar, hidden when a tab pushes a subpage):
  - **设备:** root switches between the scan list (when disconnected) and the connected device home (a `ModelView` from the model table: transient connecting/reading status strip while `progress` is `connecting` or `connected` — leaving once `loaded` — battery, noise control, EQ, connection & audio, a `更多设置` card, a standalone `HyperOS 集成` card below it when applicable, and a full-width destructive `断开连接` button at the end, above the firmware line). On touch screens pulling the home down reads every capability again (`重新读取`); the desktops have no pull, so their header carries `切换设备` and `重新读取` icon buttons (68pt), while mobile headers keep only the single `切换设备` icon button (44pt) so the title stays clear of trailing actions. `更多设置` rows push capability-gated hardware subpages (`触控与手势`, `声音与提示音`, `佩戴与麦克风`, `查找设备`), while `HyperOS 集成` stays visually separate as a standalone app/system-integration card.
  - **HyperOS 集成 page** (Android, `state().lsposed`, and a model whose `noiseModes` have both `normal` and `wind`; `src/state/hyperos.ts`): what Xiaomi's screens mean by their noise modes on this device (docs/architecture.md 5.2). Xiaomi has 关闭 / 降噪 / 通透; 「关闭」对应 picks 关闭 (normal, the default) or 风噪, kept per device address. These are the app's choices, not the device's settings: `Item` + `Choice`, never `Setting`, so no pending and no write outcome, and they take effect at once. Later HyperOS options (the disguised model, a device left undisguised, the system's own connection pop-up) belong on this page.
  - **诊断:** root shows the link card and `换通道重连` (one button per transport this host can open the device with) while a device session is active, or the disconnected guide card leading back to `设备` otherwise, followed by the **日志与报文** entry card (total count, undecoded warning count when non-zero, and a one-line preview of the newest entry) and `报告问题` (opens the GitHub issue form filled from the session). Tapping the log card pushes the **日志与报文** subpage (`NavStack`): wide desktop content panes (`paneWidth >= 500pt`, accounting for any expanded floating or docked navigation rail) hold `导出` (`FileDialog.saveFile`), `复制` (copies the currently filtered/searched lines chronologically with `# summary`), and a `清空日志` icon button directly in the header; mobile and narrow desktop panes keep only `复制` (icon button) plus a `⋯` overflow `DropdownMenu` (containing `导出` on desktops or `分享` on mobile via `nsh-extra` `Share`, separated by a divider from destructive `清空日志`), keeping trailing width at 92pt so the compact header title never collides. A compact two-row bar above the virtualized `List` holds a full-width live search (`SearchBar`), then a type `DropdownMenu` (`全部` / `TX` / `RX` / `未解码` / `连接` / `远程` / `流转`, each with count), a directional sort toggle (`最新在前` / `最旧在前`), `暂停` / `继续` (`Button` `sm`) on desktops, a quick `未解码` toggle when non-zero, and the match/total count. On mobile, the log page overlays a bottom-right `FloatingActionButton` (`glass` while live, `primary` while paused, hidden when empty) directly over the list (reusing `AppShell`'s single `Scaffold`) for `暂停` / `继续` and leaves bottom list clearance below the last row. New connections and transport reconnects keep prior entries (1000-line cap) and insert a session-start `连接` boundary line at `+0 ms`, while key handoff moves and failures are recorded under `流转`. Tapping a row expands its inline detail (exact wall-clock time `HH:MM:SS.mmm`, byte count, selectable byte-grouped lowercase hex and decoded summary, plus `复制 hex` / `复制整行`).
  - **设置:** app-wide preferences — 外观 (`AppearanceControl`: color mode 跟随系统 / 浅色 / 深色 through `setColorScheme`, the compact bottom tab bar style 悬浮 / 贴底, and — wherever the host supports backdrop blur, i.e. macOS, Windows, iOS, and Android 13+; hidden on Linux and Android < 13 — a global 背景模糊 switch toggling root `ThemeScope` `themeStyle` between `"os4"` frosted glass and `"os3"` opaque surfaces across bars, popups, dialogs, and panels (on by default); all in `src/state/appearance.ts`, kept in `Storage`), language, connection notification / super island / background running (`NotifyControl`), handoff (`HandoffControl`), on Android, while the LSPosed module is enabled (`state().lsposed`), a 重启作用域 icon button in the header (`ScopeRestartButton`, see below), feedback (`FeedbackControl`: whether a setting that did not take offers a report, on by default, in `src/state/report.ts`, kept in `Storage`), updates (`UpdateControl`, see below), and an `关于` entry row (version + chevron) pushing the About page (OpenRose metadata, repository/issue links, and open-source acknowledgements).
  - On Android also the 快捷面板, a `Sheet` the connection notification opens (`host.params.panel`: its own activity, the same session, no navigation chrome). From Android 12, where the system's cross-window blur is on and global 背景模糊 is enabled, the activity blurs what is behind its window (`host.params.blur`); the panel then lays the theme's scrim at half strength and its fill at 0.78 over the blur (when global 背景模糊 is off, the panel clears the window blur via `panel.unblur` and keeps the opaque card and full scrim). The header row carries the device name, the phase badge and a `secondary` `sm` 全部设置 button (opens the full app; read aloud as 打开完整设置), as 扫描设备 sits in the device list's header; the panel runs to the screen's bottom edge, its body scrolling under the gesture bar with the safe area as the body's last padding.
  - The panel's activity hosts the same bundle with `host.params.panel`: the root is the panel alone, on a transparent window, and it shows once the store holds Rust's state (at once with Rust).
  - On the desktops, a click on the tray icon opens the same 快捷面板 content (`QuickPanelContent`) in a `popup` window beside the icon (`src/pages/TrayPanel.tsx`): below macOS's menu bar, above Windows' taskbar, placed by the window manager on Linux. Escape or losing the focus closes it, as does a second click on the icon; 全部设置 closes it and brings up the main window. The tray's menu stays on the secondary click and refreshes lazily on `onMenuOpen` right before it opens. The window is transparent and the panel wears the popup surface (overlay edge, popup corner). What shows through is the panel view's, following its round corners (a window `backdrop` would fill the square window): Liquid Glass (`glassEffect: "regular"`) on macOS 26 and later, as its menu bar popups are; the popover material behind the window on earlier macOS; on Windows 11 the system blur under the popover color at the glass floor (0.72); elsewhere the opaque overlay fill.
- **Updates** (`docs/adr/0013-update-check.md`, `src/state/update.ts`, `src/lib/version.ts`). Notify only: the app never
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
  the island on, how long it stays (30 秒 / 1 分钟 / 5 分钟 / 1 小时). The app owns both (`src/state/prompt.ts`,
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
    `复制` and `刷新`, and a single-line Miuix `TextField` for another device's code (`粘贴`, `配对`, plus a trailing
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
  (`src/state/report.ts`).

## Foundations

### Theme (`theme.json` + `ThemeScope` + `src/app/theme.ts`)

`theme.json` bridges the Miuix Light/Dark semantic palette and radii (`background` `#F7F7F7` / `#000000`, `card`
`#FFFFFF` / `#242424`, HyperOS blue `primary` `#3482FF` / `#277AF7`, `16px`/`12px`/`10px` radii, plus
`error-container`, `success`, `warning`, `info`, `divider-line`/`line`, `window-dimming`, and `glass-popup-border`) to
NSH Tailwind utilities, `token()`, native alerts, and `site/`, leaving all component-level tokens to `nsh-miuix`'s
built-in defaults. `App.tsx`, `sandbox/Sandbox.tsx`, and `TrayPanel.tsx` wrap their root trees in `nsh-miuix`'s `<ThemeScope>`
(with `surface` on opaque windows, `surface={false}` on transparent popup/panel windows) so bundled `MiSans`, OS4 frosted
glass popups, dynamic scrollbars, and light/dark `setColorScheme` cascade to every component. `src/app/theme.ts` exposes
reactive `token()` color readers for custom surfaces (`AppBar`, `Screen`, `QuickPanel`, `TrayPanel`, `TabBar`,
`BatteryCard`, `StatusBadge`, `Diagnostics`, `HandoffPair` QR canvas).

### UI Components (`nsh-miuix` + minimal `src/ui/` helpers)

Pages and feature components import Miuix controls directly from `nsh-miuix`:
`ThemeScope`, `Scaffold`, `TopAppBar`, `ScrollSync`, `Card`, `SmallTitle`, `Button`, `IconButton`, `Tooltip`, `Switch`, `SwitchPreference`, `CheckboxPreference`,
`DropdownPreference`, `BasicComponent`, `ArrowPreference`, `NavigationBar` / `NavigationBarItem`,
`NavigationRail` / `NavigationRailItem` / `TopNavigationCapsule`, `TabRow` / `Tab`, `VerticalSlider`, `ProgressIndicator` (`linear` and
`infinite`), `Badge`, `Collapsible`, `Dialog`, `DropdownMenu` / `DropdownMenuItem`, `TextField`, `SearchBar`,
`ScrollArea`, `HorizontalDivider`, `VerticalDivider`, `Icon`, and `MiuixText`.
Shell and platform primitives not owned by `nsh-miuix` (`NavStack`, `NavPage`, `createNavStack`, `TitleBar`,
`Sheet`, `Command`, `Link`, `Button`)
come directly from `nsh/base` and are styled with Miuix tokens. UI icons come from `nsh-miuix`'s built-in
`miuix-icons-symbol` variable glyphs (`<Icon name="..." />`), with `nsh-icon-lucide` kept only for the desktop tray
icon (`desktop.ts`).

`src/ui/` keeps only OpenRose-specific helpers that complement `nsh-miuix`:
- `Section`: optional `SmallTitle` above a Miuix `Card`.
- `Alert`, `Empty`, `Skeleton`, `StatusBadge`: Miuix-styled feedback and placeholder helpers (`Alert` wraps `Card`; `StatusBadge` delegates all filled tones to `nsh-miuix` `Badge` with `ThemeScope` token overrides).
- `AppBar`: 52pt borderless Miuix-style window title bar (`nsh/base` `TitleBar` + Miuix `IconButton` with `Tooltip` + `MiuixText` + floating `railInset` clearance) for desktops and web.
- `Screen`: `nsh/base` `NavPage` with `AppBar` in its `header` slot on desktops/web, and `headerVisible={false}` + Miuix `ScrollSync` + `TopAppBar` (collapsing large title on roots, `progressiveBlur` + auto-glass `IconButton`s on scroll, automatic `Scaffold` `overlay_start` clearance on tablets) on iOS and Android while preserving native predictive back / swipe back.
- `Page`: centered `max-w-xl` container inside Miuix `ScrollArea` (wrapped in `Screen`'s `ScrollSync` on all platforms so `ScrollArea` handles floating-rail clearance, safe areas, smooth wheel gliding, elastic overscroll, boundary haptics, dynamic capsule scrollbar on desktops, native pull-to-refresh, `topInset` under overlaid mobile `TopAppBar`, and Miuix default 12px card rhythm without fading-edge `saveLayer` overhead).
- `confirm`: Miuix `Dialog`-backed confirmation helper (`ConfirmHost` mounted inside `AppShell`'s `Scaffold` with `centerInContent`, supporting `destructive` styling).
- `TabBar`: backed by `nsh-miuix` `NavigationBar` (`role="tablist"`) / `NavigationBarItem` inside `Scaffold`'s `bottomBar` slot across all platforms — `floating` (default: OS4 capsule with liquid drag-scrub indicator, switching `"glass-nav-bar-background"` between OS4 translucent glass and opaque `card` when `blur` is toggled) or `docked` (normal-flow full-width bar with top hairline).
- `motion`: spring entrance motion specs (`spring.snappy`, `spring.gentle`) and `nsh-presence` transition specs (`presence.rise`) for list row staggers, alerts, and write outcomes.

## Copy

zh and en are complete; the app follows the system's language (`src/app/i18n.ts`) until the user picks one. Keys describe intent (`write.unconfirmed`), never a screen coordinate.

## Sandbox (`sandbox/Dev.tsx`, `sandbox/Sandbox.tsx`, `sandbox/`)

`App.tsx` (shipped in every release and nightly build), `sandbox/Dev.tsx`, and `sandbox/Sandbox.tsx` all delegate to the shared
`src/app/bootstrap.tsx` (`mountApp`), so startup initialisation never drifts. `App.tsx` never imports `sandbox/`, keeping
release and nightly bundles completely free of demo code.

- **Single-app Android / desktop dev (`sandbox/Dev.tsx`, `cargo xtask android --dev --run`)**: starts on the real Rust `Rose`
  backend like the shipped app. Tapping the version row in **关于** five times switches the runtime `Rose` proxy
  (`src/rose/native.ts`) onto the stand-in session (`sandbox/rose.ts`) without disconnecting the real hub; tapping five
  times again — or choosing `退出演示模式（返回真实设备）` in the palette — restores the real backend immediately.
- **Instant demo mode (`sandbox/Sandbox.tsx`, `cargo xtask sandbox [--mobile | --tui]`)**: installs the same controller with
  demo mode active from launch to inspect every registered model and state without a device.

While demo mode is active, Ctrl+K (⌘K) on desktop — or the bottom-left floating glass `Tune` button above the bottom bar on touch
devices (`!isDesktopAvailable`) — opens a `Command` palette in a `Dialog`: the exit item, the stage (scan list,
connecting, handshaking, responding, loaded, lost, failed), the reported values (typical, low battery and charging,
unreported), how writes end (confirmed, mismatch, unconfirmed, send failed), the handoff holder, Android / HyperOS host
states (connection prompt: super island / focus / none; background running: unrestricted / restricted guide), the
language, the appearance, an update offer (none, or a newer stable, beta or nightly release: `update.ts`'s offer, so no
check runs), and every model from `Rose.models()` grouped by family and form factor. Values come from each model's
capabilities and option lists (`sandbox/values.ts`). The stand-in answers every call itself — including connection
notification, battery settings, and LSPosed scope restart — and only `Rose.model`, `Rose.models`, and
`Rose.capabilityOf` reach the nshm (the model table), so demo mode never touches Bluetooth or the app's handoff state.
Development only: its labels are not translated, and its snapshots count the LSPosed module as enabled, so the HyperOS
integration page and scope restart dialog show for the models they apply to.

The model list in the palette is grouped by family, then form factor, in table order within a group, because a `Command`
group's items must be adjacent; model ids that share one RoseLink name (`CERAMICS-X`) show their id, and branches their
prefix. The stand-in does what the device does: writing a custom EQ curve first selects the custom preset slot.

Live screens: `nsh test testing/.live/screens.test.tsx --target linux`, from `app/`, connects to the i5 near the machine (read-only: handshake and refresh, no setters) and saves a screenshot of every screen in light and dark under `testing/.live/shots/`. It lives in a hidden directory so the plain headless `nsh test` (no hardware) does not pick it up.

## Motion inventory

### Navigation & Adaptive Shell

| Change | Motion | Reduced motion |
|---|---|---|
| Top-level tab / sidebar switch | Cross-fade (`TabLayer`): the incoming tab's stack rises to the top and fades in over the outgoing one (`motion.base`), which stays put under it and leaves layout (`display: none`) once covered, keeping its pages. Sibling sections fade rather than slide (Design Guides) | Instant swap |
| Push / pop inside `NavStack` | Platform-native `NavStack` transition | Platform default |
| Sidebar / compact tab press & hover | `nsh-miuix` `NavigationRailItem` / `NavigationBarItem` `MiuixIndication` wash (`NavigationRail` `.follow()` active pill; `TopNavigationCapsule` liquid stretch pill; `NavigationBar` liquid drag-scrub pill when floating glass) | Instant |
| Floating sidebar collapse ⇄ top capsule | `nsh-miuix` `Scaffold` native cross-space spring morph (`NavigationRail` ⇄ `TopNavigationCapsule`) and right-pane `railInset` clearance update | Instant |
| Sidebar connected-device footer hover & press (when away from Device home) | Miuix `BasicComponent` native `MiuixIndication` wash inside concentric `--radius-sm` clip; non-interactive at rest on Device home | Instant |
| App `TabBar` selection moves | `nsh-miuix` `NavigationBar` liquid drag-scrub capsule glides natively to the tab; mobile selection haptic | Instant |
| Mobile `TopAppBar` scroll collapse | `nsh-miuix` `ScrollSync` + `TopAppBar` damped spring large-to-small title crossing (`1/3`), `progressiveBlur` fade-in, and `IconButton` circular glass capsule fade-in (`300ms`) | Instant |
| Bottom bar hide / show on level-2 push | `nsh-miuix` `Scaffold` `showBottomBar` native presence spring across all platforms: OS4 scale (`0.60 ↔ 1.0`) + opacity when `floating`, slide + opacity when `docked`, then unmounts it; returns the same way | Instant |
| Page scroll reaches its top / bottom | Miuix `ScrollArea` cubic elastic overscroll rebound and boundary haptic | Platform default |

### 外观 card

| Change | Motion | Reduced motion |
|---|---|---|
| Color mode picked | `TabRow` sliding indicator; the whole app switches appearance at once (`setColorScheme`) | Instant |
| Tab bar style picked | `TabRow` sliding indicator; `Scaffold` + `TabBar` swaps between floating capsule and docked bar | Same |
| 背景模糊 toggled (where backdrop blur is available: macOS, Windows, iOS, Android 13+) | `nsh-miuix` `SwitchPreference`; root `ThemeScope` switches `themeStyle` between `"os4"` frosted glass and `"os3"` opaque (bars, popups, dialogs, floating rail ↔ docked rail), and toggles desktop `TrayPanel` / Android `QuickPanel` window blur | Same |
| Linux or below Android 13 (API 33) | No 背景模糊 switch; the app stays in opaque `"os3"` mode. The headless Android test runtime reports API level 0 | Same |

### 语言 card: language select

| Change | Motion | Reduced motion |
|---|---|---|
| Trigger pressed / list opens & closes | `nsh-miuix` `DropdownPreference`: OS4 frosted glass arc popup with anchor blur and animated checkmark | Instant |
| Language picked | Copy and trigger label update in place, no motion | Same |
| 跟随系统 picked, or the system's language changes while it is | Same: the app shows the first of the system's preferred languages it has (any Chinese → 简体中文, otherwise English): `setLocale(null)`, with the Chinese tag `zh` so `zh-Hans-CN` and `zh-TW` reach it | Same |

### 通知 card: connection prompt

| Change | Motion | Reduced motion |
|---|---|---|
| Switch pressed / toggled | `nsh-miuix` `Switch`: Folme spring thumb travel & press bloom | Instant |
| Hint under the switch changes (弹出 / 只留在通知栏) | Text swap in place, no motion: the switch beside it already moves | Same |
| Island time row appears / leaves with the switch | `LayoutAnimation.easeInEaseOut()` for that update: the rows below glide, the row fades, `base` | Instant |
| Island time selection moves | `Tabs` sliding selection, `base` | Instant |
| Card appears when the platform reports the system | None: the snapshot arrives with the first frame of the page | Same |

### Write status & report offer

| Change | Motion | Reduced motion |
|---|---|---|
| Write in flight (`pending`) | Leading 24×24 `startAction` icon slot (`SettingIcon`, or `WriteBadge` on remote quick controls) swaps in place (`motion.enter.swap`) to a 20×20 Miuix `ProgressIndicator` (`infinite`) — zero layout shift, stays inside row hover indication | Instant swap, spinner rests |
| Write confirmed (`confirmed`) | Swaps in place (`motion.enter.swap`) to a matching 20×20 green ring (`border-2 border-success bg-success/12`) whose inner `AnimatedCheckmark` draws its stroke (`300ms`), holds `1800ms`, then swaps back to the resting icon | Instant swap, checkmark pre-drawn |
| Write did not take (`mismatch`, `unconfirmed`, refusal) | `LayoutAnimation.easeInEaseOut()` glides rows below while a tinted inset callout (`rounded-(--radius-md)`, `bg-error-container` or `bg-warning/10`) enters/leaves via `Presence` (`motion.presence.rise`) | Instant |
| Offer appears under a mismatch / unconfirmed outcome | Rises 4pt and fades in with `nsh-presence` `Presence` (`motion.presence.rise`) | Instant |
| 报告 pressed → 已打开 / 已复制 | Text swap in place, the buttons leave with it, no motion | Same |
| 不再提示 pressed, or the outcome closed | Drops 4pt and fades out through `nsh-presence` `Presence` (`motion.presence.rise`, `fast`) | Instant |

### Handoff: 流转 card on the scan list

| Change | Motion | Reduced motion |
|---|---|---|
| `切到本机` pressed | `nsh-miuix` `Button` spring press sink | No scale |
| Claim running | `Button` `pending`: the label stays, a spinner takes the leading slot | Spinner rests |
| Last move changes (a new `last.seq`) | The status line rises 4pt and fades in (`motion.enter.rise`, `fast`, ease-out), keyed by `seq` | Instant |
| Card appears / leaves (headphone learnt, connected here) | None: it follows the snapshot; connecting here leaves the list for the device home through `followNav` | Same |
| Where the headphone is changes (holder moves, a device goes offline) | None: the line under the name swaps its text in place | Same |

### Handoff: 流转 card in settings

| Change | Motion | Reduced motion |
|---|---|---|
| `添加设备…` row pressed / hovered | `Pressable` wash (`instant`), then the `NavStack` push | Wash instant |
| Remove button pressed | `IconButton` press scale 0.95, `fast` | No scale |
| Removal confirmed | Miuix `Dialog` (`destructive` confirm); then `LayoutAnimation.easeInEaseOut()` for that update: the row leaves, rows below glide, `base` | Instant |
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
| Code rejected before sending (not a pairing code) | The `TextField` row shakes once (native `"shake"`) and shows its native error border and message | No shake, border and message only |
| Paired from the other side while the code shows | The code card's content swaps to the paired state, rising in (`motion.enter.rise`) | Instant |

### Settings header: 重启作用域 (Android, module enabled)

The header's icon button opens a `Dialog` listing the scope's apps as checkboxes, all picked; 重启 kills the picked ones as root. The dialog stays: each picked app's row turns into its outcome (已重启 / 已结束，下次使用时启动 / 未在运行，下次启动时载入模块 / 部分进程未能结束), an unpicked one reads 已跳过, and 完成 closes it. A restart that could not run puts an `Alert` above the list, which stays pickable, and 重启 becomes 重试: no su to run (no root, or KernelSU / APatch not granted, which ask nothing) says to grant OpenRose superuser access in the manager; su refusing or not answering says to allow OpenRose in the root manager.

| Change | Motion | Reduced motion |
|---|---|---|
| Header button pressed | The icon turns into a `Spinner` while the scope loads, then the `Dialog` fades in over the scrim | Dialog instant, spinner rests |
| An app unpicked / picked | `nsh-miuix` `CheckboxPreference` full-row indication, spring bounce & animated checkmark; 重启 disables with none picked | Instant |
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
| 自动检查更新 toggled | `nsh-miuix` `Switch` Folme spring; the hint swaps its text | Instant |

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
| Panel opens / closes (notification, swipe down, scrim, back) | Miuix-styled `nsh/base` `Sheet` slide over its scrim. With the window blur, the blur radius grows to 32dp with the slide in (300ms) and starts shrinking (200ms) the moment the sheet starts closing (`panel.unblur`), so it is gone with the sheet | Sheet instant; the blur follows the system animator scale, so it is instant too when animations are off |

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
| Log entry card pressed / hovered on overview | `Pressable` wash (`instant`), then platform-native `NavStack` push (with `Scaffold` hiding the compact bottom bar) | Wash instant; platform default push |
| Header `复制` → `已复制` (2 s, then back) | `Button` / `IconButton` press feedback, icon swap `Copy` → `Ok` (and label change on wide desktop) | No scale, instant swap |
| Header `⋯` overflow menu (mobile & narrow desktop `<500pt` pane) opens / closes | `nsh-miuix` `DropdownMenu`: OS4 frosted glass transform popup from `More` anchor, grouping `导出` / `分享` and separated destructive `清空日志` | Instant |
| Header `清空日志` (wide desktop button or overflow menu item) pressed | Clears buffer and swaps list to empty state | Instant |
| Sort button (`最新在前` ↔ `最旧在前`) pressed | `Button` press scale (`fast`, soft settle); sort icon (`Sort1` ↔ `Sort2`) and label swap in place | No scale, instant |
| Type `DropdownMenu` opens / closes | `nsh-miuix` `DropdownMenu`: OS4 frosted glass transform popup | Instant |
| `暂停` ↔ `继续` pressed | `Button` press scale (`fast`, soft settle); pause status banner rises 4pt and fades in (`motion.enter.rise`) while paused | No scale, instant banner |
| `未解码 N` quick filter pill pressed | `Button` press scale (`fast`, soft settle); variant swaps in place | No scale, instant |
| Log row pressed / hovered | `nsh-miuix` `Card` (`showIndication`, native `MiuixIndication` hover & press wash inside `16px` clipped corners); chevron swaps `PageDown` ↔ `PageUp`; `Collapsible` expands/collapses detail beneath `HorizontalDivider` | Wash instant; chevron & detail swap instantly |
| Live log entries arrive | None: dense live protocol stream updates in place (or stays frozen while paused and increments the paused count) | Same |

### Device home: transient phase, read again, disconnect, HyperOS integration

| Change | Motion | Reduced motion |
|---|---|---|
| Transient phase strip (`连接中` / `已连接`) enters and leaves once `loaded` | Rises 4pt and fades in / out via `nsh-presence` `Presence` (`motion.presence.rise`) | Instant |
| Pull down (touch screens) | The platform's pull-to-refresh spinner stays while the read-back runs (`Page` `refreshing`) | Same |
| 重新读取 pressed (desktops) | The icon turns into a `Spinner` and the button disables until the read-back ends | Spinner rests |
| 断开连接 pressed | The Device tab returns to the scan list with the stack's own transition | Instant |
| Standalone `HyperOS 集成` card pressed | `ArrowPreference` wash (`instant`), then `NavStack` push; a pick moves the `Tabs` indicator, no outcome | Instant |

### 查找设备 (`FindSettingsPage` and compact remote card)

The dedicated find page presents an acoustic hero stage (`Card` with native concentric acoustic ripples expanding from the ringing channel—left, right, both, or the centered headset—and calm static rings at rest), paired side-by-side L/R spatial cards on TWS models showing reported battery and in-case state, a global primary action that promotes `停止响铃` to a full-width destructive button while ringing (while keeping `停止响铃` reachable at rest for protocols that never report ringing status), `WriteStatus`, and a quiet safety footnote. `RemoteDevicePage` uses the compact inline card (`<FindSection compact />`) with per-ear ringing labels and the same active/destructive button hierarchy.

| Change | Motion | Reduced motion |
|---|---|---|
| Acoustic stage ripple while ringing (`findLeft` / `findRight` reported true) | Three staggered UI-thread concentric rings (`motion.ripple`, `2100ms` ease-out, `0 / 700 / 1400ms` stagger, `scale 0.46 → 1`, `opacity 0.55 → 0`) in theme `primary` | Ripples omitted; static highlighted concentric rings |
| Node glyph switches (`Earphones` / `BluetoothHeadphones` ↔ `SoundWave`) | `motion.enter.swap` (`base`, `spring.snappy`) | Instant swap |
| Stage status headline changes (`准备就绪` ↔ `左耳正在响铃` / `右耳正在响铃` / `双耳正在响铃`) | Rises 4pt and fades in (`motion.enter.rise`, `fast`, `spring.snappy`), keyed by active side(s) | Instant swap |
| Primary global action flips (`双耳同时响铃` / `开始响铃` ↔ destructive `停止响铃`) | `LayoutAnimation.easeInEaseOut()` around the write; Miuix `Button` press sink | Instant swap, no scale |
| Ear card / compact button hover & press | `nsh-miuix` `Button` native wash and press sink | Instant, no scale |
| Write status pending or error | Triggered action `Button` shows native `loading` while pending; errors enter/leave via `WriteStatus` `Presence` (`motion.presence.rise`) with `LayoutAnimation.easeInEaseOut()` | Spinner rests; instant error swap |

## Decisions and open points

- The nshm feeds Rust state to TSX with listeners (`onState`, `onScan`, `onLog`, each returning a stop) plus
  `snapshot()` getters; the store reads the getters again after every call it makes.
- `gainLevel` (0..=2, labelled 1..=3) and `hearingProtection` (0..=6) take their ranges from the encoders, as the
  model table has no option list for them; labels are numbers until RoseLink's names for the steps are known.
- Tap control binds only double and triple taps, the only slots `3c` has; touch keeps every slot the model lists.
- An RS Common V2 preset of 5 (bass boost) is picked by writing bass boost at the reported level, or the first one.
- The model table has no "audio mode and multipoint share one state" flag; see `audioMultipointCoupled`.
