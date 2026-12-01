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
import android.content.SharedPreferences;
import android.net.MacAddress;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;
import android.provider.Settings;
import android.util.Log;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;

/**
 * The app's side of the Rust hub, once per process. Rust hands it every snapshot
 * ({@link #onSnapshot}); from those it keeps {@link RoseService} running while a device is
 * connecting or connected, and draws its notification (docs/architecture.md 6.2): it pops
 * up when a connection starts, then updates in place, silently, with the model, the battery
 * and the noise mode, and opens {@link QuickPanelActivity}. One notification: HyperOS shows
 * a quiet one in full too, so a second would repeat it. A connection that drops or fails
 * leaves a short notice that goes away by itself.
 *
 * <p>It also owns what Android keeps between processes: the model of each device that
 * connected (to connect it again with no scan when {@link RoseCompanionService} says it
 * appeared), and the companion associations. And it tells the hub whether the battery saver
 * may freeze the app (docs/architecture.md 11), each time an activity comes to the front,
 * so the answer is current when the user comes back from the battery settings.
 */
public final class RoseHost {
    static final String TAG = "OpenRose";
    static final int SERVICE_ID = 1;
    /** The notice of a connection that dropped or failed. */
    private static final int ENDED_ID = 2;
    private static final String CONNECTION_CHANNEL = "connection";
    /** How long the notice of an ended connection stays. */
    private static final long ENDED_SHOWN_MS = 10_000;
    /**
     * The least time between two updates of the notifications: Android drops an app's posts
     * above about five a second, and a session's handshake brings many snapshots at once.
     */
    private static final long MIN_UPDATE_MS = 500;
    private static final String MODELS = "models";

    private static RoseHost instance;

    private final Context app;
    private final NotificationManager notifications;
    private final SharedPreferences models;
    private final Handler main = new Handler(Looper.getMainLooper());
    /** The activity in front, for the companion confirmation. Main thread only. */
    private Activity resumed;

    // The last snapshot, main thread only.
    private String link = "idle";
    private String address;
    private String modelName;
    private int left = -1, right = -1, box = -1;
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

    private RoseHost(Context app) {
        this.app = app;
        notifications = app.getSystemService(NotificationManager.class);
        models = app.getSharedPreferences(MODELS, Context.MODE_PRIVATE);
        if (Build.VERSION.SDK_INT >= 26) {
            NotificationChannel connection = new NotificationChannel(
                    CONNECTION_CHANNEL, app.getString(R.string.rose_channel_connection), NotificationManager.IMPORTANCE_HIGH);
            connection.setSound(null, null);
            notifications.createNotificationChannel(connection);
            // The quiet channel of earlier builds.
            notifications.deleteNotificationChannel("service");
        }
        if (app instanceof Application) {
            ((Application) app).registerActivityLifecycleCallbacks(new Front());
        }
    }

    /** Called once, by {@link RoseInitProvider}, after the native library is loaded. */
    static void start(Context app) {
        if (instance != null) return;
        instance = new RoseHost(app);
        nativeStart(instance);
        instance.reportCompanions();
        instance.reportBattery();
    }

    static RoseHost get() {
        return instance;
    }

    // ---------------------------------------------------------- from Rust

    /**
     * A new snapshot of the hub, on a Rust thread. {@code link} is idle, connecting,
     * connected, lost or failed; a battery slot the device did not report is -1;
     * {@code noise} is the noise mode's name as TSX has it, or null.
     */
    void onSnapshot(String link, String address, String modelKey, String modelName,
                    int left, int right, int box, String noise) {
        main.post(() -> apply(link, address, modelKey, modelName, left, right, box, noise));
    }

    private void apply(String link, String address, String modelKey, String modelName,
                       int left, int right, int box, String noise) {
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
        this.noise = noise;
        if (link.equals("connected") && address != null && modelKey != null) {
            models.edit().putString(key(address), modelKey).apply();
        }
        if (active(link)) {
            if (!wasActive) notifications.cancel(ENDED_ID);
            startService();
            update();
        } else {
            if (wasActive && (link.equals("lost") || link.equals("failed"))) showEnded();
            shown = null;
            app.stopService(new Intent(app, RoseService.class));
        }
    }

