package io.github.dohex.openrose.android;

import android.app.Activity;
import android.app.Application;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.companion.AssociationInfo;
import android.companion.AssociationRequest;
import android.companion.BluetoothDeviceFilter;
import android.companion.CompanionDeviceManager;
import android.companion.ObservingDevicePresenceRequest;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.content.IntentSender;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.content.res.Configuration;
import android.graphics.drawable.Icon;
import android.net.MacAddress;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.os.RemoteException;
import android.os.SystemClock;
import android.provider.Settings;
import android.util.Log;
import io.github.libxposed.service.IXposedService;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;

/**
 * The app's side of the Rust hub, once per process. Rust hands it every snapshot
 * ({@link #onSnapshot}); from those it keeps {@link RoseService} running while a device is
 * connecting or connected, and draws its notification (docs/architecture.md 6.2): it pops
 * up when a connection starts, then updates in place, silently, with the model, the battery
 * and the noise mode, and opens {@link QuickPanelActivity}. One notification: HyperOS shows
 * a quiet one in full too, so a second would repeat it. A connect that fails, or a control link
 * that drops while the audio link stays, leaves a short notice that goes away by itself; the
 * headphones going into their case leave none. The text is in the language the user picked in
 * the app ({@link #setLanguage}).
 *
 * <p>It also owns what Android keeps between processes: the model of each device that
 * connected (to connect it again with no scan when {@link RoseCompanionService} says it
 * appeared), the companion associations and the app's language. And it tells the hub whether
 * the battery saver may freeze the app (docs/architecture.md 11), each time an activity comes
 * to the front, so the answer is current when the user comes back from the battery settings.
 */
public final class RoseHost {
    static final String TAG = "OpenRose";
    static final int SERVICE_ID = 1;
    /** The notice of a control link that dropped while the audio link stayed, or a connect that failed. */
    private static final int ENDED_ID = 2;
    /** The transient notice of a handoff outcome ("已从 X 切到本机", etc.). */
    private static final int HANDOFF_ID = 3;
    private static final String CONNECTION_CHANNEL = "connection";
    /**
     * The same notification with the connection prompt off (docs/architecture.md 6.5): no
     * pop-up, no focus notification or island; the foreground service still needs it posted.
     */
    private static final String QUIET_CHANNEL = "connection_quiet";
    /** How long the notice of an ended connection stays. */
    private static final long ENDED_SHOWN_MS = 10_000;
    /** How long a handoff outcome notice stays. */
    private static final long HANDOFF_SHOWN_MS = 8_000;
    /**
     * How long a lost control link waits before its notice: the headphones going back into the
     * case drop the control link and the audio link moments apart, in either order.
     */
    private static final long LOST_GRACE_MS = 3_000;
    /**
     * The least time between two updates of the notifications: Android drops an app's posts
     * above about five a second, and a session's handshake brings many snapshots at once.
     */
    private static final long MIN_UPDATE_MS = 500;
    private static final String MODELS = "models";
    private static final String SETTINGS = "settings";
    private static final String LANGUAGE = "language";
    private static final String PROMPT = "prompt";
    private static final String ISLAND_TIMEOUT = "island_timeout";
    /** The island's time on screen before the user picks one (the app's default, as in TSX). */
    private static final int DEFAULT_ISLAND_TIMEOUT_S = 60;
    /** The devices whose off on Xiaomi's screens is wind (upper-case addresses; {@link #setOffAsWind}). */
    private static final String OFF_AS_WIND = "off_as_wind";

    private static RoseHost instance;

    private final Context app;
    private final NotificationManager notifications;
    private final SharedPreferences models;
    private final SharedPreferences settings;
    /** The app's resources in the language the user picked in the app; main thread only. */
    private Context strings;
    private final Handler main = new Handler(Looper.getMainLooper());
    /** The activity in front, for the companion confirmation. Main thread only. */
    private Activity resumed;

    // The last snapshot, main thread only.
    private String link = "idle";
    private String address;
    private String modelName;
    private int left = -1, right = -1, box = -1;
    /** Bit 0 left, bit 1 right, bit 2 case. */
    private int charging;
    private String noise;
    /** A device the system said appeared, until the hub reports its connection. */
    private String expecting;
    /** Companion devices whose audio link the system reported connected, until it reports it gone. */
    private final Set<String> present = new HashSet<>();
    /** What the notifications show (title and text), null with none. */
    private String shown;
    /** When the notifications were last updated (elapsed realtime). */
    private long updated;
    /** An update waits for {@link #MIN_UPDATE_MS} to pass. */
    private boolean updateQueued;
    /** What {@link #reportBattery} last told the hub; null before it did. Main thread only. */
    private Boolean batteryRestricted;
    /**
     * The LSPosed framework's service, while the module is enabled. Set on the main thread;
     * {@link #scopeApps} reads it from a Rust thread.
     */
    private volatile IXposedService xposed;
    /** The disguise state last published for the hooks ({@link RoseDisguise#STATE}). Main thread only. */
    private String published;
    /** {@link #OFF_AS_WIND}, as kept. Main thread only. */
    private Set<String> offAsWind;
    /** Handoff state mirrored from the hub, main thread only. */
    private boolean handoffStandby;
    private String handoffHeadphone;
    private boolean handoffClaiming;
    private int lastHandoffSeq;

