package com.longbridge.nsh;

import android.content.Context;
import android.widget.FrameLayout;

/**
 * Compile-time stand-in for NSH 0.8.0's {@code NshView}: only the members rose-host uses,
 * with their real signatures (nsh-platform-android 0.8.0, {@code java/com/longbridge/nsh}).
 * rose-host compiles against it and never ships it: the packaged APK carries NSH's own class.
 * Check these signatures again when NSH is updated.
 */
public class NshView extends FrameLayout {
    public interface ErrorListener {
        void onError(String message);
    }

    public interface HostHandler {
        void handle(Object data, NshHostReply reply);
    }

    public NshView(Context context) {
        super(context);
        throw new UnsupportedOperationException("compile-time stub");
    }

    public void setErrorListener(ErrorListener listener) {
        throw new UnsupportedOperationException("compile-time stub");
    }

    public boolean setParams(Object params) {
        throw new UnsupportedOperationException("compile-time stub");
    }

    public void handle(String name, HostHandler handler) {
        throw new UnsupportedOperationException("compile-time stub");
    }

    public boolean loadAssetBundle(String dir) {
        throw new UnsupportedOperationException("compile-time stub");
    }

    public boolean handleBack() {
        throw new UnsupportedOperationException("compile-time stub");
    }

    public void destroy() {
        throw new UnsupportedOperationException("compile-time stub");
    }
}
