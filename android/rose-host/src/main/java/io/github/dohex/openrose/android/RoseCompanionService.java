package io.github.dohex.openrose.android;

import android.companion.AssociationInfo;
import android.companion.CompanionDeviceService;
import android.companion.DevicePresenceEvent;
import android.net.MacAddress;
import android.util.Log;

/**
 * Bound by the system when a device the app is the companion of connects or disconnects
 * (docs/architecture.md 6.1, plain Android). The system starts the process for it, so a
 * killed app still connects and notifies when the headphones come back.
 */
public final class RoseCompanionService extends CompanionDeviceService {
    // The device is present by any means (its audio link, or nearby over BLE) or gone by all;
    // HyperOS 4 (Android 17) delivers presence this way. Repeats while it stays present are
    // dropped by RoseHost.
    @Override
    @SuppressWarnings("deprecation")
    public void onDeviceAppeared(AssociationInfo info) {
        String address = address(info);
        Log.i(RoseHost.TAG, "companion appeared: " + address);
        if (address != null) RoseHost.get().deviceAppeared(address);
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onDeviceDisappeared(AssociationInfo info) {
        String address = address(info);
        Log.i(RoseHost.TAG, "companion disappeared: " + address);
        if (address != null) RoseHost.get().deviceDisappeared(address);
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

    private static String address(AssociationInfo info) {
        MacAddress mac = info.getDeviceMacAddress();
        return mac == null ? null : mac.toString();
    }
}