    private RoseHost(Context app) {
        this.app = app;
        notifications = app.getSystemService(NotificationManager.class);
        models = app.getSharedPreferences(MODELS, Context.MODE_PRIVATE);
        settings = app.getSharedPreferences(SETTINGS, Context.MODE_PRIVATE);
        strings = localized(settings.getString(LANGUAGE, null));
        offAsWind = new HashSet<>(settings.getStringSet(OFF_AS_WIND, Collections.emptySet()));
        createChannel();
        // The quiet channel of earlier builds.
        notifications.deleteNotificationChannel("service");
        RoseAudioLink.open(app);
        if (app instanceof Application) {
            ((Application) app).registerActivityLifecycleCallbacks(new Front());
        }
        // The hook in com.android.bluetooth tells a running process that an audio link dropped.
        app.registerReceiver(new RoseWakeReceiver(), new IntentFilter(RoseWakeReceiver.ACTION_AUDIO_DROPPED),
                RoseWakeReceiver.PERMISSION, null, Context.RECEIVER_EXPORTED);
        // The disguise hooks forward the noise mode a system screen picked. Their processes hold
        // no permission to require, so the sender's package is checked; Android 14 tells it.
        if (Build.VERSION.SDK_INT >= 34) {
            app.registerReceiver(new NoiseFromSystem(), new IntentFilter(RoseDisguise.ACTION_SET_NOISE),
                    null, null, Context.RECEIVER_EXPORTED);
        }
    }

    /** Called once, by {@link RoseInitProvider}, after the native library is loaded. */
    static void start(Context app) {
        if (instance != null) return;
        instance = new RoseHost(app);
        nativeStart(instance);
        instance.reportCompanions();
        instance.reportBattery();
        // Enabled once LSPosed hands its service ({@link #xposedBound}), which may come later.
        nativeSetLsposed(instance.xposed != null);
        nativeSetFocus(RoseFocus.protocol(app));
        nativeStartHandoff(app.getFilesDir().getAbsolutePath(), deviceName(app));
        // iroh cannot see network changes from native code on Android: a process that moved
        // between Wi-Fi and mobile data kept the old sockets and DNS servers and reached no peer.
        app.getSystemService(ConnectivityManager.class)
                .registerDefaultNetworkCallback(new ConnectivityManager.NetworkCallback() {
                    @Override public void onAvailable(Network network) {
                        nativeNetworkChanged();
                    }
                });
    }

    /** The name the user gave the phone (Settings → About), else its model. */
    private static String deviceName(Context app) {
        String name = Settings.Global.getString(app.getContentResolver(), Settings.Global.DEVICE_NAME);
        return name == null || name.isEmpty() ? Build.MODEL : name;
    }

    static RoseHost get() {
        return instance;
    }

    // ---------------------------------------------------------- from Rust

    /**
     * A new snapshot of the hub, on a Rust thread. {@code link} is idle, connecting,
     * connected, lost or failed; a battery slot the device did not report is -1;
     * {@code charging} has bit 0 for the left earbud, bit 1 for the right one, bit 2 for the
     * case; {@code noise} is the noise mode's name as TSX has it, or null.
     */
    void onSnapshot(String link, String address, String modelKey, String modelName,
                    int left, int right, int box, int charging, String noise) {
        main.post(() -> apply(link, address, modelKey, modelName, left, right, box, charging, noise));
    }

    private void apply(String link, String address, String modelKey, String modelName,
                       int left, int right, int box, int charging, String noise) {
        if (expecting != null) {
            // The hub's snapshot from before the connect asked for it.
            if (link.equals("idle")) return;
            expecting = null;
        }
        boolean wasActive = active(this.link);
        this.link = link;
        this.address = address;
        this.modelName = modelName;
        this.left = left;
        this.right = right;
        this.box = box;
        this.charging = charging;
        this.noise = noise;
        if (link.equals("connected") && address != null && modelKey != null) {
            rememberModel(address, modelKey);
        }
        if (active(link)) {
            if (!wasActive) notifications.cancel(ENDED_ID);
            startService();
            update(!wasActive);
        } else {
            if (wasActive && link.equals("failed")) showEnded();
            if (wasActive && link.equals("lost")) {
                String lost = address;
                main.postDelayed(() -> endedAlone(lost), LOST_GRACE_MS);
            }
            if (handoffStandby) {
                startService();
                update(wasActive);
            } else {
                shown = null;
                app.stopService(new Intent(app, RoseService.class));
            }
        }
        publishState();
    }

    /**
     * Handoff state from the hub, on a Rust thread: keeps {@link RoseService} alive while
     * paired devices exist so this phone answers claims in the background, and posts transient
     * notices when a handoff completes or fails.
     */
    void onHandoff(boolean standby, String headphoneName, boolean claiming,
                   int lastSeq, String lastKind, String lastPeer,
                   int lastReleaseMs, int lastConnectMs, int lastOk, String lastFailure) {
        main.post(() -> applyHandoff(standby, headphoneName, claiming,
                lastSeq, lastKind, lastPeer, lastReleaseMs, lastConnectMs, lastOk, lastFailure));
    }

