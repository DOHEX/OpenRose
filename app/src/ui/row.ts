import type { ViewStyle } from "nsh";

/**
 * An `Item` inside a card: the card already pads its content and spaces its rows (gaps, `Separator`s), so the row
 * drops the item's own padding and least height, which its `style` sets (a `class` does not override it). Its rows
 * wrap, so a least height taller than the content leaves the room under it, not around it. A pressable row keeps its
 * `Pressable`'s padding for the finger. `<Item size="sm" style={cardRow}>`.
 */
export const cardRow: ViewStyle = { paddingVertical: 0, paddingHorizontal: 0, minHeight: 0 };
