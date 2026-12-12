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
