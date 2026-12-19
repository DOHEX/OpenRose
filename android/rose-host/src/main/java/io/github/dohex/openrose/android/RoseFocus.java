package io.github.dohex.openrose.android;

import android.app.Notification;
import android.content.Context;
import android.graphics.drawable.Icon;
import android.os.Bundle;
import android.provider.Settings;
import android.util.Log;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * HyperOS's focus notification and super island, as extras on the connection notification
 * (docs/architecture.md 6.3; field names as the SystemUI plugin of HyperOS 4 reads them). A
 * system without them ignores the extras and shows the notification as it is. Without
 * Xiaomi's permission (or the LSPosed module's, 6.4) HyperOS shows it as a plain notification
 * too: {@code filterWhenNoPermission} is not set.
 *
 * <ul>
 *   <li>Focus notification: title, battery and noise mode, the headphones icon, and the noise
 *       button.
 *   <li>Big island: the headphones icon with the left earbud's battery, then the right one's.
 *   <li>Small island, beside another app's island: the headphones icon in a ring that shows the
 *       lower earbud's battery.
 * </ul>
 */
final class RoseFocus {
    static final String ACTION_NOISE = "miui.focus.action_noise";
    /** Light strokes, for the island and dark themes. */
    private static final String PIC_LIGHT = "miui.focus.pic_rose";
    /** Dark strokes, for the focus notification in a light theme. */
    private static final String PIC_DARK = "miui.focus.pic_rose_dark";
    private static final int LOW_BATTERY = 20;

    /** What the notification shows; strings in the app's language. */
    static final class Content {
        String title;
        /** The notification's text: battery, then the noise mode. */
        String text;
        /** The short text (always-on display, ticker, big island before any battery): the earbuds' battery, or the connection's state. */
        String islandText;
        /** The earbuds' battery, or -1 for one not reported. */
        int left = -1, right = -1;
        /** The short names of the sides, before each earbud's battery on the big island. */
        String leftLabel, rightLabel;
        /** The lower earbud's battery, or -1. */
        int lowest = -1;
        /** How long the island stays, in seconds. */
        int islandTimeout;
        /** The noise button, or null. */
        Notification.Action noiseAction;
        /** The short label on the focus card's button, or null to use the action's title. */
        String noiseActionTitle;
    }

    /** {@code notification_focus_protocol}: 0 none, 2 focus notification (HyperOS 2), 3 island; once per process. */
    private static int protocol = -1;

    private RoseFocus() {}

    static int protocol(Context context) {
        if (protocol < 0) {
            protocol = Settings.System.getInt(context.getContentResolver(), "notification_focus_protocol", 0);
            Log.i(RoseHost.TAG, "focus notification protocol " + protocol);
        }
        return protocol;
    }

    /** Puts the extras on {@code builder}, where the system has focus notifications. */
    static void apply(Context context, Notification.Builder builder, Content content) {
        int protocol = protocol(context);
        if (protocol < 2) return;
        try {
            Bundle extras = new Bundle();
            extras.putString("miui.focus.param", param(content, protocol >= 3).toString());
            Bundle pics = new Bundle();
            pics.putParcelable(PIC_LIGHT, Icon.createWithResource(context, R.drawable.rose_stat_headphones));
            pics.putParcelable(PIC_DARK, Icon.createWithResource(context, R.drawable.rose_focus_headphones));
            extras.putBundle("miui.focus.pics", pics);
            if (content.noiseAction != null) {
                Bundle actions = new Bundle();
                actions.putParcelable(ACTION_NOISE, content.noiseAction);
                extras.putBundle("miui.focus.actions", actions);
            }
            builder.addExtras(extras);
        } catch (JSONException e) {
            Log.w(RoseHost.TAG, "focus notification", e);
        }
    }

    private static JSONObject param(Content content, boolean island) throws JSONException {
        JSONObject v2 = new JSONObject()
                .put("protocol", 1)
                .put("business", "openrose_connection")
                .put("updatable", true)
                .put("islandFirstFloat", true)
                .put("ticker", content.title + " " + content.islandText)
                .put("tickerPic", PIC_LIGHT)
                .put("aodTitle", content.islandText)
                .put("baseInfo", new JSONObject()
                        .put("type", 1)
                        .put("title", content.title)
                        .put("content", content.text))
                .put("picInfo", new JSONObject()
                        .put("type", 1)
                        .put("pic", PIC_DARK)
                        .put("picDark", PIC_LIGHT));
        if (content.noiseAction != null) {
            String actionTitle = content.noiseActionTitle != null
                    ? content.noiseActionTitle
                    : content.noiseAction.title.toString();
            v2.put("actions", new JSONArray().put(new JSONObject()
                    .put("type", 2)
                    .put("action", ACTION_NOISE)
                    .put("actionTitle", actionTitle)
                    .put("actionTitleColor", "#FF000000")
                    .put("actionTitleColorDark", "#FFFFFFFF")));
        }
        if (island) v2.put("param_island", island(content));
        return new JSONObject().put("param_v2", v2);
    }

    /**
     * The big island has the left earbud's battery in area A, by the headphones icon, and the
     * right one's in area B: each area fits about four characters, so the two do not fit in one.
     * The small island (shown only beside another app's island) is the icon in a ring with the
     * lower battery.
     */
    private static JSONObject island(Content content) throws JSONException {
        JSONObject icon = new JSONObject().put("type", 1).put("pic", PIC_LIGHT);
        JSONObject a = new JSONObject().put("type", 1).put("picInfo", icon);
        JSONObject big = new JSONObject().put("imageTextInfoLeft", a);
        if (content.left < 0 && content.right < 0) {
            a.put("textInfo", new JSONObject().put("title", content.islandText));
        } else {
            if (content.left >= 0) a.put("textInfo", side(content.leftLabel, content.left));
            if (content.right >= 0) big.put("textInfo", side(content.rightLabel, content.right));
        }
        JSONObject small = content.lowest < 0
                ? new JSONObject().put("picInfo", icon)
                : new JSONObject().put("combinePicInfo", new JSONObject()
                        .put("picInfo", icon)
                        .put("progressInfo", new JSONObject()
                                .put("progress", content.lowest)
                                .put("colorReach", content.lowest <= LOW_BATTERY ? "#FF3B30" : "#34C759")
                                .put("colorUnReach", "#33FFFFFF")));
        return new JSONObject()
                .put("islandProperty", 1)
                .put("islandTimeout", content.islandTimeout)
                .put("bigIslandArea", big)
                .put("smallIslandArea", small);
    }

    /** One earbud's battery: the side as the small text before it. */
    private static JSONObject side(String label, int percent) throws JSONException {
        return new JSONObject().put("frontTitle", label).put("title", percent + "%");
    }
}
