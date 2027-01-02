---
name: nsh-miuix
description: Build Xiaomi HyperOS 4 / Miuix cross-platform apps on Native Shell (NSH) 0.12 using nsh-miuix (TSX or pure Rust). Covers ThemeScope & Monet HCT palettes, 50+ exported components (incl. TextFieldPreference, GlassActionBar, autoInsets), three-tier design tokens, 920 variable icons, and nsh.json setup. 使用 nsh-miuix 在 Native Shell (NSH) 0.12 上构建小米 HyperOS 4 / Miuix 跨平台应用（支持 TSX 与纯 Rust），涵盖 ThemeScope 与莫奈 HCT 调色板、50+ 组件（含 TextFieldPreference、GlassActionBar、autoInsets）、三层设计令牌、920 枚可变字重图标与 nsh.json 配置。
---

# nsh-miuix Skill (Native Shell 0.12)

Use this skill when building or maintaining TSX or pure Rust Native Shell (`nsh 0.12+`) applications with **`nsh-miuix`**, a single safe Rust `nshm` native module (`#[native_module("nsh-miuix")]`) natively implementing the Xiaomi HyperOS 4 design language aligned with `compose-miuix-ui/miuix` **`0.9.5-rc08`**.

See [`references/patterns.md`](references/patterns.md) for the Monet effective `ColorSpec` table, single-accounting inset rules, preference selection guide, and verification checklist.

## Implementation Principles

- **Choose controls by action & surfaces by material**: Use `*Preference` rows inside `<Card>` for settings, `GlassActionBar`/`BlurSurface` for frosted OS4 chrome, and `Dialog`/`BottomSheet` for modal tasks.
- **Give each state one owner**: Keep checked/selected/value state in a single signal or Rust state handle; pass callbacks (`onChange`, `onSelect`, `onOpenChange`) instead of mirroring state in multiple places.
- **Account for each obstruction once**: Prefer `<ScrollSync>` + `<ScrollArea autoInsets>` (or explicit `topInset`/`bottomInset`, never both); let `Dialog`/`BottomSheet` isolate their own IME and status-bar handling.
- **One action, one outcome**: Keep each row, button, and overlay action tied to one clear, predictable result.

## 1. Install & `nsh.json` Setup

```sh
# Recommended (crates.io)
nsh add nsh-miuix

# Or from GitHub
nsh add github:ShintoKosei/nsh-miuix
```

The root `<ThemeScope surface>` automatically syncs Miuix semantic tokens to NSH global tokens (`set_tokens`), so Tailwind utilities (`bg-background`, `text-foreground`, `border-border`) and native dialogs work out of the box without a `theme.json`:

```json
{
  "name": "My Miuix App",
  "id": "com.example.miuixapp",
  "version": "0.1.0",
  "dependencies": {
    "nsh-miuix": "0.4"
  }
}
```

If you want static `theme.json` overrides, copy `themes/default.json` into your app repo and set `"theme": "./theme.json"` in `nsh.json`.

## 2. Root `ThemeScope` & Monet Dynamic Palette

Always wrap the root tree in `<ThemeScope surface>` (or `theme_scope().surface(true)` in Rust) to apply Miuix surface tokens, bundled 4-weight Chinese `MiSans`, dynamic scrollbars, and optional Monet HCT palettes:

```tsx
<ThemeScope
  class="w-full h-full flex-1 min-h-0 flex-col"
  appearance={dark() ? "dark" : "light"} // omit to follow OS
  themeStyle="os4"                       // "os4" (frosted glass) | "os3" (classic)
  monetEnabled={monet()}
  monetKeyColor={1}                      // 0=Default, 1=Blue, 2=Green, 3=Purple, 4=Yellow, 5=Orange, 6=Pink, 7=Teal
  monetPaletteStyle={0}                  // 0=TonalSpot, 1=Neutral, 2=Vibrant, 3=Expressive, 4=Rainbow, 5=FruitSalad, 6=Monochrome, 7=Fidelity, 8=Content, 9=Cmf
  monetColorSpec={1}                     // 0=Spec2021, 1=Spec2025 (styles 0..3), 2=Spec2026 (Cmf)
  globalScale={1.0}                      // 0.8..=1.1 spring-animated scale
  enableScrollEndHaptic
  enableGestureScroll={false}
  surface
>
  {children}
</ThemeScope>
```

## 3. Exported Component Quick Reference (50+ Elements)

Import from `"nsh-miuix"` in TSX or `use nsh_miuix::*;` in Rust:

