package io.github.dohex.openrose.android.xposed;

import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothProfile;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.util.Log;
import io.github.dohex.openrose.android.RoseWakeReceiver;
import io.github.libxposed.api.XposedInterface;
import io.github.libxposed.api.XposedModule;
import java.lang.reflect.Method;
import java.util.Set;

/**
 * In {@code com.android.bluetooth}: tells OpenRose when the audio link (A2DP or headset) of a
 * device it knows connects or drops (docs/architecture.md 5.1, 唤醒). The app publishes the
 * addresses it knows in remote preferences; other devices are not looked at.
 *
 * <p>The hook point is {@code AdapterService.handleProfileConnectionStateChange}, which every
 * profile reports to (AOSP, so not obfuscated). "Connected" carries the temporary allowlist the
 * Bluetooth stack gives its own broadcasts ({@code Util.getTempBroadcastBundle}), which lets
 * OpenRose start its foreground service from the background.
 */
final class BluetoothWake {
    private static final String ADAPTER_SERVICE = "com.android.bluetooth.btservice.AdapterService";
    private static final String UTIL = "com.android.bluetooth.Util";

    private BluetoothWake() {}

    static void install(XposedModule module, ClassLoader loader) throws ReflectiveOperationException {
        Method changed = Class.forName(ADAPTER_SERVICE, false, loader).getDeclaredMethod(
                "handleProfileConnectionStateChange", int.class, BluetoothDevice.class, int.class, int.class);
        Method allowlist = tempAllowlist(module, loader);
        SharedPreferences known = module.getRemotePreferences(RoseWakeReceiver.PREFS);
        String app = module.getModuleApplicationInfo().packageName;
        module.hook(changed)
                .setExceptionMode(XposedInterface.ExceptionMode.PROTECTIVE)
                .intercept(chain -> {
                    Object result = chain.proceed();
                    int profile = (int) chain.getArg(0);
                    BluetoothDevice device = (BluetoothDevice) chain.getArg(1);
                    int state = (int) chain.getArg(3);
                    if (profile != BluetoothProfile.HEADSET && profile != BluetoothProfile.A2DP) return result;
                    if (device == null || !knows(known, device.getAddress())) return result;
                    if (state == BluetoothProfile.STATE_CONNECTED) {
                        Intent intent = new Intent(RoseWakeReceiver.ACTION_AUDIO_CONNECTED)
                                .setClassName(app, RoseWakeReceiver.class.getName())
                                .putExtra(RoseWakeReceiver.EXTRA_ADDRESS, device.getAddress());
                        Bundle options = allowlist == null ? null : (Bundle) allowlist.invoke(null);
                        ((Context) chain.getThisObject()).sendBroadcast(intent, null, options);
                    } else if (state == BluetoothProfile.STATE_DISCONNECTED) {
                        Intent intent = new Intent(RoseWakeReceiver.ACTION_AUDIO_DROPPED)
                                .setPackage(app)
                                .addFlags(Intent.FLAG_RECEIVER_REGISTERED_ONLY)
                                .putExtra(RoseWakeReceiver.EXTRA_ADDRESS, device.getAddress());
                        ((Context) chain.getThisObject()).sendBroadcast(intent);
                    }
                    return result;
                });
        module.log(Log.INFO, RoseModule.TAG, "audio link wake installed");
    }

    /** {@code Util.getTempBroadcastBundle()}, or null where this stack has none: OpenRose is still woken, maybe without its notification. */
    private static Method tempAllowlist(XposedModule module, ClassLoader loader) {
        try {
            return Class.forName(UTIL, false, loader).getDeclaredMethod("getTempBroadcastBundle");
        } catch (ReflectiveOperationException e) {
            module.log(Log.WARN, RoseModule.TAG, "no temporary allowlist for the wake broadcast", e);
            return null;
        }
    }

    private static boolean knows(SharedPreferences known, String address) {
        Set<String> addresses = known.getStringSet(RoseWakeReceiver.ADDRESSES, null);
        return addresses != null && addresses.contains(address);
    }
}
