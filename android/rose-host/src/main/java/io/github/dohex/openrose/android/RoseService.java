package io.github.dohex.openrose.android;

import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.IBinder;
import android.util.Log;

/**
 * The connectedDevice foreground service that keeps the process, and with it the hub's
 * session, alive while a device is connecting or connected. {@link RoseHost} starts and
 * stops it from the hub's snapshots and draws its notification; it holds nothing itself.
 */
public final class RoseService extends Service {
    /** Main thread only. */
    static boolean running;

    @Override
    public void onCreate() {
        super.onCreate();
        running = true;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(RoseHost.SERVICE_ID, RoseHost.get().serviceNotification(),
                        ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE);
            } else {
                startForeground(RoseHost.SERVICE_ID, RoseHost.get().serviceNotification());
            }
        } catch (RuntimeException e) {
            // Android 14+ refuses a connectedDevice service without the nearby-devices permission.
            Log.w(RoseHost.TAG, "foreground service refused", e);
            stopSelf();
        }
        return START_NOT_STICKY;
    }

    @Override
    public void onDestroy() {
        running = false;
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
