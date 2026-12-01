package io.github.dohex.openrose.android;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** The connection notification's buttons (and the island's, which reuse them); not exported. */
public final class RoseNotificationReceiver extends BroadcastReceiver {
    static final String ACTION_CYCLE_NOISE = "io.github.dohex.openrose.action.CYCLE_NOISE";

    @Override
    public void onReceive(Context context, Intent intent) {
        RoseHost host = RoseHost.get();
        if (host != null && ACTION_CYCLE_NOISE.equals(intent.getAction())) host.cycleNoise();
    }
}
