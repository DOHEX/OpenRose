package io.github.dohex.openrose.android.xposed;

import android.bluetooth.BluetoothDevice;
import android.content.Context;
import android.util.Log;
import io.github.dohex.openrose.android.RoseDisguise;
import io.github.libxposed.api.XposedInterface;
import io.github.libxposed.api.XposedModule;
import java.lang.reflect.Field;
import java.lang.reflect.Method;

/**
 * In {@code com.xiaomi.bluetooth}: makes a disguised device a Xiaomi headset of the model the
 * app publishes, with OpenRose's battery and noise mode, and keeps Xiaomi from opening its own
 * control link to it (docs/architecture.md 5.2). Its headset settings page in
 * {@code com.android.settings} and {@code com.milink.service} read all of it from here.
 *
 * <ul>
 * <li>Identity and caches: every reader of the cache {@code DeviceIdCached} goes through
 *     {@code SharedPreferences.getString}; the keys of a disguised device ({@code saved},
 *     {@code feature}, the battery and noise caches, each followed by the address) are answered
 *     in memory. Nothing is written: with the module off the device is itself again.
 * <li>Control link: {@code MiuiMMAService.registerMMAService} (every MMA connect goes through
 *     it) and the binder's {@code connect} / {@code getDeviceConfig} / {@code getCommonConfig}
 *     do nothing for a disguised device.
 * <li>Commands: the binder's {@code changeAncMode} / {@code changeAncLevel} go to the app;
 *     {@code setCommonCommand} says "not a plugin" (120) and "both earbuds in" (102), which the
 *     settings page needs to send noise modes at all.
 * <li>Updates: each state the app publishes is pushed to the registered callbacks
 *     ({@code FragmentHandler.callbackAll}) in the formats Xiaomi's own reports have.
 * <li>The system's connection pop-up for a disguised device is not shown: OpenRose has its own.
 * </ul>
 *
 * <p>Classes and methods are found by their names, none of which this build obfuscates; the
 * AIDL methods keep theirs.
 */
final class XiaomiHeadset {
    private static final String SERVICE = "com.android.bluetooth.ble.app.headset.BluetoothHeadsetService";
    private static final String MMA = "com.xiaomi.bluetooth.mma.MiuiMMAService";
    private static final String NOTIFICATION = "com.android.bluetooth.ble.app.MiuiBluetoothNotification";
    /** The feature bits OppoPods reports; bit 21 (head tracking) stays off. */
    private static final String FEATURE = "000000000000000010000000";
    /** The level of each mode (off; ANC; transparency) as the settings page sends them for this model. */
    private static final String ANC_LEVELS = "0000;0102;0200";
    private static final int COMMAND_PLUGIN = 120;
    private static final int COMMAND_WEAR = 102;
    private static final int ADDRESS_LENGTH = 17;

    private XiaomiHeadset() {}

    static void install(XposedModule module, ClassLoader loader, Disguise disguise) throws ReflectiveOperationException {
        Class<?> service = Class.forName(SERVICE, false, loader);
        Class<?> binder = Class.forName(SERVICE + "$HeadsetBinder", false, loader);
        Field instance = service.getDeclaredField("mBluetoothHeadsetService");
        Field workHandler = service.getDeclaredField("mWorkHandler");
        workHandler.setAccessible(true);

        Method getString = Class.forName("android.app.SharedPreferencesImpl")
                .getDeclaredMethod("getString", String.class, String.class);
        hook(module, getString, chain -> {
            String answer = cached(disguise, (String) chain.getArg(0));
            return answer != null ? answer : chain.proceed();
        });

        for (Method m : Class.forName(MMA, false, loader).getDeclaredMethods()) {
            if (m.getName().equals("registerMMAService")) skipFor(module, disguise, m);
        }
        for (Method m : binder.getDeclaredMethods()) {
            switch (m.getName()) {
                case "connect":
                case "getDeviceConfig":
                case "getCommonConfig":
                    skipFor(module, disguise, m);
                    break;
                default:
                    break;
            }
        }
        hook(module, binder.getDeclaredMethod("changeAncMode", int.class, BluetoothDevice.class), chain -> {
            BluetoothDevice device = (BluetoothDevice) chain.getArg(1);
            if (!disguise.covers(device)) return chain.proceed();
            disguise.setNoise((Context) instance.get(null), device.getAddress(), (int) chain.getArg(0));
            return null;
        });
        hook(module, binder.getDeclaredMethod("changeAncLevel", String.class, BluetoothDevice.class), chain -> {
            BluetoothDevice device = (BluetoothDevice) chain.getArg(1);
            if (!disguise.covers(device)) return chain.proceed();
            // "MMLL": the mode, then its level, which OpenRose does not take from here.
            String level = (String) chain.getArg(0);
            int mode = level != null && level.length() >= 2 ? Integer.parseInt(level.substring(0, 2), 16) : -1;
            disguise.setNoise((Context) instance.get(null), device.getAddress(), mode);
            return null;
        });
        hook(module, binder.getDeclaredMethod("setCommonCommand", int.class, String.class, BluetoothDevice.class), chain -> {
            if (!disguise.covers(chain.getArg(2))) return chain.proceed();
            switch ((int) chain.getArg(0)) {
                case COMMAND_PLUGIN: return "false";
                case COMMAND_WEAR: return "1";
                default: return chain.proceed();
            }
        });
        hook(module, Class.forName(NOTIFICATION, false, loader).getDeclaredMethod("showConnectedToast",
                int.class, int.class, int.class, int.class, BluetoothDevice.class, String.class), chain ->
                disguise.covers(chain.getArg(4)) ? null : chain.proceed());

        disguise.onChange(() -> push(module, disguise, instance, workHandler));
        module.log(Log.INFO, RoseModule.TAG, "xiaomi headset disguise installed");
    }

