package io.github.dohex.openrose.android;

import android.companion.AssociationInfo;
import android.companion.CompanionDeviceService;
import android.companion.DevicePresenceEvent;
import android.net.MacAddress;
import android.os.Build;
import android.util.Log;

/**
 * Bound by the system when a device the app is the companion of connects or disconnects
 * (docs/architecture.md 6.1, plain Android). The system starts the process for it, so a
 * killed app still connects and notifies when the headphones come back.
 */
public final class RoseCompanionService extends CompanionDeviceService {
    // The device is present by any means (its audio link, or nearby over BLE) or gone by all.
    // Android 16+ also calls these next to onDevicePresenceEvent, for BLE presence too: an i5
    // advertises as soon as no host holds its LE link, so connecting then takes the control
    // link from the host the headphones just moved to (2026-12-03, Xiaomi 14). There only
    // onDevicePresenceEvent counts. Repeats while it stays present are dropped by RoseHost.
    @Override
    @SuppressWarnings("deprecation")
    public void onDeviceAppeared(AssociationInfo info) {
        String address = address(info);
        Log.i(RoseHost.TAG, "companion appeared: " + address);
        if (address != null && !presenceEvents()) RoseHost.get().deviceAppeared(address);
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onDeviceDisappeared(AssociationInfo info) {
        String address = address(info);
        Log.i(RoseHost.TAG, "companion disappeared: " + address);
        if (address != null && !presenceEvents()) RoseHost.get().deviceDisappeared(address);
    }

    // Android 16+, where the system delivers it. Only the audio link counts here: the i5 stops
    // advertising once anything connects to it, so BLE "disappeared" comes with our own
    // connection.
    @Override
    public void onDevicePresenceEvent(DevicePresenceEvent event) {
        String address = RoseHost.get().addressOf(event.getAssociationId());
        Log.i(RoseHost.TAG, "companion presence event " + event.getEvent() + ": " + address);
        if (address == null) return;
        if (event.getEvent() == DevicePresenceEvent.EVENT_BT_CONNECTED) {
            RoseHost.get().deviceAppeared(address);
        } else if (event.getEvent() == DevicePresenceEvent.EVENT_BT_DISCONNECTED) {
            RoseHost.get().deviceDisappeared(address);
        }
    }

    /** Whether the system delivers onDevicePresenceEvent (Android 16, API 36). */
    private static boolean presenceEvents() {
        return Build.VERSION.SDK_INT >= 36;
    }

    private static String address(AssociationInfo info) {
        MacAddress mac = info.getDeviceMacAddress();
        return mac == null ? null : mac.toString();
    }
}
