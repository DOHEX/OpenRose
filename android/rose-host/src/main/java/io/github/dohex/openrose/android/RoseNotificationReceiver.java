package io.github.dohex.openrose.android;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** The connection notification's buttons (and the island's, which reuse them); not exported. */
public final class RoseNotificationReceiver extends BroadcastReceiver {
    static final String ACTION_CYCLE_NOISE = "io.github.dohex.openrose.action.CYCLE_NOISE";
    static final String ACTION_HANDOFF_CLAIM = "io.github.dohex.openrose.action.HANDOFF_CLAIM";

    @Override
    public void onReceive(Context context, Intent intent) {
        RoseHost host = RoseHost.get();
        if (host == null || intent == null) return;
        String action = intent.getAction();
        if (ACTION_CYCLE_NOISE.equals(action)) host.cycleNoise();
        else if (ACTION_HANDOFF_CLAIM.equals(action)) host.handoffClaim();
    }
}
