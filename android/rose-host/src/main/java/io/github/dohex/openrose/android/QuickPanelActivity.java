package io.github.dohex.openrose.android;

import android.animation.ValueAnimator;
import android.app.Activity;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;
import android.view.WindowManager;
import android.window.OnBackInvokedDispatcher;
import com.longbridge.nsh.NshView;
import java.util.Map;

/**
 * The quick panel (docs/architecture.md 6.6): a transparent activity over whatever is in
 * front, hosting the app's own bundle in its own NshView with {@code host.params.panel}.
 * The bundle draws the sheet and its scrim; it asks to close ({@code panel.close}) or to
 * open the full app ({@code panel.openApp}). Same process as the service, so it reads and
 * drives the same session.
 *
 * <p>From Android 12, where the system blurs across windows and has it on (not in battery
 * saver, not on a device that turned it off), the window blurs what is behind it: the
 * radius grows as the sheet comes in and shrinks as soon as the bundle starts closing it
 * ({@code panel.unblur}). {@code host.params.blur} tells the bundle, which then lightens
 * its scrim and lets the blur through the panel. Without it the panel looks as before.
 */
public final class QuickPanelActivity extends Activity {
    /** How far the blur reaches, in dp. */
    private static final int BLUR_RADIUS_DP = 32;
    /** Close to the sheet's own slide in and out. */
    private static final long BLUR_IN_MS = 300;
    private static final long BLUR_OUT_MS = 200;

    private NshView nsh;
    private ValueAnimator blurAnimator;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (Build.VERSION.SDK_INT >= 30) getWindow().setDecorFitsSystemWindows(false);
        nsh = new NshView(this);
        nsh.setErrorListener(message -> Log.e(RoseHost.TAG, "panel: " + message));
        boolean blur = Build.VERSION.SDK_INT >= 31
                && getSystemService(WindowManager.class).isCrossWindowBlurEnabled();
        if (blur) {
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_BLUR_BEHIND);
            animateBlur(Math.round(BLUR_RADIUS_DP * getResources().getDisplayMetrics().density),
                    BLUR_IN_MS);
        }
        nsh.setParams(Map.of("panel", true, "blur", blur));
        nsh.handle("panel.unblur", (data, reply) -> {
            reply.resolve(null);
            animateBlur(0, BLUR_OUT_MS);
        });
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

    /** Moves the blur behind the window to {@code radius} px; the animator scale applies. */
    private void animateBlur(int radius, long durationMs) {
        if (Build.VERSION.SDK_INT < 31) return;
        if (blurAnimator != null) blurAnimator.cancel();
        int from = getWindow().getAttributes().getBlurBehindRadius();
        blurAnimator = ValueAnimator.ofInt(from, radius).setDuration(durationMs);
        blurAnimator.addUpdateListener(animator -> {
            WindowManager.LayoutParams params = getWindow().getAttributes();
            params.setBlurBehindRadius((int) animator.getAnimatedValue());
            getWindow().setAttributes(params);
        });
        blurAnimator.start();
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
        if (blurAnimator != null) blurAnimator.cancel();
        nsh.destroy();
        super.onDestroy();
    }
}
