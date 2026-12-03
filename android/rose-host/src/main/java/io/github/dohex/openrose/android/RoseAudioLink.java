package io.github.dohex.openrose.android;

import android.bluetooth.BluetoothA2dp;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.bluetooth.BluetoothHeadset;
import android.bluetooth.BluetoothProfile;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.media.AudioManager;
import android.os.SystemClock;
import android.util.Log;
import android.view.KeyEvent;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/**
 * The Classic audio link (A2DP, headset) of a device, for handoff (docs/architecture.md 7.2).
 *
 * <p>Its state comes from the profile proxies. Connecting and disconnecting need
 * {@code BLUETOOTH_PRIVILEGED}, so the app asks the LSPosed hook in {@code com.android.bluetooth}
 * ({@code xposed/BluetoothAudioLink}) with an ordered broadcast: the hook's receiver requires
 * {@link #permission}, a signature permission only OpenRose holds, and answers with the stack's
 * status code. Without the module nobody answers and the code stays {@link #UNHANDLED}.
 */
public final class RoseAudioLink {
    private static final String TAG = "OpenRoseAudio";

    public static final String ACTION = "io.github.dohex.openrose.action.AUDIO_LINK";
    public static final String EXTRA_ADDRESS = "address";
    public static final String EXTRA_CONNECT = "connect";
    /** The ordered broadcast's initial code: no hook answered. */
    public static final int UNHANDLED = Integer.MIN_VALUE;
    /** The hook's answer for an address the app never published. */
    public static final int UNKNOWN_DEVICE = -2;
    /** The hook's answer when calling the stack failed (see the LSPosed log). */
    public static final int HOOK_FAILED = -3;

    /** What {@link #state} reports. */
    static final int UNKNOWN = -1, NONE = 0, HEADSET = 1, A2DP = 2;

    private static final long ANSWER_MS = 2000;

    private static Context app;
    /** Bound once; read from any thread. */
    private static volatile BluetoothProfile a2dp, headset;

    private RoseAudioLink() {}

    /** The permission the hook's receiver requires (declared by the app, signature level). */
    public static String permission(String appPackage) {
        return appPackage + ".permission.AUDIO_LINK";
    }

    /** Binds the profile proxies; once, at process start. */
    static void open(Context application) {
        app = application;
        BluetoothManager manager = app.getSystemService(BluetoothManager.class);
        BluetoothAdapter adapter = manager == null ? null : manager.getAdapter();
        if (adapter == null) return;
        BluetoothProfile.ServiceListener listener = new BluetoothProfile.ServiceListener() {
            @Override
            public void onServiceConnected(int profile, BluetoothProfile proxy) {
                if (profile == BluetoothProfile.A2DP) a2dp = proxy;
                else headset = proxy;
            }

            @Override
            public void onServiceDisconnected(int profile) {
                if (profile == BluetoothProfile.A2DP) a2dp = null;
                else headset = null;
            }
        };
        adapter.getProfileProxy(app, listener, BluetoothProfile.A2DP);
        adapter.getProfileProxy(app, listener, BluetoothProfile.HEADSET);
        // Every change of a media or call link, whoever made it, reaches the Rust backend
        // (`Platform::audio_changes`). Protected broadcasts: only the system sends them.
        IntentFilter changes = new IntentFilter(BluetoothA2dp.ACTION_CONNECTION_STATE_CHANGED);
        changes.addAction(BluetoothHeadset.ACTION_CONNECTION_STATE_CHANGED);
        app.registerReceiver(new BroadcastReceiver() {
            @Override
            public void onReceive(Context context, Intent intent) {
                BluetoothDevice device = intent.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE);
                if (device != null) onAudioChanged(device.getAddress());
            }
        }, changes, null, null, Context.RECEIVER_EXPORTED);
    }

    private static native void onAudioChanged(String address);

    /**
     * {@link #A2DP} when the device's media link is up, {@link #HEADSET} with only the call link,
     * {@link #NONE}; {@link #UNKNOWN} before the proxies are bound or without permission.
     */
    static int state(String address) {
        BluetoothProfile media = a2dp, call = headset;
        if (media == null || call == null) return UNKNOWN;
        try {
            if (connected(media, address)) return A2DP;
            return connected(call, address) ? HEADSET : NONE;
        } catch (SecurityException e) {
            Log.w(TAG, "audio link of " + address, e);
            return UNKNOWN;
        }
    }

    private static boolean connected(BluetoothProfile profile, String address) {
        for (BluetoothDevice device : profile.getConnectedDevices()) {
            if (device.getAddress().equalsIgnoreCase(address)) return true;
        }
        return false;
    }

    /**
     * Asks the hook to connect or disconnect every enabled profile of the device. Blocks up to
     * 2 s for its answer, so never on the main thread (the answer arrives there). Returns null
     * once the stack accepted the request (the link changes later), or why not.
     */
    static String request(String address, boolean connect) {
        CountDownLatch answered = new CountDownLatch(1);
        int[] code = {UNHANDLED};
        BroadcastReceiver result = new BroadcastReceiver() {
            @Override
            public void onReceive(Context context, Intent intent) {
                code[0] = getResultCode();
                answered.countDown();
            }
        };
        Intent intent = new Intent(ACTION)
                .setPackage("com.android.bluetooth")
                .putExtra(EXTRA_ADDRESS, address)
                .putExtra(EXTRA_CONNECT, connect);
        app.sendOrderedBroadcast(intent, null, result, null, UNHANDLED, null, null);
        try {
            if (!answered.await(ANSWER_MS, TimeUnit.MILLISECONDS)) return "the Bluetooth stack did not answer";
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return "interrupted";
        }
        switch (code[0]) {
            case 0:
                return null;
            case UNHANDLED:
                return "the OpenRose module is not active in com.android.bluetooth"
                        + " (enable it in LSPosed, then restart Bluetooth)";
            case UNKNOWN_DEVICE:
                return address + " is not a device OpenRose knows";
            case HOOK_FAILED:
                return "the OpenRose module failed to call the Bluetooth stack (see the LSPosed log)";
            default:
                return "the Bluetooth stack refused (status " + code[0] + ")";
        }
    }

    /** Pauses media playback if any is playing; returns whether it was. */
    static boolean pause() {
        AudioManager audio = app.getSystemService(AudioManager.class);
        if (audio == null || !audio.isMusicActive()) return false;
        long now = SystemClock.uptimeMillis();
        int key = KeyEvent.KEYCODE_MEDIA_PAUSE;
        audio.dispatchMediaKeyEvent(new KeyEvent(now, now, KeyEvent.ACTION_DOWN, key, 0));
        audio.dispatchMediaKeyEvent(new KeyEvent(now, now, KeyEvent.ACTION_UP, key, 0));
        return true;
    }
}