    private void applyHandoff(boolean standby, String headphoneName, boolean claiming,
                              int lastSeq, String lastKind, String lastPeer,
                              int lastReleaseMs, int lastConnectMs, int lastOk, String lastFailure) {
        boolean wasStandby = handoffStandby;
        handoffStandby = standby;
        handoffHeadphone = headphoneName;
        handoffClaiming = claiming;
        if (needsService()) {
            startService();
            if (!active(link)) update(!wasStandby);
        } else {
            shown = null;
            app.stopService(new Intent(app, RoseService.class));
        }
        if (lastSeq > lastHandoffSeq && lastKind != null) {
            lastHandoffSeq = lastSeq;
            showHandoffEvent(lastKind, lastPeer, lastReleaseMs, lastConnectMs, lastOk, lastFailure);
        }
    }

    /**
     * After {@link #LOST_GRACE_MS}, a control link that is still lost gets its notice only when
     * the device's audio link is still up: that is a real loss. With the audio link gone too the
     * headphones went into their case or out of reach, which needs no notice.
     */
    private void endedAlone(String lost) {
        if (!link.equals("lost") || lost == null || !lost.equalsIgnoreCase(address)) return;
        if (audioConnected(lost)) {
            showEnded();
        } else {
            Log.i(TAG, "control link of " + lost + " ended with its audio link: no notice");
        }
    }

    /**
     * Shows the current snapshot in both notifications, when what they show changed, at most
     * once per {@link #MIN_UPDATE_MS}; a change within that time shows when it has passed, as
     * the latest snapshot then.
     */
    private void update() {
        update(false);
    }

    private void update(boolean force) {
        if (!needsService()) return;
        if (!force) {
            if (updateQueued) return;
            long wait = updated + MIN_UPDATE_MS - SystemClock.elapsedRealtime();
            if (wait > 0) {
                updateQueued = true;
                main.postDelayed(() -> {
                    updateQueued = false;
                    update(false);
                }, wait);
                return;
            }
        }
        String now = active(link)
                ? "active\n" + title() + "\n" + text() + "\n" + noise
                : "standby\n" + handoffHeadphone + "\n" + handoffClaiming;
        if (now.equals(shown)) return;
        shown = now;
        updated = SystemClock.elapsedRealtime();
        notifications.notify(SERVICE_ID, serviceNotification());
    }

    private boolean needsService() {
        return active(link) || handoffStandby;
    }

    private static boolean active(String link) {
        return link.equals("connecting") || link.equals("connected");
    }

    // ------------------------------------------------------ from the system

    /**
     * The system says a companion device's audio link connected ({@link RoseCompanionService}):
     * connect it, when its model is known, with the connection notification up before the link
     * is. Once per appearance: the system repeats "appeared" for a device that never went away,
     * and connecting again then would undo a disconnect the user asked for.
     */
    void deviceAppeared(String address) {
        String upper = address.toUpperCase(Locale.ROOT);
        String modelKey = models.getString(upper, null);
        main.post(() -> {
            if (!present.add(upper)) return;
            if (modelKey == null) {
                Log.i(TAG, "companion " + upper + " appeared; its model is not known yet");
                return;
            }
            if (active(link)) return;
            apply("connecting", upper, modelKey, modelName, -1, -1, -1, 0, null);
            expecting = upper;
            nativeConnect(upper, modelKey);
        });
    }

    /** The system says a companion device's audio link went away: end its session. */
    void deviceDisappeared(String address) {
        main.post(() -> {
            present.remove(address.toUpperCase(Locale.ROOT));
            if (this.address != null && this.address.equalsIgnoreCase(address)) nativeDisconnect();
        });
    }

    /**
     * The LSPosed hook says one of a device's audio profiles dropped
     * ({@link RoseWakeReceiver}): with none left, the device went away.
     */
    void audioDropped(String address) {
        main.post(() -> {
            if (!audioConnected(address)) deviceDisappeared(address);
        });
    }

    // ------------------------------------------------------------ service

    private void startService() {
        if (RoseService.running) return;
        Intent intent = new Intent(app, RoseService.class);
        try {
            app.startForegroundService(intent);
        } catch (RuntimeException e) {
            // Started from the background without an exemption: the session still runs
            // while the process lives, with no notification.
            Log.w(TAG, "foreground service not started", e);
        }
    }

    /**
     * The service's notification: the connection, while a device is connecting or connected.
     * On HyperOS it is also the focus notification and the super island ({@link RoseFocus}),
     * and with the noise mode known it has the noise button.
     */
    Notification serviceNotification() {
        if (!active(link)) return standbyNotification();
        Notification.Builder b = builder().setOngoing(true);
        RoseFocus.Content focus = new RoseFocus.Content();
        focus.title = title();
        focus.text = text();
        focus.islandText = islandText();
        focus.left = left;
        focus.right = right;
        focus.leftLabel = strings.getString(R.string.rose_side_left);
        focus.rightLabel = strings.getString(R.string.rose_side_right);
        focus.lowest = lowest();
        if (link.equals("connected") && noise != null) {
            focus.noiseAction = noiseAction();
            b.addAction(focus.noiseAction);
        }
        if (prompt()) {
            focus.islandTimeout = settings.getInt(ISLAND_TIMEOUT, DEFAULT_ISLAND_TIMEOUT_S);
            RoseFocus.apply(app, b, focus);
        }
        return b.build();
    }

