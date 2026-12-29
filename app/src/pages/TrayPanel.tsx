import { platform, View, type Bounds, type Point, type Size } from "nsh";
import { displays, Window } from "nsh/desktop";
import { ScrollArea, ThemeScope } from "nsh-miuix";
import { blurEnabled } from "../state/appearance";
import { synced } from "../rose/store";
import { alpha, colors } from "../app/theme";
import { QuickPanelContent } from "./QuickPanel";

const ID = "tray-panel";
const SIZE: Size = { width: 360, height: 520 };
const BLUR_FILL = 0.78;
const LIQUID_GLASS = platform.os === "macos" && Number(platform.version.split(".")[0]) >= 26;
const WINDOWS_BLUR = platform.os === "windows" && Number(platform.version.split(".")[2] ?? 0) >= 22000;
const BLUR_CLICK_MS = 300;

let closedAt = 0;

/**
 * The desktop quick panel: `QuickPanelContent` inside a Miuix-styled transparent popup window beside the tray icon.
 */
export function toggleTrayPanel(icon: Bounds | null, openApp: () => void) {
  const open = Window.get(ID);
  if (open) {
    open.close();
    return;
  }
  if (Date.now() - closedAt < BLUR_CLICK_MS) return;
  const panel = Window.open(
    () => (
      <ThemeScope
        class="w-full h-full flex-1 min-h-0 flex-col"
        themeStyle={blurEnabled() ? "os4" : "os3"}
      >
        <View
          testID="tray-panel"
          macos={
            blurEnabled() && !LIQUID_GLASS
              ? { backdrop: { material: "popover", blending: "behindWindow", state: "active" } }
              : undefined
          }
          windows={blurEnabled() ? { backdrop: { material: "blur" } } : undefined}
          style={{
            flex: 1,
            overflow: "hidden",
            borderRadius: 20,
            borderWidth: 1,
            borderColor: colors.glassPopupBorder,
            backgroundColor: !blurEnabled()
              ? colors.background
              : platform.os === "macos"
                ? "transparent"
                : WINDOWS_BLUR
                  ? alpha(colors.background, BLUR_FILL)
                  : colors.background,
            glassEffect:
              platform.os === "macos" ? (blurEnabled() && LIQUID_GLASS ? "regular" : "none") : undefined,
          }}
        >
          <If when={synced()}>
            <ScrollArea emitScroll={false}>
              <View class="p-4">
                <QuickPanelContent
                  onOpenApp={() => {
                    Window.get(ID)?.close();
                    openApp();
                  }}
                />
              </View>
            </ScrollArea>
          </If>
        </View>
      </ThemeScope>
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
