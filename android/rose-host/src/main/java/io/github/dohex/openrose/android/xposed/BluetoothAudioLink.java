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
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.Collections;
import java.util.Map;
import java.util.WeakHashMap;
import java.util.function.Consumer;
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
 *
 * <p>After a hot reload ({@link RoseModule}) the service is already created: the receiver goes
 * on the running one, which the previous generation kept, and the old receiver is unregistered.
 */
final class BluetoothAudioLink {
    private static final String ADAPTER_SERVICE = "com.android.bluetooth.btservice.AdapterService";
    /** {@link RoseModule#kept}: the running {@code AdapterService}. */
    private static final String KEPT_SERVICE = "audio_link.adapter_service";

    private BluetoothAudioLink() {}

    static void install(RoseModule module, ClassLoader loader) throws ReflectiveOperationException {
        Class<?> service = Class.forName(ADAPTER_SERVICE, false, loader);
        Method onCreate = service.getDeclaredMethod("onCreate");
        Method connect = service.getDeclaredMethod("connectAllEnabledProfiles", BluetoothDevice.class);
        Method disconnect = disconnectMethod(service);
        Field nativeInterface = nativeInterfaceField(service);
        Method disconnectAcl = disconnectAclMethod(nativeInterface);
        Method disconnectAllAcl = disconnectAllAclMethod(service);
        String permission = RoseAudioLink.permission(module.getModuleApplicationInfo().packageName);
        SharedPreferences known = module.getRemotePreferences(RoseWakeReceiver.PREFS);
        // This generation's receiver on each service, unregistered when the service is destroyed.
        Map<Context, BroadcastReceiver> receivers = Collections.synchronizedMap(new WeakHashMap<>());
        Consumer<Context> listen = adapterService -> {
            BroadcastReceiver receiver = new BroadcastReceiver() {
                @Override
                public void onReceive(Context context, Intent intent) {
                    setResultCode(handle(module, adapterService, known, connect, disconnect,
                            nativeInterface, disconnectAcl, disconnectAllAcl, intent));
                }
            };
            adapterService.registerReceiver(receiver, new IntentFilter(RoseAudioLink.ACTION),
                    permission, null, Context.RECEIVER_EXPORTED);
            receivers.put(adapterService, receiver);
            module.kept().put(KEPT_SERVICE, adapterService);
        };
        module.retire(() -> {
            synchronized (receivers) {
                receivers.forEach(BluetoothAudioLink::unregister);
                receivers.clear();
            }
        });
        module.hook(onCreate)
                .setExceptionMode(XposedInterface.ExceptionMode.PROTECTIVE)
                .intercept(chain -> {
                    Object result = chain.proceed();
                    listen.accept((Context) chain.getThisObject());
                    return result;
                });
        try {
            module.hook(service.getDeclaredMethod("onDestroy"))
                    .setExceptionMode(XposedInterface.ExceptionMode.PROTECTIVE)
                    .intercept(chain -> {
                        Context adapterService = (Context) chain.getThisObject();
                        unregister(adapterService, receivers.remove(adapterService));
                        module.kept().remove(KEPT_SERVICE, adapterService);
                        return chain.proceed();
                    });
        } catch (NoSuchMethodException e) {
            module.log(Log.WARN, RoseModule.TAG, "AdapterService has no onDestroy", e);
        }
        Object running = module.kept().get(KEPT_SERVICE);
        if (running instanceof Context) listen.accept((Context) running);
        module.log(Log.INFO, RoseModule.TAG, "audio link control installed"
                + (running instanceof Context ? " on the running service" : ""));
    }

    private static void unregister(Context adapterService, BroadcastReceiver receiver) {
        if (receiver == null) return;
        try {
            adapterService.unregisterReceiver(receiver);
        } catch (IllegalArgumentException gone) {
            // Already unregistered.
        }
    }

    private static Method disconnectMethod(Class<?> service) throws NoSuchMethodException {
        try {
            return service.getDeclaredMethod("disconnectAllEnabledProfiles", BluetoothDevice.class, int.class);
        } catch (NoSuchMethodException e) {
            return service.getDeclaredMethod("disconnectAllEnabledProfiles", BluetoothDevice.class);
        }
    }
    private static Field nativeInterfaceField(Class<?> service) {
        try {
            Field field = service.getDeclaredField("mNativeInterface");
            field.setAccessible(true);
            return field;
        } catch (NoSuchFieldException e) {
            return null;
        }
    }

    private static Method disconnectAclMethod(Field nativeInterface) {
        if (nativeInterface == null) return null;
        try {
            Method m = nativeInterface.getType().getDeclaredMethod("disconnectAcl", BluetoothDevice.class, int.class);
            m.setAccessible(true);
            return m;
        } catch (NoSuchMethodException e) {
            return null;
        }
    }

    private static Method disconnectAllAclMethod(Class<?> service) {
        try {
            Method m = service.getDeclaredMethod("disconnectAllAcl", BluetoothDevice.class, int.class);
            m.setAccessible(true);
            return m;
        } catch (NoSuchMethodException e) {
            return null;
        }
    }

    private static int handle(XposedModule module, Context adapterService, SharedPreferences known,
            Method connect, Method disconnect, Field nativeInterface, Method disconnectAcl,
            Method disconnectAllAcl, Intent intent) {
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
            boolean aclDropped = false;
            if (!up) {
                // Earbuds that keep a GATT-over-BR/EDR L2CAP channel to system GattService stay
                // tethered on BR/EDR ACL after profiles disconnect, blocking the peer from paging.
                aclDropped = dropBrEdrAcl(adapterService, device, nativeInterface, disconnectAcl, disconnectAllAcl);
            }
            module.log(Log.INFO, RoseModule.TAG,
                    (up ? "connect " : "disconnect ") + address + ": " + code + (up ? "" : " (acl=" + aclDropped + ")"));
            return code;
        } catch (ReflectiveOperationException e) {
            module.log(Log.ERROR, RoseModule.TAG, "audio link of " + address, e);
            return RoseAudioLink.HOOK_FAILED;
        }
    }

    private static boolean dropBrEdrAcl(Context adapterService, BluetoothDevice device,
            Field nativeInterface, Method disconnectAcl, Method disconnectAllAcl)
            throws ReflectiveOperationException {
        if (nativeInterface != null && disconnectAcl != null) {
            Object ni = nativeInterface.get(adapterService);
            if (ni != null) {
                Object ok = disconnectAcl.invoke(ni, device, BluetoothDevice.TRANSPORT_BREDR);
                return Boolean.TRUE.equals(ok);
            }
        }
        if (disconnectAllAcl != null) {
            Object rc = disconnectAllAcl.invoke(adapterService, device, 0);
            return rc == null || Integer.valueOf(0).equals(rc) || Boolean.TRUE.equals(rc);
        }
        return false;
    }
}
