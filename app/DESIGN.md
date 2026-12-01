# OpenRose app design

The NSH app for ROSE / ROSESELSA headphones (`docs/architecture.md` §3.3, §4). One TSX app, extended by the nshm in
`../nshm/openrose`. This file is the app's design standard; the NSH Design Guides say what must be true, this says
how OpenRose looks and moves.

## Targets

| Target | Now | Notes |
|---|---|---|
| Desktop (Linux; macOS and Windows with the same code) | yes | Pointer and keyboard first. Compact controls, 32pt default height. Own title bar (system bar hidden). |
| Mobile (iOS, Android) | Android (in progress) | Layouts are one readable column (`Page`, `max-w-xl`) and every control already has `pointer-coarse:` minimum heights of 44pt, so the same screens work. `AppBar` pads its top by the safe area (below the status bar) and its row by the side insets; `Page` pads its content by the side and bottom insets (cutout, gesture bar). On phones the device menu becomes a sheet and `NavPage` titles replace `AppBar`. |
| Web, TUI | no | |

Window: 460 × 800 default, 340 × 480 minimum. Below ~380pt the segmented controls wrap their labels; nothing scrolls
horizontally.

## Product

- **Primary task:** see the state of the headphones and change a setting with confidence about what happened.
- **The object:** one connected device (a `ModelView` from the registry). Screens: 设备列表 → one device with three
  sections (主页, 更多设置, 诊断).
- **Everything is driven by the model**, never by a model id: a control exists when `ModelView.capabilities` has it,
  its options are `ModelView`'s lists. The audio-mode / multipoint coupling notice follows
  `ModelView.audioMultipointCoupled` (`rose/model.ts`, `audioMultipointCoupled`).
- **State has one owner.** The session lives in Rust. The UI mirrors it (`rose/store.ts`) and owns only the write in
  flight per capability. A control shows the value the device *reported*, never the value just written.
- **Honesty about writes.** A write is pending, then one of: confirmed (the device reported the value), mismatch (it
  reported another), unconfirmed (no report), or refused (invalid, firmware, transport, closed). Nothing says "done"
  for a write alone. Capabilities whose validation level is `static` carry the 实验性 badge.

## Foundations

### Tokens (`theme.json`, shadcn `cssVars`)

Raw colors exist only in `theme.json` (and in the SVG icon files, which are tinted templates).

| Role | Tokens |
|---|---|
| Surfaces | `background`, `card`, `popover`, `muted`, `secondary`, `accent` (hover / pressed wash) |
| Text | `foreground`, `muted-foreground`, `*-foreground` |
| Action | `primary`, `primary-hover`, `primary-active` (the one default commit of an area) |
| Status | `success`, `warning`, `destructive`; always with an icon or text |
| Structure | `border`, `input`, `ring` (focus), `thumb` (switch / slider thumb) |
| Radius | `radius` 8pt (controls, popups), `radius-card` 12pt (cards, notices), `radius-inset` 6pt (inside a padded 8pt container: the segmented selection, menu items), `radius-sm` 4pt (badges), `radius-round` (circles, thumbs, tracks) |

Light is warm off-white with a rose primary; dark is a warm near-black with a lighter rose. Both are balanced by
construction: every token has a value in both appearances.

### Type, spacing, size

- Type: `text-xs` (12, captions, badges, log), `text-sm` (14, rows, controls), `text-base` (16, titles), `text-xl`
  (20, battery value). Two weights: normal and `font-medium` / `font-semibold`. `font-mono` only for the raw log.
- Spacing: Tailwind steps only. Parts of a control `gap-1`/`gap-2`, one group `gap-3`, groups `gap-4`, sections
  `gap-6`. Rows are `px-4 py-3` on one icon lane (`size-6`) and one text spine; the end lane holds a value, a switch,
  a badge or a chevron.
- Control sizes (`sm` 24, `md` 32, `lg` 40pt; 44 / 44 / 48 with a coarse pointer): height, padding, text, icon and gap
  move together in `ui`.

### The `ui` layer (`src/ui/`)

Features import from `src/ui`, never from `nsh/base`, and never write colors, radii or font sizes.

