package io.github.dohex.openrose.android.xposed;

import android.app.BroadcastOptions;
import android.bluetooth.BluetoothDevice;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.util.Log;
import io.github.dohex.openrose.android.RoseDisguise;
import io.github.libxposed.api.XposedModule;
import java.util.Collections;
import java.util.List;
import java.util.Set;
import java.util.concurrent.CopyOnWriteArrayList;

/**
 * The disguise as one hooked process sees it (docs/architecture.md 5.2): which devices pass
 * for which Xiaomi model, and the connected one's battery and noise mode, from the remote
 * preferences the app publishes ({@link RoseDisguise}). It is also the way back: a noise mode a
 * system screen picked goes to the running app as a broadcast that names this process.
 */
final class Disguise {
    private final XposedModule module;
    private final SharedPreferences prefs;
    private final String app;
    private final List<Runnable> watchers = new CopyOnWriteArrayList<>();
    /** Held here: SharedPreferences keeps its listeners weakly. */
    private final SharedPreferences.OnSharedPreferenceChangeListener listener;
    private volatile Set<String> addresses = Collections.emptySet();
    private volatile String deviceId = RoseDisguise.DEFAULT_DEVICE_ID;
    private volatile RoseDisguise.State state;

    Disguise(RoseModule module) {
        this.module = module;
        prefs = module.getRemotePreferences(RoseDisguise.PREFS);
        app = module.getModuleApplicationInfo().packageName;
        read();
        listener = (p, key) -> {
            read();
            for (Runnable w : watchers) w.run();
        };
        prefs.registerOnSharedPreferenceChangeListener(listener);
        module.retire(() -> prefs.unregisterOnSharedPreferenceChangeListener(listener));
    }

    private void read() {
        Set<String> known = prefs.getStringSet(RoseDisguise.ADDRESSES, null);
        addresses = known == null ? Collections.emptySet() : Set.copyOf(known);
        deviceId = prefs.getString(RoseDisguise.DEVICE_ID, RoseDisguise.DEFAULT_DEVICE_ID);
        state = RoseDisguise.State.decode(prefs.getString(RoseDisguise.STATE, null));
    }

    /** Whether this address (upper case, as {@code BluetoothDevice.getAddress()}) is disguised. */
    boolean covers(String address) {
        return address != null && addresses.contains(address);
    }

    boolean covers(Object device) {
        return device instanceof BluetoothDevice && covers(((BluetoothDevice) device).getAddress());
    }

    /** The Xiaomi model the disguised devices pass for. */
    String deviceId() {
        return deviceId;
    }

    /** The connected disguised device, or null with none. */
    RoseDisguise.State state() {
        RoseDisguise.State s = state;
        return s != null && covers(s.address()) ? s : null;
    }

    /** The state of this device, or null when it is not the connected one. */
    RoseDisguise.State state(String address) {
        RoseDisguise.State s = state();
        return s != null && s.address().equals(address) ? s : null;
    }

    /** Runs {@code watcher} after each change the app publishes, on the framework's thread. */
    void onChange(Runnable watcher) {
        watchers.add(watcher);
    }

    /**
     * Asks the running app to switch this device to a Xiaomi noise mode. The broadcast shares
     * this process's identity, which is what the app checks; no running app, no effect.
     */
    void setNoise(Context context, String address, int xiaomi) {
        String mode = RoseDisguise.noiseName(xiaomi);
        if (context == null || mode == null) return;
        Intent intent = new Intent(RoseDisguise.ACTION_SET_NOISE)
                .setPackage(app)
                .addFlags(Intent.FLAG_RECEIVER_REGISTERED_ONLY | Intent.FLAG_RECEIVER_FOREGROUND)
                .putExtra(RoseDisguise.EXTRA_ADDRESS, address)
                .putExtra(RoseDisguise.EXTRA_MODE, mode);
        context.sendBroadcast(intent, null,
                BroadcastOptions.makeBasic().setShareIdentityEnabled(true).toBundle());
        module.log(Log.INFO, RoseModule.TAG, "noise mode " + mode + " for " + address + " sent to the app");
    }
}