| Family | Components & Key Props / Events |
| :--- | :--- |
| **Shell & Navigation** | `Scaffold` (`topBar`, `glassRail`, `navigationRail`, `topCapsule`, `bottomBar`, `floatingBottomBar`, `floatingActionButton`, `fabPosition`, `floatingToolbar`, `snackbar`), `TopAppBar` (`title`, `largeTitle`, `large`, `glass`, `progressiveBlur`, `hideTitle`, `navigation`, `actions`, `bottom`, `showAlternateButtons`, `alternateNavigation`, `alternateActions`), `NavigationBar` / `NavigationBarItem` (`floating`, `glass`, `displayMode`, `capsuleMaxWidth`, `trailingAction`, `showTrailingAction`), `NavigationRail` / `NavigationRailItem` / `TopNavigationCapsule`, `NavStack` (`open`, `transitionStyle`: `"miuix"\|"aosp"\|"expansion"`, `enableCornerClip`, `enableDim`, `enableSwipeBack`, `base`, `onSwipeBack`), `TabDeck` / `TabPane` (`active`, `snap`, `userScroll`, `gestureMode`, `onChange`), `TabRow` / `Tab` (`value`, `variant`: `"default"\|"contour"\|"glass"\|"glassNeutral"\|"glassSegmented"`, `scrollable`, `onChange`), `BreadcrumbBar` (`items`, `variant`, `fadingEdgeLength`, `onSelect`) |
| **Actions** | `Button` (`variant`: `"default"\|"primary"\|"destructive"\|"ghost"`, `size`, `loading`, `disabled`, `onPress`), `TextButton`, `IconButton` (`icon`, `glass`, `onPress`), `FloatingActionButton` (`icon`, `glass`, `hidden`, `onPress`), `FloatingToolbar` (`visible`, `position`, `orientation`, `glass`) |
| **Inputs & Selection** | `Switch` (`checked`, `onChange`), `Checkbox` (`checked`, `indeterminate`, `onChange`), `RadioGroup` / `Radio` (`value`, `onChange`), `Slider` / `VerticalSlider` (`value`, `min`, `max`, `steps`, `keyPoints`, `showKeyPoints`, `onChange`, `onChangeEnd`), `RangeSlider` (`start`, `end`, `onChange`), `NumberPicker` (`value`, `min`, `max`, `itemHeight` default `42`, `wrapAround`, `padZero`, `suffix`, `onChange`), `TextField` (`value`, `label`, `clearable`, `maxLength`, `error`, `masked`, `onChange`, `onSubmit`), `SearchBar` (`value`, `expanded`, `onChange`, `onExpandedChange`, `onSearch`), `ColorPicker` (`colorSpace`: `"hsv"\|"okhsv"\|"oklab"\|"oklch"`, `showAlpha`, `showHex`), `ColorPalette` (`rows`, `hueColumns`, `showAlpha`, `showHex`) |
| **Preferences & Menus** | `BasicComponent`, `ArrowPreference` (`title`, `summary`, `endText`, `bottom`, `onPress`), `SwitchPreference`, `CheckboxPreference`, `RadioButtonPreference` (`selected`, `onSelect`), `SliderPreference` (`valueText`, `value`, `min`, `max`, `onChange`), `TextFieldPreference` (`title`, `summary`, `value`, `defaultValue`, `placeholder`, `disabled`, `maxLength`, `masked`, `startAction`, `endAction`, `insideMargin`, `onChange`, `onSubmit`), `DropdownPreference` (`items`, `groups`, `windowMode`, `onChange`, `onChangeGroup`), `SpinnerPreference` (`mode`: `"popup"\|"dialog"`, `items`, `groups`, `centerInContent`, `onChange`), `DropdownMenu` / `DropdownMenuItem` / `DropdownMenuSeparator` / `DropdownMenuSub` / `DropdownMenuSubTrigger` (`trigger`, `anchorIcon`, `placement`, `align`, `checked`, `destructive`, `onSelect`) |
| **Overlays & Feedback** | `Dialog` (`open`, `title`, `summary`, `cancelText`, `confirmText`, `destructive`, `centerInContent`, `closeOnEscape`, `onOpenChange`, `onConfirm`, `onCancel`; status-bar translucency & IME auto-lift), `BottomSheet` (`open`, `title`, `showHandle`, `showConfirm`, `centerInContent`, `closeOnEscape`, `onOpenChange`, `onConfirm`; status-bar translucency, downward drag-to-close, nested scroll handoff & IME lift), `Snackbar` (`open`, `message`, `variant`, `position`, `actionLabel`, `dismissible`, `durationMs`), `Toaster` (`items`, `maxVisible`, `position`, `onAction`, `onDismiss`), `Tooltip` (`trigger` for mobile long-press auto-dismiss, `placement`, `align`, `open`), `RichTooltip` (`trigger`, `title`, `text`, `actionLabel`, `onAction`), `ProgressIndicator` (`variant`: `"linear"\|"circular"\|"infinite"`, `value`, `indeterminate`, `looping`), `MorphOverlay` / `MorphTrigger` (`originX/Y/Width/Height`) |
| **Display & Icons** | `Surface` (`sharedElement`, `sharedBounds`, `sharedScope`, `sharedResize`), `Card` (`variant`, `shape`, `padded`, `pressFeedback`: `"none"\|"sink"\|"tilt"`, `sharedElement`, `sharedBounds`, `sharedScope`, `sharedResize`, `onPress`, `onLongPress`), `Collapsible` (`open`), `ScrollArea` (`orientation`, `mode`, `autoInsets`, `topInset`, `bottomInset`, `overscroll`, `pullToRefresh`, `fadingEdgeLength`, `fadingEdgeStart`, `fadingEdgeEnd`, `onScroll`, `onRefresh`), `ScrollSync`, `MiuixText` (`textType` 14 presets, `tone`, `weight`, `bgClipText`, `gradientFrom`, `gradientVia`, `gradientTo`, `gradientAngle`, `fontVariationSettings`), `SmallTitle` (`text`), `Badge` (`variant`, `dot`, `text`), `HorizontalDivider` / `VerticalDivider`, `Icon` (`name`, `size`, `pixelSize`, `weight`, `wght` `150..700`, `spin`, `sharedElement`, `sharedScope`, `sharedResize`), `Icons.names()` / `Icons.category(name)`, `AnimatedCheckmark` |
| **OS4 Glass & Blur** | `GlassNavigationRail` (`expanded`, `visible`, `active`, `items`, `secondaryItems`, `showBadges`, `onSelect`, `onExpandedChange`), `GlassActionBar` (`items`, `visible`, `enterDelayMs`, `height`, `maxWidth`, `glass`, `onAction`), `GlassSearchOverlay` (`open`, `value`, `showResults`, `scrollOffset`, `onChange`, `onOpenChange`), `BlurSurface` (`mode`: `"texture"\|"foreground"\|"progressive"`, `direction`, `blurRadius`, `brightness`, `contrast`, `saturation`, `noiseCoefficient`, `blendLayers`, `backdropImage`, `edgeStroke`, `edgeStrokeSize`), `BgEffectSurface` (`variant`: `"os2"\|"os3"`, `dynamic`) |