    /**
     * The quiet ongoing notification while no headphone is connected here, kept up only when
     * paired handoff peers exist so this device stays reachable in the background. Never uses
     * the high-priority channel or HyperOS focus island.
     */
    private Notification standbyNotification() {
        Notification.Builder b = new Notification.Builder(app, QUIET_CHANNEL);
        String title = handoffHeadphone != null
                ? handoffHeadphone
                : strings.getString(R.string.rose_handoff_title);
        String text = strings.getString(
                handoffClaiming ? R.string.rose_handoff_claiming : R.string.rose_handoff_standby);
        b.setSmallIcon(R.drawable.rose_stat_headphones)
                .setContentTitle(title)
                .setContentText(text)
                .setContentIntent(panelIntent())
                .setCategory(Notification.CATEGORY_SERVICE)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setShowWhen(false);
        if (handoffHeadphone != null && !handoffClaiming) {
            b.addAction(claimAction());
        }
        return b.build();
    }

    private void showHandoffEvent(String kind, String peer, int releaseMs, int connectMs,
                                  int ok, String failure) {
        String body = formatHandoffEvent(kind, peer, releaseMs, connectMs, ok, failure);
        if (body == null) return;
        String channel = prompt() ? CONNECTION_CHANNEL : QUIET_CHANNEL;
        Notification.Builder b = new Notification.Builder(app, channel);
        String title = handoffHeadphone != null ? handoffHeadphone : title();
        notifications.notify(HANDOFF_ID, b.setSmallIcon(R.drawable.rose_stat_headphones)
                .setContentTitle(title)
                .setContentText(body)
                .setContentIntent(panelIntent())
                .setCategory(Notification.CATEGORY_STATUS)
                .setTimeoutAfter(HANDOFF_SHOWN_MS)
                .setAutoCancel(true)
                .setShowWhen(false)
                .build());
    }

    private String formatHandoffEvent(String kind, String peer, int releaseMs, int connectMs,
                                      int ok, String failure) {
        boolean hasPeer = peer != null && !peer.isEmpty();
        switch (kind) {
            case "in": {
                boolean hasDuration = releaseMs >= 0 || connectMs >= 0;
                String seconds = hasDuration
                        ? String.format(Locale.US, "%.1f",
                        (Math.max(releaseMs, 0) + Math.max(connectMs, 0)) / 1000.0)
                        : null;
                if (hasPeer && seconds != null) {
                    return strings.getString(R.string.rose_handoff_in_from_duration, peer, seconds);
                }
                if (hasPeer) return strings.getString(R.string.rose_handoff_in_from, peer);
                if (seconds != null) return strings.getString(R.string.rose_handoff_in_duration, seconds);
                return strings.getString(R.string.rose_handoff_in);
            }
            case "out":
                return hasPeer
                        ? strings.getString(R.string.rose_handoff_out_to, peer)
                        : strings.getString(R.string.rose_handoff_out);
            case "restored":
                return strings.getString(
                        ok == 0 ? R.string.rose_handoff_restored_failed : R.string.rose_handoff_restored_ok,
                        hasPeer ? peer : "");
            case "failed":
                if ("busy".equals(failure)) {
                    return hasPeer
                            ? strings.getString(R.string.rose_handoff_failed_busy_peer, peer)
                            : strings.getString(R.string.rose_handoff_failed_busy);
                }
                if ("refused".equals(failure)) {
                    return hasPeer
                            ? strings.getString(R.string.rose_handoff_failed_refused_peer, peer)
                            : strings.getString(R.string.rose_handoff_failed_refused);
                }
                if ("connect".equals(failure)) {
                    if (hasPeer && ok == 1) {
                        return strings.getString(R.string.rose_handoff_failed_connect_restored, peer);
                    }
                    if (hasPeer && ok == 0) {
                        return strings.getString(R.string.rose_handoff_failed_connect_lost, peer);
                    }
                    return strings.getString(R.string.rose_handoff_failed_connect);
                }
                if ("audio".equals(failure)) {
                    return strings.getString(R.string.rose_handoff_failed_audio);
                }
                return strings.getString(R.string.rose_handoff_failed_other);
            default:
                return null;
        }
    }

    /** Whether a connection pops up, with the focus notification and the island where the system has them. */
    private boolean prompt() {
        return settings.getBoolean(PROMPT, true);
    }

    /** The notifications' channels, named in the app's language; creating them again renames them. */
    private void createChannel() {
        NotificationChannel connection = new NotificationChannel(CONNECTION_CHANNEL,
                strings.getString(R.string.rose_channel_connection), NotificationManager.IMPORTANCE_HIGH);
        connection.setSound(null, null);
        notifications.createNotificationChannel(connection);
        NotificationChannel quiet = new NotificationChannel(QUIET_CHANNEL,
                strings.getString(R.string.rose_channel_quiet), NotificationManager.IMPORTANCE_LOW);
        notifications.createNotificationChannel(quiet);
    }

