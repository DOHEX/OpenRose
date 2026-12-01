package io.github.dohex.openrose.spike.host;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.IBinder;
import android.os.Process;
import android.os.SystemClock;
import android.util.Log;

/** connectedDevice foreground service that starts the Rust core with no activity and no NshView. */
public final class SpikeService extends Service {
    static final String TAG = "OpenRosePkgSpike";
    private static final String CHANNEL = "connection";
    private static final int ID = 1;
    private NotificationManager notifications;

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        long t0 = SystemClock.elapsedRealtime();
        notifications = getSystemService(NotificationManager.class);
        notifications.createNotificationChannel(
                new NotificationChannel(CHANNEL, "Headphone connection", NotificationManager.IMPORTANCE_LOW));
        startForeground(ID, build("starting core"), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE);
        SpikeNative.startCore(this);
        Log.i(TAG, "core started in pid " + Process.myPid() + " after " + (SystemClock.elapsedRealtime() - t0) + " ms");
        return START_NOT_STICKY;
    }

    /** Called by Rust from its own thread. */
    void onTick(int n) {
        long t = SystemClock.elapsedRealtime();
        notifications.notify(ID, build("Rust tick " + n));
        Log.i(TAG, "tick " + n + " at " + t + " notify took " + (SystemClock.elapsedRealtime() - t) + " ms");
    }

    private Notification build(String text) {
        PendingIntent panel = PendingIntent.getActivity(this, 0,
                new Intent(this, QuickPanelActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        return new Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.stat_sys_data_bluetooth)
                .setContentTitle("OpenRose package spike")
                .setContentText(text)
                .setContentIntent(panel)
                .setOnlyAlertOnce(true)
                .setOngoing(true)
                .build();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
