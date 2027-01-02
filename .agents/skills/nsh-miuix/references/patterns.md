# nsh-miuix Patterns & Architecture Reference (`0.9.5-rc08`)

Modeled on `compose-miuix-ui/miuix-skills` (`0.9.5-rc08`) and adapted for `nsh-miuix` on Native Shell (`nsh 0.12+`).

## 1. Monet Effective `ColorSpec` Table

When `monetEnabled` is `true` on `<ThemeScope>`, the effective Material You / HCT `ColorSpec` is resolved from `(monetPaletteStyle, monetColorSpec)` as follows:

| `monetPaletteStyle` | Enum Name | Effective `ColorSpec` |
| :--- | :--- | :--- |
| `0` | `TonalSpot` | `Spec2021` or `Spec2025` (respects `monetColorSpec`) |
| `1` | `Neutral` | `Spec2021` or `Spec2025` (respects `monetColorSpec`) |
| `2` | `Vibrant` | `Spec2021` or `Spec2025` (respects `monetColorSpec`) |
| `3` | `Expressive` | `Spec2021` or `Spec2025` (respects `monetColorSpec`) |
| `4` | `Rainbow` | `Spec2021` (always) |
| `5` | `FruitSalad` | `Spec2021` (always) |
| `6` | `Monochrome` | `Spec2021` (always) |
| `7` | `Fidelity` | `Spec2021` (always) |
| `8` | `Content` | `Spec2021` (always) |
| `9` | `Cmf` | `Spec2026` (always) |

Key color seeds (`monetKeyColor`): `0=Default`, `1=Blue`, `2=Green`, `3=Purple`, `4=Yellow`, `5=Orange`, `6=Pink`, `7=Teal`.

## 2. Layout & Single-Accounting Insets

Account for each obstruction (top bar, bottom bar, status bar, IME) **exactly once**:

1. **`Scaffold` + `ScrollArea` `autoInsets`**:
   - Prefer `<ScrollSync>` wrapping `<TopAppBar>` + `<ScrollArea autoInsets>` for automatic zero-bridge header coupling and inset accounting.
   - Use explicit `topInset` / `bottomInset` only when the bar height is non-standard or `autoInsets` is disabled; never stack both `autoInsets` and manual padding for the same bar.
2. **Modal Isolation (`Dialog` / `BottomSheet`)**:
   - `Dialog` and `BottomSheet` own their own backdrop, `closeOnEscape`, status-bar translucency, and IME auto-lift.
   - Do not add outer `ScrollArea` bottom insets or duplicate keyboard avoidance wrappers around content inside `Dialog` or `BottomSheet`.
3. **Grouped Cards**:
   - Group related `*Preference` rows inside a single `<Card>` (`16px` clipped corners) beneath `<SmallTitle text="..." />` with `<HorizontalDivider />` between sibling rows.

## 3. Preference Selection Guide

Choose the control that matches the user action:

| Use Case | Recommended Component | Notes |
| :--- | :--- | :--- |
| Static info row or custom `endAction` | `BasicComponent` | Set `interactive={false}` for display-only rows. |
| Navigate to a subpage or open a sheet/dialog | `ArrowPreference` | Supports `endText` summary value and optional `bottom` slot. |
| Inline single-line text editing inside a settings group | `TextFieldPreference` | Direct `value` + `onChange({ value })` / `onSubmit({ value })`; supports `masked`, `maxLength`, `placeholder`, `startAction`, `endAction`. |
| Multi-line, validated, or confirm/cancel text editing | `Dialog` with `TextField` | Keeps validation errors and explicit `Cancel`/`Confirm` actions scoped to the dialog. |
| Small/medium option list (optionally sectioned) | `DropdownPreference` | Supports flat `items` and grouped `groups` (`onChangeGroup`); use `windowMode` for anchored popups. |
| Boolean toggle | `SwitchPreference` / `CheckboxPreference` | Use `SwitchPreference` for immediate on/off settings; `CheckboxPreference` for multi-select lists. |
| Single selection from visible peer rows | `RadioButtonPreference` | Bind `selected` and `onSelect` to a single shared state owner. |
| Continuous numeric adjustment | `SliderPreference` | Supports `valueText`, `keyPoints`, `showKeyPoints`, and `onChangeEnd`. |

## 4. Verification Checklist

Run the appropriate gates after making changes:

```sh
# 1. Rust crate tests (unit + integration)
cargo test

# 2. Gallery TSX typecheck & E2E tests (inside gallery/)
nsh check
nsh test

# 3. Docs build (inside docs/)
bun run docs:build
```
