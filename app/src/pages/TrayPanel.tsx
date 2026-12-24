import { platform, Scroll, View, type Bounds, type Point, type Size } from "nsh";
import { displays, Window } from "nsh/desktop";
import { alpha, colors, control, resolveSurface, rounded, surfaceBorderWidth } from "shadcn-nsh/theme";
import { synced } from "../rose/store";
import { QuickPanelContent } from "./QuickPanel";

const ID = "tray-panel";
const SIZE: Size = { width: 360, height: 520 };

/**
 * The panel's fill over Windows' blur, which only blurs: the theme's glass floor.
 * macOS's glass and materials tint themselves for the appearance, as the system's menus and popovers wear them, so there
 * the panel has no fill of its own.
 */
const BLUR_FILL = 0.72;

/**
 * macOS 26 and later, whose menu bar popups and Control Center are Liquid Glass (`glassEffect`): the panel wears it too.
 * Earlier macOS takes the popover material, blurring what is behind the window, as its popovers did.
 */
const LIQUID_GLASS = platform.os === "macos" && Number(platform.version.split(".")[0]) >= 26;

/**
 * Windows 11 (build 22000), where the panel view draws the system's blur of what is behind the window. Older Windows and
 * Linux draw none: a translucent fill would show the desktop unblurred, so the panel stays opaque.
 */
const WINDOWS_BLUR = platform.os === "windows" && Number(platform.version.split(".")[2] ?? 0) >= 22000;

/**
 * A click on the icon that took the focus from an open panel closes it (`closeOnBlur`) just before `onClick` runs: within
 * this many milliseconds of that close, the click only closed the panel, as a second click on a menu does.
 */
const BLUR_CLICK_MS = 300;

let closedAt = 0;

/**
 * The desktop quick panel: the Android quick panel's content (`QuickPanelContent`) in a popup window at the tray icon,
 * which Escape and losing the focus close. A click while it is open closes it; 全部设置 closes it and runs `openApp`.
 * `icon` is `null` on Linux, where the window manager places it.
 *
 * The window is transparent and the panel inside it wears the popup surface every menu and popover shares (the overlay
 * fill and edge, the theme's popup corner), so its corners are round; the platform draws the window's shadow around
 * that shape, so the panel draws none of its own (`elevation: false`). What shows through is the panel view's (`glassEffect`,
 * `macos` / `windows` `backdrop`), not the window's: a window `backdrop` fills the whole rectangle, its corners showing
 * square past the panel's round ones, where a view's follows the view's corners.
 */
export function toggleTrayPanel(icon: Bounds | null, openApp: () => void) {
  const open = Window.get(ID);
  if (open) {
    open.close();
    return;
  }
  if (Date.now() - closedAt < BLUR_CLICK_MS) return;
  const panelSurface = () => resolveSurface({ layer: "popover", host: "popup", part: "popover", elevation: false });
  const panel = Window.open(
    () => (
      <View
        testID="tray-panel"
        {...panelSurface().platformProps}
        macos={LIQUID_GLASS ? undefined : { backdrop: { material: "popover", blending: "behindWindow", state: "active" } }}
        windows={{ backdrop: { material: "blur" } }}
        style={[
          rounded(control("popup").corner),
          {
            flex: 1,
            overflow: "hidden",
            borderWidth: surfaceBorderWidth(panelSurface().style.borderColor as string | undefined),
          },
          panelSurface().style,
          platform.os === "macos"
            ? { backgroundColor: "transparent", glassEffect: LIQUID_GLASS ? "regular" : "none" }
            : WINDOWS_BLUR
              ? { backgroundColor: alpha(colors.popover, BLUR_FILL) }
              : null,
        ]}
      >
        <If when={synced()}>
          <Scroll class="flex-1" contentClass="p-4">
            <QuickPanelContent
              onOpenApp={() => {
                Window.get(ID)?.close();
                openApp();
              }}
            />
          </Scroll>
        </If>
      </View>
    ),
    {
      id: ID,
      kind: "popup",
      title: "OpenRose",
      defaultSize: SIZE,
      transparent: true,
      defaultPosition: icon ? atIcon(icon) : undefined,
    },
  );
  panel.on("close", () => {
    closedAt = Date.now();
  });
  panel.focus();
}

/** Centered on the icon, on the side of its display with more room (below a menu bar, above a taskbar), kept in the
 * display's visible area. */
function atIcon(icon: Bounds): Point {
  const display =
    displays().find(
      (d) =>
        icon.origin.x >= d.bounds.origin.x &&
        icon.origin.x < d.bounds.origin.x + d.bounds.size.width &&
        icon.origin.y >= d.bounds.origin.y &&
        icon.origin.y < d.bounds.origin.y + d.bounds.size.height,
    ) ?? displays()[0];
  if (!display) return { x: icon.origin.x, y: icon.origin.y + icon.size.height };
  const area = display.visibleBounds;
  const below = icon.origin.y < area.origin.y + area.size.height / 2;
  const x = icon.origin.x + (icon.size.width - SIZE.width) / 2;
  const y = below ? icon.origin.y + icon.size.height + 4 : icon.origin.y - SIZE.height - 4;
  return {
    x: Math.min(Math.max(x, area.origin.x), area.origin.x + area.size.width - SIZE.width),
    y: Math.min(Math.max(y, area.origin.y), area.origin.y + area.size.height - SIZE.height),
  };
}
