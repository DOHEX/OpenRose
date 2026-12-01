package io.github.dohex.openrose.android;

import android.app.Activity;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;
import android.window.OnBackInvokedDispatcher;
import com.longbridge.nsh.NshView;
import java.util.Map;

/**
 * The quick panel (docs/architecture.md 6.6): a transparent activity over whatever is in
 * front, hosting the app's own bundle in its own NshView with {@code host.params.panel}.
 * The bundle draws the sheet and its scrim; it asks to close ({@code panel.close}) or to
 * open the full app ({@code panel.openApp}). Same process as the service, so it reads and
 * drives the same session.
 */
public final class QuickPanelActivity extends Activity {
    private NshView nsh;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (Build.VERSION.SDK_INT >= 30) getWindow().setDecorFitsSystemWindows(false);
        nsh = new NshView(this);
        nsh.setErrorListener(message -> Log.e(RoseHost.TAG, "panel: " + message));
        nsh.setParams(Map.of("panel", true));
        nsh.handle("panel.close", (data, reply) -> {
            reply.resolve(null);
            finish();
        });
        nsh.handle("panel.openApp", (data, reply) -> {
            reply.resolve(null);
            Intent app = getPackageManager().getLaunchIntentForPackage(getPackageName());
            if (app != null) startActivity(app.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            finish();
        });
        setContentView(nsh);
        nsh.loadAssetBundle("nsh");
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::back);
        }
    }

    private void back() {
        if (!nsh.handleBack()) finish();
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        back();
    }

    @Override
    public void finish() {
        super.finish();
        // The sheet animates itself; the window just goes.
        overridePendingTransition(0, 0);
    }

    @Override
    protected void onDestroy() {
        nsh.destroy();
        super.onDestroy();
    }
}