| Component | Wraps | Notes |
|---|---|---|
| `Icon` | `Image` (SVG, tinted from a token) | One family, Lucide geometry; `assets/icons/*.svg`. Decorative: hidden from screen readers. |
| `Button`, `IconButton` | `Button` | Variants default / primary / secondary / outline / ghost / danger; sizes sm / md / lg; `loading`. Icon-only needs a label. |
| `Switch` | `Switch` | Thumb slides. |
| `Segmented` | `Tabs` + `Tab` | Native sliding indicator. Used for ≤ 4 options. |
| `Select` | `Select` | > 4 options and touch-slot actions; popup as wide as the trigger. |
| `Slider` | `Slider` | EQ bands. Sends on release. |
| `Menu`, `MenuItem`, `MenuLabel`, `MenuSeparator` | `Menu` | One popup surface shared with `Select`. |
| `confirm` | `AlertDialog` | Only for the find-device tone. |
| `Row`, `Section` | `Button` / views | The list pattern: icon lane, title (+ badge), description, end lane, content below. |
| `Badge`, `Notice`, `Empty`, `Skeleton`, `Spinner`, `Separator`, `Surface`, `Page`, `AppBar` | views / `TitleBar` | `AppBar` is the window's own title bar. |

Not built because no screen needs them yet: `Input`, `Textarea`, `Field`, `Checkbox`, `Tooltip`, `Popover`, `Sheet`,
`Toast`, `Avatar`. They join `ui` with the first feature that needs one. `src/pages/Gallery.tsx` shows every built
component in its variants, sizes and states; it is not routed in the shipped app (mount it from a scratch `App` to
review a new control).

## Motion

### Tokens (`src/ui/motion.ts`)

| Token | Value | For |
|---|---|---|
| `instant` | 120ms | hover wash, color change |
| `fast` | 180ms | press, control state, a result rising in |
| `base` | 240ms | moving into place: selection sliding, thumb, screen change |
| `slow` | 360ms | reveals: popup opening, a list row's entrance |
| Easing | `ease-out` entering, `ease-in-out` between two places, soft settle `cubic-bezier(0.22, 1, 0.36, 1)` for presses and the thumb |
| Distance | 4pt label / result, 8pt popup / row, 16pt screen |
| Press scale | 0.97 button, 0.95 icon button; rows deepen their wash instead |

Every transition class carries `motion-reduce:transition-none`; every motion made with `createMotion` lands at its end
at once under reduced motion (native); the spinner and the skeleton rest.

### Motion inventory

Written before the code of each screen. "Verified" says how the line was checked: **T** headless test, **S** running
app (Linux GTK, screenshots / `nsh test --target linux`), **C** by construction (class or token that the native layer
applies; not observable in a still).

**All screens (shell)**

| Change | Motion | Reduced motion |
|---|---|---|
| Hover on any pressable | Wash to `muted` / `accent`, `instant`, ease-out | no transition, wash still shows |
| Press on a button | Scale 0.97 + deeper wash, `fast`, soft settle | no scale |
| Press on an icon button | Scale 0.95, `fast` | no scale |
| Press on a row | Wash deepens to `accent`, `instant` | same |
| Keyboard focus | Ring appears (`focus-visible:ring-2`), no motion | same |
| Device list ↔ device | The new screen slides in 16pt from the direction of travel and fades, `base` (forward into a device, back to the list) | instant |
| Section change (主页 / 更多设置 / 诊断) | The shell stays; one selection pill slides to the chosen tab (native indicator, `base`, ease-in-out); the content cross-fades in, `base` | pill jumps, content instant |
| Menu / select opens | Grows from the top: scale 0.97, slides 8pt, fades, `slow`, settle; leaves in 4pt, faster | instant |

**设备列表**

