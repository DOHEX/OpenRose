# OpenRose app design

The NSH app for ROSE / ROSESELSA headphones (`docs/architecture.md` §3.3, §4). One TSX app, extended by the nshm in
`ext/openrose`, styled with `shadcn-nsh` (`github:aningdev/shadcn-nsh`) using its built-in **Apple** theme.

## Targets

| Target | Now | Notes |
|---|---|---|
| Desktop (Linux; macOS and Windows with the same code) | yes | Pointer and keyboard first. Compact Apple desktop controls. Own title bar (`TitleBar`, system bar hidden). |
| Mobile (iOS, Android) | Android (in progress) | Layouts are one readable column (`Page`, `max-w-xl`), `shadcn-nsh` scales controls to touch heights on coarse pointers, and `AppBar` / `Page` pad by `safeAreaInsets`. |
| Web, TUI | no | |

Window: 460 × 800 default, 340 × 480 minimum. Nothing scrolls horizontally.

## Product

- **Primary task:** see the state of the headphones and change a setting with confidence about what happened.
- **The object:** one connected device (a `ModelView` from the registry). Screens: 设备列表 → one device with three
  sections (主页, 更多设置, 诊断); on Android also the 快捷面板, a `Sheet` the connection notification opens
  (`host.params.panel`: its own activity, the same session).
- **Everything is driven by the model**, never by a model id: a control exists when `ModelView.capabilities` has it,
  its options are `ModelView`'s lists. The audio-mode / multipoint coupling notice follows
  `ModelView.audioMultipointCoupled` (`rose/model.ts`, `audioMultipointCoupled`).
- **Background running (Android, HyperOS).** Where the battery saver freezes the app (`Snapshot.batteryRestricted`),
  the home leads with a guide to the app's battery settings (dismissable for good), and the 通知 card keeps a
  后台运行 row with the current state. Both follow what the system reports when the user returns.
- **Connection prompt (Android).** Where the system has focus notifications or the super island
  (`Snapshot.island`), the 通知 card has a switch for popping the connection up (超级岛 / 焦点通知), and, with
  the island on, how long it stays (30 秒 / 1 分钟 / 5 分钟 / 1 小时). The app owns both (`src/prompt.ts`,
  `Storage`) and hands them to the platform at start and on each change. Off, the notification still exists (the
  foreground service needs it) but stays quiet in the shade. 系统原生弹窗 comes with model spoofing (phase 5).
- **State has one owner.** The session lives in Rust. The UI mirrors it (`rose/store.ts`) and owns only the write in
  flight per capability. A control shows the value the device *reported*, never the value just written.
- **Honesty about writes.** A write is pending, then one of: confirmed (the device reported the value), mismatch (it
  reported another), unconfirmed (no report), or refused (invalid, firmware, transport, closed). Nothing says "done"
  for a write alone. Capabilities whose validation level is `static` carry the 实验性 badge.

## Foundations

### Theme (`theme.json` + `shadcn-nsh/themes/apple`)

`app/theme.json` matches `shadcn-nsh`'s Apple theme (`systemBackground` white/black, `systemBlue` primary `#007AFF`,
`continuous` corners, 0.5px hairline borders, and Apple glass/surface tokens). `App.tsx` and `Gallery.tsx` activate
`selectTheme(apple)` at startup so every `shadcn-nsh` component wears the Apple theme.

### UI Components (`shadcn-nsh` + minimal `src/ui/` helpers)

Pages and feature components import standard shadcn-named UI primitives directly from `shadcn-nsh`:
`Card` (`CardHeader`, `CardTitle`, `CardContent`, `CardFooter`), `Button`, `IconButton`, `Switch`, `Slider`, `Tabs`
(`TabsList`, `TabsTrigger`), `Select` (`SelectTrigger`, `SelectValue`, `SelectContent`, `SelectItem`), `Menu`
(`MenuTrigger`, `MenuContent`, `MenuItem`, `MenuCheckboxItem`, `MenuLabel`), `Alert` (`AlertTitle`, `AlertDescription`),
`Badge`, `Progress`, `Separator`, `Skeleton`, `Spinner`, `Pressable`, `Empty` (`EmptyHeader`, `EmptyMedia`, `EmptyTitle`,
`EmptyDescription`, `EmptyContent`), and `Sheet` (`SheetContent`).

`src/ui/` keeps only OpenRose-specific helpers that complement `shadcn-nsh`:
- `AppBar`: window title bar (`TitleBar` + `IconButton` + safe-area insets + 0.5px hairline).
- `Page`: centered `max-w-xl` scrollable container with safe-area padding.
- `AppIcon` / `icons.ts`: the app's Lucide SVG asset set tinted from `shadcn-nsh/theme` `colors.*`.
- `confirm`: native `AlertDialog.show` confirmation helper.
- `motion`: entrance motion specs for screen transitions, row staggers, and write outcomes.

## Copy

zh-CN is the default; en is complete. Keys describe intent (`write.unconfirmed`), never a screen coordinate.

## Motion inventory

### 通知 card: connection prompt

| Change | Motion | Reduced motion |
|---|---|---|
| Switch pressed / toggled | `shadcn-nsh` `Switch`: thumb slides, track tints, `fast` | Instant |
| Hint under the switch changes (弹出 / 只留在通知栏) | Text swap in place, no motion: the switch beside it already moves | Same |
| Island time row appears / leaves with the switch | `LayoutAnimation.easeInEaseOut()` for that update: the rows below glide, the row fades, `base` | Instant |
| Island time selection moves | `Tabs` sliding selection, `base` | Instant |
| Card appears when the platform reports the system | None: the snapshot arrives with the first frame of the page | Same |

## Decisions and open points

- The nshm feeds Rust state to TSX with listeners (`onState`, `onScan`, `onLog`, each returning a stop) plus
  `snapshot()` getters; the store reads the getters again after every call it makes.
- `gainLevel` and `hearingProtection` are shown, not edited: the registry has no option list for them.
- The registry has no "audio mode and multipoint share one state" flag; see `audioMultipointCoupled`.