    /**
     * Shows the current snapshot in both notifications, when what they show changed, at most
     * once per {@link #MIN_UPDATE_MS}; a change within that time shows when it has passed, as
     * the latest snapshot then.
     */
    private void update() {
        if (updateQueued || !active(link)) return;
        long wait = updated + MIN_UPDATE_MS - SystemClock.elapsedRealtime();
        if (wait > 0) {
            updateQueued = true;
            main.postDelayed(() -> {
                updateQueued = false;
                update();
            }, wait);
            return;
        }
        String now = title() + "\n" + text();
        if (now.equals(shown)) return;
        shown = now;
        updated = SystemClock.elapsedRealtime();
        notifications.notify(SERVICE_ID, serviceNotification());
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
            apply("connecting", upper, modelKey, modelName, -1, -1, -1, null);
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

    // ------------------------------------------------------------ service

    private void startService() {
        if (RoseService.running) return;
        Intent intent = new Intent(app, RoseService.class);
        try {
            if (Build.VERSION.SDK_INT >= 26) app.startForegroundService(intent);
            else app.startService(intent);
        } catch (RuntimeException e) {
            // Started from the background without an exemption: the session still runs
            // while the process lives, with no notification.
            Log.w(TAG, "foreground service not started", e);
        }
    }

    /** The service's notification: the connection, while a device is connecting or connected. */
    Notification serviceNotification() {
        return builder().setOngoing(true).build();
    }

    private void showEnded() {
        notifications.notify(ENDED_ID, builder()
                .setTimeoutAfter(ENDED_SHOWN_MS)
                .setAutoCancel(true)
                .build());
    }

    private Notification.Builder builder() {
        Notification.Builder b = Build.VERSION.SDK_INT >= 26
                ? new Notification.Builder(app, CONNECTION_CHANNEL)
                : new Notification.Builder(app);
        return b.setSmallIcon(R.drawable.rose_stat_headphones)
                .setContentTitle(title())
                .setContentText(text())
                .setContentIntent(panelIntent())
                .setCategory(Notification.CATEGORY_STATUS)
                .setOnlyAlertOnce(true)
                .setShowWhen(false);
    }

    private String title() {
        return modelName != null ? modelName : app.getString(R.string.rose_headphones);
    }

    private String text() {
        switch (link) {
            case "connecting":
                return app.getString(R.string.rose_connecting);
            case "lost":
                return app.getString(R.string.rose_lost);
            case "failed":
                return app.getString(R.string.rose_failed);
            default:
                break;
        }
        List<String> parts = new ArrayList<>();
        if (left >= 0) parts.add(app.getString(R.string.rose_left, left));
        if (right >= 0) parts.add(app.getString(R.string.rose_right, right));
        if (box >= 0) parts.add(app.getString(R.string.rose_case, box));
        if (parts.isEmpty()) parts.add(app.getString(R.string.rose_reading));
        String mode = noiseLabel();
        if (mode != null) parts.add(mode);
        return String.join(" · ", parts);
    }

    private String noiseLabel() {
        if (noise == null) return null;
        switch (noise) {
            case "anc": return app.getString(R.string.rose_noise_anc);
            case "normal": return app.getString(R.string.rose_noise_normal);
            case "transparency": return app.getString(R.string.rose_noise_transparency);
            case "wind": return app.getString(R.string.rose_noise_wind);
            case "autoAnc": return app.getString(R.string.rose_noise_auto_anc);
            case "deepAnc": return app.getString(R.string.rose_noise_deep_anc);
            case "dynamicAnc": return app.getString(R.string.rose_noise_dynamic_anc);
            default: return null;
        }
    }

    private PendingIntent panelIntent() {
        Intent panel = new Intent(app, QuickPanelActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
        return PendingIntent.getActivity(app, 0, panel,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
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
        if (modelKey != null) models.edit().putString(key(address), modelKey).apply();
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

    private static boolean same(AssociationInfo info, String address) {
        MacAddress mac = info.getDeviceMacAddress();
        return mac != null && mac.toString().equalsIgnoreCase(address);
    }

    private static String key(String address) {
        return address.toUpperCase(Locale.ROOT);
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

    private static native void nativeConnect(String address, String modelKey);

    private static native void nativeDisconnect();

    private static native void nativeSetCompanions(String[] addresses);

    private static native void nativeSetBatteryRestricted(boolean restricted);
}