| Change | Motion | Reduced motion |
|---|---|---|
| Scanning | Button shows a spinner and `扫描中`; rows below are three breathing skeletons (`glow`, 2s loop) | spinner and skeletons rest |
| Results arrive | Rows rise 8pt and fade in, `slow`, 50ms apart, capped at 10 rows; once per row (rows are keyed by address, a rescan that finds the same device replays nothing) | instant |
| Result replaces skeleton | Skeleton unmounts as the rows mount (no cross-fade; the rows' entrance carries it) | instant |
| Empty state | Static | – |
| Connecting / connected badge | Spinner inside `连接中`, then the badge swaps to `已连接` (no motion: text and icon change) | – |
| Failure notice | Drops in 4pt and fades, `fast` | instant |
| Language menu | As menus | – |

**设备主页**

| Change | Motion | Reduced motion |
|---|---|---|
| Phase badge (连接中 → 已连接 → 加载完成) | Spinner while connecting; text and icon swap, no animation (a state, not a transition) | spinner rests |
| Battery value arrives | Skeleton (breathing) replaced by the number; the bar width transitions, `base`, ease-in-out | instant |
| Battery changes (a new report) | Bar width glides, `base`; the number swaps in place | instant |
| Noise mode / EQ / audio mode choice | The selection pill slides, `base`; nothing moves before the device reports (the control keeps the reported value) | pill jumps |
| Level control appears or goes away (the mode changed) | `LayoutAnimation.easeInEaseOut` before the update that changes the mode, so the rows around it glide | jump |
| Switch toggled | Thumb slides 16pt, track color cross-fades, `base`, soft settle | instant |
| Write pending | Spinner + `写入中…` rise in, `fast` | spinner rests |
| Write outcome | Replaces pending: icon + text rise in 4pt, `fast`; confirmed clears itself after 4s, the others stay until dismissed or the next write | instant |
| Notices (lost link, untested model) | Drop in 4pt and fade, `fast` | instant |
| Coupling note | Static (it is an explanation, not an event) | – |

**更多设置**

| Change | Motion | Reduced motion |
|---|---|---|
| Per-slot select opens | As selects | – |
| ANC cycle switch toggled | As switches | – |
| Find device pressed | `AlertDialog` (the platform's own alert); the `正在响铃` badge appears when the device reports ringing, no animation | – |
| Write pending / outcome | As the home | – |
| Spatial sub-controls appear (when spatial audio turns on) | Appear with the reported value, no animation: they depend on a device report, not on the user's press | – |

**诊断**

| Change | Motion | Reduced motion |
|---|---|---|
| Validation ↔ raw log | Segmented pill slides; content swaps (no animation: a view switch inside one section) | pill jumps |
| Log lines arrive | None: lines arrive many times a second; the newest is on top and the list keeps the reader's place | – |
| Filter change | Pill slides; list swaps | pill jumps |
| Copy | Glyph swaps copy → check and the label to `已复制`, 2s, then back; no animation (a label that changes) | – |

## Copy

zh-CN is the default; en is complete. Keys describe intent (`write.unconfirmed`), never a screen coordinate.

Lexicon: 设备 (device), 耳机 (the headphones / earbuds), 型号 (model), 电量 (battery), 降噪 / 通透 / 关闭 / 风噪 (noise
modes), 档位 (level), 写入中 / 设备已报告新值 / 设备报告了不同的值 / 已写入，设备没有回报 (write states), 实验性
(experimental), 静态 / 已读取 / 已写入 / 已确认生效 (verification levels). A write is never described as the device
having done something unless the device reported it.

## Accessibility

- Every action works by keyboard: Tab order is visual order; arrows move inside a segmented control and menus;
  Enter / Space press; Escape closes menus and selects. Focus rings are `focus-visible` (keyboard only).
- Roles and names: icon-only buttons have `accessibilityLabel`; segmented controls are tab lists named by their
  purpose; each battery cell reads as one label (`左耳 87%`, `充电盒 设备未提供`); write status is a text role.
- Nothing relies on color alone: status badges and outcomes carry an icon and words; low battery also says `电量低`.
- Text scales (no fixed text heights), and rows wrap.

## Decisions and open points

- The nshm feeds Rust state to TSX with listeners (`onState`, `onScan`, `onLog`, each returning a stop) plus
  `snapshot()` getters; NSH 0.7.2 cannot return a `Signal` from a module function (the docs describe a later API).
  The store reads the getters again after every call it makes, so a missed push cannot leave the UI behind.
- `gainLevel` and `hearingProtection` are shown, not edited: the registry has no option list for them.
- The registry has no "audio mode and multipoint share one state" flag; see `audioMultipointCoupled`.
