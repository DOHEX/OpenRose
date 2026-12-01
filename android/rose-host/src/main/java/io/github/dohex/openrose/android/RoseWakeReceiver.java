package io.github.dohex.openrose.android;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.util.Log;

/**
 * Hears the LSPosed hook in {@code com.android.bluetooth} ({@link
 * io.github.dohex.openrose.android.xposed.BluetoothWake}) that a device's audio link connected
 * or dropped (docs/architecture.md 5, 唤醒). Only senders holding {@code BLUETOOTH_PRIVILEGED}
 * reach it. "Connected" is sent to this receiver by name and starts the process; "dropped" only
 * reaches a running process ({@link RoseHost} registers this receiver for it), since a
 * process that is not running has no session to end.
 */
public final class RoseWakeReceiver extends BroadcastReceiver {
    public static final String ACTION_AUDIO_CONNECTED = "io.github.dohex.openrose.action.AUDIO_CONNECTED";
    public static final String ACTION_AUDIO_DROPPED = "io.github.dohex.openrose.action.AUDIO_DROPPED";
    public static final String EXTRA_ADDRESS = "address";
    /** The remote preferences group the app publishes for the hooks, and its key: the addresses to wake for. */
    public static final String PREFS = "wake";
    public static final String ADDRESSES = "addresses";
    public static final String PERMISSION = "android.permission.BLUETOOTH_PRIVILEGED";

    @Override
    public void onReceive(Context context, Intent intent) {
        String address = intent.getStringExtra(EXTRA_ADDRESS);
        RoseHost host = RoseHost.get();
        if (address == null || host == null) return;
        Log.i(RoseHost.TAG, "bluetooth hook: " + intent.getAction() + " " + address);
        if (ACTION_AUDIO_CONNECTED.equals(intent.getAction())) {
            host.deviceAppeared(address);
        } else if (ACTION_AUDIO_DROPPED.equals(intent.getAction())) {
            host.audioDropped(address);
        }
    }
}