    /** The cache entry of a disguised device under {@code key}, or null to read the real one. */
    private static String cached(Disguise disguise, String key) {
        int length = key == null ? 0 : key.length();
        if (length <= ADDRESS_LENGTH || key.charAt(length - 3) != ':') return null;
        String address = key.substring(length - ADDRESS_LENGTH);
        if (!disguise.covers(address)) return null;
        RoseDisguise.State state = disguise.state(address);
        switch (key.substring(0, length - ADDRESS_LENGTH)) {
            case "saved":
                return disguise.deviceId();
            case "feature":
                return FEATURE;
            case "third_party_type":
                return "";
            case "BATTERY_LEVEL_CACHED_CONFIG":
                return state == null ? "" : state.battery();
            case "ANC_CACHED_CONFIG":
                return state == null || state.noise < 0 ? "" : String.valueOf(state.noise);
            case "ANC_LEVEL_CACHED_CONFIG":
                return ANC_LEVELS;
            default:
                return null;
        }
    }

    /** Tells Xiaomi's callbacks (the settings page, milink) the connected device's new state. */
    private static void push(XposedModule module, Disguise disguise, Field instance, Field workHandler) {
        RoseDisguise.State state = disguise.state();
        if (state == null) return;
        try {
            Object service = instance.get(null);
            Object handler = service == null ? null : workHandler.get(service);
            if (handler == null) return;
            Method callbackAll = handler.getClass().getMethod("callbackAll", String.class, String.class);
            // 16 fields: [0..2] L, R, case; [3..6] firmware and ids (empty: unknown); [7] the
            // noise mode as "MMLL"; [8..15] the in-ear state and settings (empty: unchanged).
            String level = state.noise < 0 ? "" : ANC_LEVELS.split(";")[state.noise];
            callbackAll.invoke(handler, state.address, state.battery() + ",,,,," + level + ",,,,,,,,");
            if (state.noise >= 0) {
                callbackAll.invoke(handler, "FIRST_INFOS" + state.address,
                        state.noise + "|" + ANC_LEVELS + "|" + state.battery() + "|");
            }
        } catch (ReflectiveOperationException | RuntimeException e) {
            module.log(Log.WARN, RoseModule.TAG, "headset state not pushed", e);
        }
    }

    /** {@code m}, whose first argument is the device, does nothing for a disguised device. */
    private static void skipFor(XposedModule module, Disguise disguise, Method m) {
        if (m.getParameterTypes().length == 0 || m.getParameterTypes()[0] != BluetoothDevice.class) return;
        hook(module, m, chain -> disguise.covers(chain.getArg(0)) ? null : chain.proceed());
    }

    private static void hook(XposedModule module, Method m, XposedInterface.Hooker hooker) {
        module.hook(m).setExceptionMode(XposedInterface.ExceptionMode.PROTECTIVE).intercept(hooker);
    }
}
