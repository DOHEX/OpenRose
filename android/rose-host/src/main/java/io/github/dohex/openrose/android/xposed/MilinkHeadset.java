package io.github.dohex.openrose.android.xposed;

import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.content.Context;
import android.util.Log;
import io.github.dohex.openrose.android.RoseDisguise;
import io.github.libxposed.api.XposedInterface;
import io.github.libxposed.api.XposedModule;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Set;
import java.util.WeakHashMap;

/**
 * In {@code com.milink.service} (device center, control center headset card): the disguised
 * device's battery and noise mode come from OpenRose (docs/architecture.md 5.2). milink takes
 * the device's identity from {@code com.xiaomi.bluetooth} ({@link XiaomiHeadset}), but its
 * battery and noise mode from a control link of its own (MMA), opened through
 * {@code MxBluetoothManager.connectMma}; for a disguised device that link is answered here,
 * never opened:
 *
 * <ul>
 * <li>{@code connectMma} / {@code disconnectMma} report "connected" / "disconnected" to the
 *     manager's callbacks, which is what makes {@code AncBatteryController} keep a model of
 *     the device;
 * <li>{@code getAncState} answers the published noise mode;
 *     {@code AncBatteryController.getHeadsetPropertyBlock} feeds the published battery instead
 *     of asking the link and waiting;
 * <li>{@code AncBatteryController.setAncStateBlock} sends the mode to the app;
 * <li>each state the app publishes reaches the callbacks as the link's own reports would.
 * </ul>
 *
 * <p>None of these classes is obfuscated in this build.
 */
final class MilinkHeadset {
    private static final String MANAGER = "com.xiaomi.mxbluetoothsdk.manager.MxBluetoothManager";
    private static final String CALLBACK = "com.xiaomi.mxbluetoothsdk.manager.IMiaoXiangCallback";
    private static final String CONTROLLER = "com.miui.headset.runtime.AncBatteryController";
    /** {@link RoseModule#kept}: the managers whose callbacks hear the disguised device. */
    private static final String KEPT_MANAGERS = "milink.managers";
    /** {@code AncBatteryController}'s codes: done, and failed. */
    private static final int DONE = 100, FAILED = 201;

    private MilinkHeadset() {}

    @SuppressWarnings("unchecked")
    static void install(RoseModule module, ClassLoader loader, Disguise disguise) throws ReflectiveOperationException {
        Class<?> manager = Class.forName(MANAGER, false, loader);
        Class<?> callback = Class.forName(CALLBACK, false, loader);
        Class<?> controller = Class.forName(CONTROLLER, false, loader);
        Field proxy = manager.getDeclaredField("mCallbackProxy");
        proxy.setAccessible(true);
        Field context = manager.getDeclaredField("mContext");
        context.setAccessible(true);
        Method onConnected = callback.getMethod("onConnectMmaStateChanged", BluetoothDevice.class, boolean.class);
        Method onBattery = callback.getMethod("onBatteryLevel", BluetoothDevice.class, int[].class);
        Method onNoise = callback.getMethod("onReportAncState", BluetoothDevice.class, int.class);
        Method batteryChange = controller.getDeclaredMethod("batteryChange", BluetoothDevice.class, int[].class);
        // The managers whose callbacks hear the disguised device; each controller makes its own.
        // Kept across hot reloads: the managers registered before it stay registered.
        Set<Object> managers = (Set<Object>) module.kept().computeIfAbsent(KEPT_MANAGERS,
                k -> Collections.synchronizedSet(Collections.newSetFromMap(new WeakHashMap<>())));

        hook(module, manager.getDeclaredMethod("registerCallback",
                Class.forName(MANAGER + "$MMACallback", false, loader)), chain -> {
            Object result = chain.proceed();
            managers.add(chain.getThisObject());
            return result;
        });
        hook(module, manager.getDeclaredMethod("connectMma", BluetoothDevice.class), chain -> {
            BluetoothDevice device = (BluetoothDevice) chain.getArg(0);
            if (!disguise.covers(device)) return chain.proceed();
            Object callbacks = proxy.get(chain.getThisObject());
            if (callbacks != null) {
                // The proxy posts to the manager's thread in order: the model exists before the state.
                onConnected.invoke(callbacks, device, true);
                report(disguise.state(device.getAddress()), callbacks, onBattery, onNoise);
            }
            return 1;
        });
        hook(module, manager.getDeclaredMethod("disconnectMma", BluetoothDevice.class), chain -> {
            BluetoothDevice device = (BluetoothDevice) chain.getArg(0);
            if (!disguise.covers(device)) return chain.proceed();
            Object callbacks = proxy.get(chain.getThisObject());
            if (callbacks != null) onConnected.invoke(callbacks, device, false);
            return 1;
        });
        hook(module, manager.getDeclaredMethod("getAncState", BluetoothDevice.class), chain -> {
            BluetoothDevice device = (BluetoothDevice) chain.getArg(0);
            if (!disguise.covers(device)) return chain.proceed();
            RoseDisguise.State state = disguise.state(device.getAddress());
            return state == null ? RoseDisguise.XIAOMI_UNKNOWN : state.noise;
        });
        hook(module, controller.getDeclaredMethod("getHeadsetPropertyBlock", BluetoothDevice.class), chain -> {
            BluetoothDevice device = (BluetoothDevice) chain.getArg(0);
            if (!disguise.covers(device)) return chain.proceed();
            RoseDisguise.State state = disguise.state(device.getAddress());
            if (state == null) return FAILED;
            batteryChange.invoke(chain.getThisObject(), device, new int[] {state.left, state.right, state.box});
            return DONE;
        });
        hook(module, controller.getDeclaredMethod("setAncStateBlock", BluetoothDevice.class, int.class), chain -> {
            BluetoothDevice device = (BluetoothDevice) chain.getArg(0);
            if (!disguise.covers(device)) return chain.proceed();
            disguise.setNoise(anyContext(managers, context), device.getAddress(), (int) chain.getArg(1));
            // The new mode comes back with the app's next state.
            return DONE;
        });

        disguise.onChange(() -> {
            RoseDisguise.State state = disguise.state();
            if (state == null) return;
            List<Object> all;
            synchronized (managers) {
                all = new ArrayList<>(managers);
            }
            for (Object m : all) {
                try {
                    Object callbacks = proxy.get(m);
                    if (callbacks != null) report(state, callbacks, onBattery, onNoise);
                } catch (ReflectiveOperationException | RuntimeException e) {
                    module.log(Log.WARN, RoseModule.TAG, "headset state not reported to milink", e);
                }
            }
        });
        module.log(Log.INFO, RoseModule.TAG, "milink headset disguise installed");
    }

    /** Hands {@code state} to a manager's callbacks as its control link's reports. */
    private static void report(RoseDisguise.State state, Object callbacks, Method onBattery, Method onNoise)
            throws ReflectiveOperationException {
        if (state == null) return;
        BluetoothDevice device = BluetoothAdapter.getDefaultAdapter().getRemoteDevice(state.address);
        onBattery.invoke(callbacks, device, new int[] {state.left, state.right, state.box});
        if (state.noise >= 0) onNoise.invoke(callbacks, device, state.noise);
    }

    private static Context anyContext(Set<Object> managers, Field context) throws IllegalAccessException {
        synchronized (managers) {
            for (Object m : managers) {
                Object c = context.get(m);
                if (c != null) return (Context) c;
            }
        }
        return null;
    }

    private static void hook(XposedModule module, Method m, XposedInterface.Hooker hooker) {
        module.hook(m).setExceptionMode(XposedInterface.ExceptionMode.PROTECTIVE).intercept(hooker);
    }
}
