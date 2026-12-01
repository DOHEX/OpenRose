package io.github.dohex.openrose.spike.host;

import android.app.Activity;
import android.os.Bundle;
import android.util.Log;
import com.longbridge.nsh.NshView;
import java.util.Map;

/** A second activity hosting the app's own bundle in its own NshView, with `host.params.panel`. */
public final class QuickPanelActivity extends Activity {
    private NshView nsh;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        nsh = new NshView(this);
        nsh.setErrorListener(message -> Log.e(SpikeService.TAG, "panel: " + message));
        nsh.setParams(Map.of("panel", true));
        setContentView(nsh);
        nsh.loadAssetBundle("nsh");
    }

    @Override
    protected void onDestroy() {
        nsh.destroy();
        super.onDestroy();
    }
}