    private void showEnded() {
        notifications.notify(ENDED_ID, builder()
                .setTimeoutAfter(ENDED_SHOWN_MS)
                .setAutoCancel(true)
                .build());
    }

    private Notification.Builder builder() {
        String channel = prompt() ? CONNECTION_CHANNEL : QUIET_CHANNEL;
        return new Notification.Builder(app, channel)
                .setSmallIcon(R.drawable.rose_stat_headphones)
                .setContentTitle(title())
                .setContentText(text())
                .setContentIntent(panelIntent())
                .setCategory(Notification.CATEGORY_STATUS)
                .setOnlyAlertOnce(true)
                .setShowWhen(false);
    }

    private String title() {
        return modelName != null ? modelName : strings.getString(R.string.rose_headphones);
    }

    private String text() {
        switch (link) {
            case "connecting":
                return strings.getString(R.string.rose_connecting);
            case "lost":
                return strings.getString(R.string.rose_lost);
            case "failed":
                return strings.getString(R.string.rose_failed);
            default:
                break;
        }
        List<String> parts = new ArrayList<>();
        if (left >= 0) parts.add(strings.getString(R.string.rose_left, left));
        if (right >= 0) parts.add(strings.getString(R.string.rose_right, right));
        if (box >= 0) parts.add(strings.getString(R.string.rose_case, box));
        if (parts.isEmpty()) parts.add(strings.getString(R.string.rose_reading));
        String mode = noiseLabel();
        if (mode != null) parts.add(mode);
        return String.join(" · ", parts);
    }

    /** The short text (always-on display, ticker, big island before any battery): the earbuds' battery, or the state of the connection. */
    private String islandText() {
        if (!link.equals("connected")) return text();
        List<String> parts = new ArrayList<>();
        if (left >= 0) parts.add(strings.getString(R.string.rose_left, left));
        if (right >= 0) parts.add(strings.getString(R.string.rose_right, right));
        if (parts.isEmpty()) return strings.getString(R.string.rose_reading);
        return String.join(" · ", parts);
    }

    /** The lower earbud's battery, or -1 with neither reported. */
    private int lowest() {
        if (left < 0) return right;
        if (right < 0) return left;
        return Math.min(left, right);
    }