## 4. Three-Tier Design Tokens

1. **Tier 1 Seeds**: `radius` (`16px`), `spacing` (`4px`), `font-size` (`16px`), `control-height` (`42px`), `control-height-touch` (`48px`), `duration` (`180`).
2. **Tier 2 Semantic (53 Light/Dark colors)**: `primary`, `surface`, `on-surface`, `surface-container`, `surface-container-high`, `on-surface-variant-summary`, `error`, `success`, `outline`, `divider-line`, `window-dimming`, plus `glass-*` OS4 tokens.
3. **Tier 3 Component tokens**: automatically derived from Tier 1/2 so `ThemeScope tokens={{ primary: "#ff6700" }}` cascades to buttons, sliders, rings, and switches.
4. All translucent tokens use CSS `rgba(r, g, b, a)`. Regenerate `themes/default.json` after Rust token edits via `NSH_MIUIX_WRITE=1 cargo test --test integration tokens`.

## 5. Key NSH 0.12 Rules

- **TSX Signals**: Call `sig()` (never `sig.get()`); bind reactive JSX expressions directly (`checked={flag()}`); `<TextField>` emits `onChange={(e) => val.set(e.value)}`.
- **Page Layout Pattern**: Wrap `<TopAppBar>` + `<ScrollArea>` inside `<ScrollSync>` for zero-bridge scroll coupling; group `*Preference` rows inside `<Card>` (`16px` clipped corners) beneath `<SmallTitle text="..." />`.
- **Mobile Gestures, IME & Tooltips**: `BottomSheet` supports downward drag-to-close with inner `ScrollArea` handoff and automatic IME lift out of the box (always handle `onOpenChange` to sync `open`); for touch-screen long-press support (`1500ms` auto-dismiss + light haptic), wrap triggers via `<Tooltip trigger={<IconButton ... />}>Hint</Tooltip>` (or `tooltip().trigger(...).child(...)` in Rust).
- **Rust Overlays & Pointer Events**: Never place `pointer_events(PointerEvents::None)` inside `.style_when(...)` (bind `.pointer_events(move || ...)` directly); always add `.inset_0()` on full-window `overlay()` hosts; wrap nested `Slot` placements in a plain `view()`.
