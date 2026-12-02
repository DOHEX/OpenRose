package io.github.dohex.openrose.android.xposed;

import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.util.Log;
import io.github.dohex.openrose.android.RoseAudioLink;
import io.github.dohex.openrose.android.RoseWakeReceiver;
import io.github.libxposed.api.XposedInterface;
import io.github.libxposed.api.XposedModule;
import java.lang.reflect.Method;

/**
 * In {@code com.android.bluetooth}: connects or disconnects the audio link of a device OpenRose
 * knows, when OpenRose asks (handoff, docs/architecture.md 7.2). An app needs
 * {@code BLUETOOTH_PRIVILEGED} for that; the stack's own process has it.
 *
 * <p>Once {@code AdapterService} is created, a receiver is registered in it that requires
 * {@link RoseAudioLink#permission}, a signature permission of the app, so no other app gets
 * through. It calls {@code connectAllEnabledProfiles} / {@code disconnectAllEnabledProfiles},
 * the path of {@code BluetoothDevice.connect()} / {@code disconnect()}, and answers the ordered
 * broadcast with the stack's status code (0 accepted). HyperOS adds a disconnect reason
 * argument ({@code disconnectAllEnabledProfiles(BluetoothDevice, int)}); AOSP has none.
 */
final class BluetoothAudioLink {
    private static final String ADAPTER_SERVICE = "com.android.bluetooth.btservice.AdapterService";

    private BluetoothAudioLink() {}

    static void install(XposedModule module, ClassLoader loader) throws ReflectiveOperationException {
        Class<?> service = Class.forName(ADAPTER_SERVICE, false, loader);
        Method onCreate = service.getDeclaredMethod("onCreate");
        Method connect = service.getDeclaredMethod("connectAllEnabledProfiles", BluetoothDevice.class);
        Method disconnect = disconnectMethod(service);
        String permission = RoseAudioLink.permission(module.getModuleApplicationInfo().packageName);
        SharedPreferences known = module.getRemotePreferences(RoseWakeReceiver.PREFS);
        module.hook(onCreate)
                .setExceptionMode(XposedInterface.ExceptionMode.PROTECTIVE)
                .intercept(chain -> {
                    Object result = chain.proceed();
                    Context adapterService = (Context) chain.getThisObject();
                    BroadcastReceiver receiver = new BroadcastReceiver() {
                        @Override
                        public void onReceive(Context context, Intent intent) {
                            setResultCode(handle(module, adapterService, known, connect, disconnect, intent));
                        }
                    };
                    adapterService.registerReceiver(receiver, new IntentFilter(RoseAudioLink.ACTION),
                            permission, null, Context.RECEIVER_EXPORTED);
                    return result;
                });
        module.log(Log.INFO, RoseModule.TAG, "audio link control installed");
    }

    private static Method disconnectMethod(Class<?> service) throws NoSuchMethodException {
        try {
            return service.getDeclaredMethod("disconnectAllEnabledProfiles", BluetoothDevice.class, int.class);
        } catch (NoSuchMethodException e) {
            return service.getDeclaredMethod("disconnectAllEnabledProfiles", BluetoothDevice.class);
        }
    }

    private static int handle(XposedModule module, Context adapterService, SharedPreferences known,
            Method connect, Method disconnect, Intent intent) {
        String address = intent.getStringExtra(RoseAudioLink.EXTRA_ADDRESS);
        boolean up = intent.getBooleanExtra(RoseAudioLink.EXTRA_CONNECT, false);
        if (address == null || !BluetoothWake.knows(known, address)) return RoseAudioLink.UNKNOWN_DEVICE;
        BluetoothDevice device = BluetoothAdapter.getDefaultAdapter().getRemoteDevice(address);
        try {
            Object status;
            if (up) {
                status = connect.invoke(adapterService, device);
            } else if (disconnect.getParameterCount() == 2) {
                status = disconnect.invoke(adapterService, device, 0);
            } else {
                status = disconnect.invoke(adapterService, device);
            }
            int code = (int) status;
            module.log(Log.INFO, RoseModule.TAG, (up ? "connect " : "disconnect ") + address + ": " + code);
            return code;
        } catch (ReflectiveOperationException e) {
            module.log(Log.ERROR, RoseModule.TAG, "audio link of " + address, e);
            return RoseAudioLink.HOOK_FAILED;
        }
    }
}