    /** Switches to the next noise mode; the same button shows on the island. */
    private Notification.Action noiseAction() {
        Intent cycle = new Intent(RoseNotificationReceiver.ACTION_CYCLE_NOISE)
                .setClass(app, RoseNotificationReceiver.class);
        PendingIntent intent = PendingIntent.getBroadcast(app, 0, cycle,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        return new Notification.Action.Builder(
                Icon.createWithResource(app, R.drawable.rose_stat_headphones),
                strings.getString(R.string.rose_action_noise), intent).build();
    }

    /** The noise button was pressed: Rust picks the next mode and sends it. */
    void cycleNoise() {
        nativeCycleNoise();
    }

    /** Moves the remembered headphone to this phone from the standby notification. */
    private Notification.Action claimAction() {
        Intent claim = new Intent(RoseNotificationReceiver.ACTION_HANDOFF_CLAIM)
                .setClass(app, RoseNotificationReceiver.class);
        PendingIntent intent = PendingIntent.getBroadcast(app, 1, claim,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        return new Notification.Action.Builder(
                Icon.createWithResource(app, R.drawable.rose_stat_headphones),
                strings.getString(R.string.rose_action_claim), intent).build();
    }

    /** The standby notification's "Switch here" button was pressed. */
    void handoffClaim() {
        nativeHandoffClaim();
    }

    private String noiseLabel() {
        if (noise == null) return null;
        switch (noise) {
            case "anc": return strings.getString(R.string.rose_noise_anc);
            case "normal": return strings.getString(R.string.rose_noise_normal);
            case "transparency": return strings.getString(R.string.rose_noise_transparency);
            case "wind": return strings.getString(R.string.rose_noise_wind);
            case "autoAnc": return strings.getString(R.string.rose_noise_auto_anc);
            case "deepAnc": return strings.getString(R.string.rose_noise_deep_anc);
            case "dynamicAnc": return strings.getString(R.string.rose_noise_dynamic_anc);
            default: return null;
        }
    }

    private PendingIntent panelIntent() {
        Intent panel = new Intent(app, QuickPanelActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
        return PendingIntent.getActivity(app, 0, panel,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    // ----------------------------------------------------------- language

    /**
     * The language the user picked in the app (a BCP 47 tag such as {@code zh}), from Rust:
     * the notifications follow it from now on, and it is kept for a process the system starts
     * before the app's screen runs.
     */
    void setLanguage(String tag) {
        main.post(() -> {
            if (tag.equals(settings.getString(LANGUAGE, null))) return;
            settings.edit().putString(LANGUAGE, tag).apply();
            strings = localized(tag);
            createChannel();
            shown = null;
            update();
        });
    }

    /**
     * The connection prompt the user picked in the app, from Rust (docs/architecture.md 6.5):
     * {@code on} pops the notification up and adds the focus notification and island, which
     * stays {@code islandTimeout} seconds; kept, like the language, for a process the system
     * starts before the app's screen runs.
     */
    void setPrompt(boolean on, int islandTimeout) {
        main.post(() -> {
            if (on == prompt() && islandTimeout == settings.getInt(ISLAND_TIMEOUT, DEFAULT_ISLAND_TIMEOUT_S)) return;
            settings.edit().putBoolean(PROMPT, on).putInt(ISLAND_TIMEOUT, islandTimeout).apply();
            shown = null;
            update();
        });
    }

    /**
     * The devices whose off on Xiaomi's screens (device center, the headset settings page)
     * stands for wind, from Rust (docs/architecture.md 5.2); kept for a process a hook starts
     * before the app's screen runs. The connected device's state goes out again in the new
     * encoding.
     */
    void setOffAsWind(String[] addresses) {
        HashSet<String> next = new HashSet<>();
        for (String a : addresses) next.add(a.toUpperCase(Locale.ROOT));
        main.post(() -> {
            if (next.equals(offAsWind)) return;
            settings.edit().putStringSet(OFF_AS_WIND, next).apply();
            offAsWind = next;
            publishState();
        });
    }

    /** Whether {@code address}'s off on Xiaomi's screens is wind. Main thread only. */
    private boolean offIsWind(String address) {
        return offAsWind.contains(address.toUpperCase(Locale.ROOT));
    }

    /** The app's resources in {@code tag}'s language; the system's with none. */
    private Context localized(String tag) {
        if (tag == null) return app;
        Configuration config = new Configuration(app.getResources().getConfiguration());
        config.setLocale(Locale.forLanguageTag(tag));
        return app.createConfigurationContext(config);
    }

    // -------------------------------------------------------- audio link

    /**
     * Whether the device's audio link (A2DP or headset) is connected. Unknown counts as connected,
     * so that a loss is never hidden: no profile bound yet, or no permission to ask.
     */
    private boolean audioConnected(String address) {
        return RoseAudioLink.state(address) != RoseAudioLink.NONE;
    }

    // ---------------------------------------------------------- companion

    /**
     * Associates with the device (the system shows its confirmation) or drops the
     * association, from Rust on the engine thread. Returns null or why it cannot; the
     * outcome reaches the hub through {@link #reportCompanions}.
     */
    String setCompanion(String address, String modelKey, String name, boolean on) {
        if (Build.VERSION.SDK_INT < 33) return "connection notifications need Android 13";
        CompanionDeviceManager cdm = app.getSystemService(CompanionDeviceManager.class);
        if (cdm == null) return "this device has no companion device manager";
        if (modelKey != null) main.post(() -> rememberModel(address, modelKey));
        if (on) {
            main.post(() -> associate(cdm, address, name));
        } else {
            main.post(() -> {
                for (AssociationInfo info : cdm.getMyAssociations()) {
                    if (!same(info, address)) continue;
                    try {
                        stopObserving(cdm, info);
                    } catch (RuntimeException e) {
                        Log.w(TAG, "stop observing " + address, e);
                    }
                    cdm.disassociate(info.getId());
                }
                reportCompanions();
            });
        }
        return null;
    }

    private void associate(CompanionDeviceManager cdm, String address, String name) {
        Activity activity = resumed;
        if (activity == null) {
            Log.w(TAG, "no activity in front to confirm the companion association");
            return;
        }
        AssociationRequest request = new AssociationRequest.Builder()
                .addDeviceFilter(new BluetoothDeviceFilter.Builder().setAddress(address).build())
                .setSingleDevice(true)
                .build();
        cdm.associate(request, app.getMainExecutor(), new CompanionDeviceManager.Callback() {
            @Override
            public void onAssociationPending(IntentSender sender) {
                try {
                    activity.startIntentSenderForResult(sender, 0, null, 0, 0, 0);
                } catch (IntentSender.SendIntentException e) {
                    Log.w(TAG, "companion confirmation", e);
                }
            }

            @Override
            public void onAssociationCreated(AssociationInfo info) {
                try {
                    startObserving(cdm, info);
                } catch (RuntimeException e) {
                    Log.w(TAG, "observe " + name, e);
                }
                reportCompanions();
            }

            @Override
            public void onFailure(CharSequence error) {
                Log.w(TAG, "companion association: " + error);
                reportCompanions();
            }
        });
    }

    @SuppressWarnings("deprecation")
    private static void startObserving(CompanionDeviceManager cdm, AssociationInfo info) {
        if (Build.VERSION.SDK_INT >= 36) {
            cdm.startObservingDevicePresence(
                    new ObservingDevicePresenceRequest.Builder().setAssociationId(info.getId()).build());
        } else {
            cdm.startObservingDevicePresence(info.getDeviceMacAddress().toString().toUpperCase(Locale.ROOT));
        }
    }

    @SuppressWarnings("deprecation")
    private static void stopObserving(CompanionDeviceManager cdm, AssociationInfo info) {
        if (Build.VERSION.SDK_INT >= 36) {
            cdm.stopObservingDevicePresence(
                    new ObservingDevicePresenceRequest.Builder().setAssociationId(info.getId()).build());
        } else {
            cdm.stopObservingDevicePresence(info.getDeviceMacAddress().toString().toUpperCase(Locale.ROOT));
        }
    }

    /** The address of one of this app's associations, or null. */
    String addressOf(int associationId) {
        if (Build.VERSION.SDK_INT < 33) return null;
        CompanionDeviceManager cdm = app.getSystemService(CompanionDeviceManager.class);
        for (AssociationInfo info : cdm.getMyAssociations()) {
            if (info.getId() == associationId && info.getDeviceMacAddress() != null) {
                return info.getDeviceMacAddress().toString();
            }
        }
        return null;
    }

    /** Tells the hub which devices this app is the companion of (Android 13+). */
    private void reportCompanions() {
        if (Build.VERSION.SDK_INT < 33) return;
        CompanionDeviceManager cdm = app.getSystemService(CompanionDeviceManager.class);
        if (cdm == null) return;
        List<String> addresses = new ArrayList<>();
        for (AssociationInfo info : cdm.getMyAssociations()) {
            MacAddress mac = info.getDeviceMacAddress();
            if (mac != null) addresses.add(mac.toString().toUpperCase(Locale.ROOT));
        }
        nativeSetCompanions(addresses.toArray(new String[0]));
    }

    // ------------------------------------------------------- battery saver

    /**
     * Tells the hub whether the battery saver may freeze the app, when that changed. Only on
     * HyperOS / MIUI: their battery saver freezes the whole uid 3 s after only a foreground
     * service is left, unless the app's 省电策略 is 无限制, which puts it on the idle
     * allowlist. Elsewhere a foreground service keeps running, and the hub hears nothing.
     */
    private void reportBattery() {
        if (!freezesBackground()) return;
        PowerManager power = app.getSystemService(PowerManager.class);
        if (power == null) return;
        boolean restricted = !power.isIgnoringBatteryOptimizations(app.getPackageName());
        if (batteryRestricted != null && batteryRestricted == restricted) return;
        batteryRestricted = restricted;
        nativeSetBatteryRestricted(restricted);
    }

    private static boolean freezesBackground() {
        return Build.MANUFACTURER.equalsIgnoreCase("Xiaomi");
    }

    /**
     * Opens this app's battery settings, from Rust: HyperOS answers the standard request with
     * the app's 省电策略 page; stock Android asks to stop optimizing it. Returns null or why it
     * cannot.
     */
    String openBatterySettings() {
        Intent request = new Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
                Uri.parse("package:" + app.getPackageName()));
        Intent list = new Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS);
        main.post(() -> {
            Activity activity = resumed;
            Context from = activity != null ? activity : app;
            if (activity == null) {
                request.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                list.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            }
            try {
                from.startActivity(request);
            } catch (ActivityNotFoundException e) {
                try {
                    from.startActivity(list);
                } catch (ActivityNotFoundException again) {
                    Log.w(TAG, "no battery settings", again);
                }
            }
        });
        return null;
    }

    /** The localized resources Context for the language picked in the app. */
    Context localizedStrings() {
        return strings;
    }

    /** Opens {@link QrScanActivity} for handoff QR pairing, from Rust. Returns null or why it cannot. */
    String openQrScanner() {
        Intent intent = new Intent(app, QrScanActivity.class);
        main.post(() -> {
            Activity activity = resumed;
            Context from = activity != null ? activity : app;
            if (activity == null) intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            try {
                from.startActivity(intent);
            } catch (RuntimeException e) {
                Log.w(TAG, "failed to open QR scanner", e);
                nativeScanResult(null);
            }
        });
        return null;
    }

    /** Called by {@link QrScanActivity} with the decoded string, or null when cancelled. */
    void onScanResult(String code) {
        nativeScanResult(code);
    }

    private static boolean same(AssociationInfo info, String address) {
        MacAddress mac = info.getDeviceMacAddress();
        return mac != null && mac.toString().equalsIgnoreCase(address);
    }

    private static String key(String address) {
        return address.toUpperCase(Locale.ROOT);
    }

    /** Keeps the model of a device that connected, and tells the LSPosed hooks about a new one. */
    private void rememberModel(String address, String modelKey) {
        if (modelKey.equals(models.getString(key(address), null))) return;
        models.edit().putString(key(address), modelKey).apply();
        publishKnown();
    }

    // -------------------------------------------------------------- LSPosed

    /**
     * The LSPosed framework handed its service ({@link RoseXposedProvider}), which it does at
     * process start when the module is enabled.
     */
    void xposedBound(IXposedService service) {
        main.post(() -> {
            try {
                service.asBinder().linkToDeath(() -> main.post(() -> {
                    if (xposed != service) return;
                    xposed = null;
                    nativeSetLsposed(false);
                }), 0);
            } catch (RemoteException e) {
                return;
            }
            xposed = service;
            nativeSetLsposed(true);
            published = null;
            publishKnown();
            publishState();
        });
    }

    /**
     * The apps the LSPosed module is injected into, as package and label pairs, flattened (a
     * label is null where the package is not visible); {@link RoseScope#apps}. Any thread.
     */
    String[] scopeApps() {
        return RoseScope.apps(app, xposed);
    }

    /**
     * Restarts these apps as root so they load the module again ({@link RoseScope#restart}):
     * null then package and state pairs when su ran, else why not ({@link RoseScope#NO_SU},
     * {@link RoseScope#DENIED} or a reason) alone. Blocks while su asks the user: never on the
     * main thread.
     */
    String[] restartScope(String[] packages) {
        return RoseScope.restart(packages);
    }

    /**
     * Hands the hooks the addresses of the devices whose model is known: those they wake the app
     * for, and those they disguise as a Xiaomi headset ({@link RoseDisguise}).
     */
    private void publishKnown() {
        HashSet<String> addresses = new HashSet<>(models.getAll().keySet());
        HashMap<String, Object> wake = new HashMap<>();
        wake.put(RoseWakeReceiver.ADDRESSES, addresses);
        if (publish(RoseWakeReceiver.PREFS, wake)) Log.i(TAG, "LSPosed hooks wake for " + addresses);
        HashMap<String, Object> disguise = new HashMap<>();
        disguise.put(RoseDisguise.ADDRESSES, addresses);
        disguise.put(RoseDisguise.DEVICE_ID, RoseDisguise.DEFAULT_DEVICE_ID);
        publish(RoseDisguise.PREFS, disguise);
    }

    /**
     * Hands the disguise hooks the connected device's battery and noise mode, in Xiaomi's
     * encodings, when they changed; an empty state with none connected.
     */
    private void publishState() {
        String state = !link.equals("connected") || address == null ? "" : new RoseDisguise.State(address,
                RoseDisguise.xiaomiBattery(left, (charging & 1) != 0),
                RoseDisguise.xiaomiBattery(right, (charging & 2) != 0),
                RoseDisguise.xiaomiBattery(box, (charging & 4) != 0),
                RoseDisguise.xiaomiNoise(noise, offIsWind(address))).encode();
        if (xposed == null || state.equals(published)) return;
        HashMap<String, Object> put = new HashMap<>();
        put.put(RoseDisguise.STATE, state);
        publish(RoseDisguise.PREFS, put);
        published = state;
    }

    /**
     * Writes the values in {@code put} that differ from the hooks' remote preferences of
     * {@code group}, the diff libxposed's {@code RemotePreferences} commits; true when it wrote any.
     */
    @SuppressWarnings("unchecked")
    private boolean publish(String group, HashMap<String, Object> put) {
        if (xposed == null) return false;
        try {
            Bundle current = xposed.requestRemotePreferences(group);
            Object map = current == null ? null : current.getSerializable("map");
            if (map instanceof Map) {
                Map<String, Object> now = (Map<String, Object>) map;
                put.entrySet().removeIf(e -> e.getValue().equals(now.get(e.getKey())));
            }
            if (put.isEmpty()) return false;
            Bundle diff = new Bundle();
            diff.putBoolean("clear", false);
            diff.putSerializable("delete", new HashSet<String>());
            diff.putSerializable("put", put);
            xposed.updateRemotePreferences(group, diff);
            return true;
        } catch (RemoteException | RuntimeException e) {
            Log.w(TAG, "LSPosed remote preferences", e);
            return false;
        }
    }

    /**
     * A disguise hook says a system screen (headphone settings, device center) picked a noise
     * mode for the connected device. Only the hooked Xiaomi packages are heard (Android 14+
     * names the sender); a mode the model lacks is dropped by the hub.
     */
    private final class NoiseFromSystem extends android.content.BroadcastReceiver {
        @Override
        public void onReceive(Context context, Intent intent) {
            String sender = getSentFromPackage();
            if (sender == null || !java.util.Arrays.asList(RoseDisguise.SENDERS).contains(sender)) return;
            String target = intent.getStringExtra(RoseDisguise.EXTRA_ADDRESS);
            String mode = intent.getStringExtra(RoseDisguise.EXTRA_MODE);
            if (target == null || mode == null) return;
            Log.i(TAG, sender + " sets the noise mode of " + target + " to " + mode);
            if (link.equals("connected") && target.equalsIgnoreCase(address)) {
                nativeSetNoise(RoseDisguise.fromSystem(mode, offIsWind(address)));
            }
        }
    }

    /** Follows the activity in front. */
    private final class Front implements Application.ActivityLifecycleCallbacks {
        @Override public void onActivityResumed(Activity a) {
            resumed = a;
            reportBattery();
        }
        @Override public void onActivityPaused(Activity a) { if (resumed == a) resumed = null; }
        @Override public void onActivityCreated(Activity a, Bundle b) {}
        @Override public void onActivityStarted(Activity a) {}
        @Override public void onActivityStopped(Activity a) {}
        @Override public void onActivitySaveInstanceState(Activity a, Bundle b) {}
        @Override public void onActivityDestroyed(Activity a) {}
    }

    // ------------------------------------------------------------- native

    private static native void nativeStart(RoseHost host);

    private static native void nativeStartHandoff(String dir, String name);

    private static native void nativeNetworkChanged();

    private static native void nativeConnect(String address, String modelKey);

    private static native void nativeDisconnect();

    private static native void nativeCycleNoise();

    private static native void nativeHandoffClaim();

    private static native void nativeSetNoise(String mode);

    private static native void nativeSetFocus(int protocol);

    private static native void nativeSetCompanions(String[] addresses);

    private static native void nativeSetBatteryRestricted(boolean restricted);

    private static native void nativeSetLsposed(boolean enabled);

    private static native void nativeScanResult(String code);
}
