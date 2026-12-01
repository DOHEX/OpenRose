package io.github.dohex.openrose.android;

import android.content.Context;

/**
 * The Rust core. `nsh package` links the app's nshm, and with it `rose-platform`, into
 * libnsh.so, so the native methods of this package resolve there.
 */
public final class RoseNative {
    static {
        System.loadLibrary("nsh");
    }

    private RoseNative() {}

    /**
     * Gives the core the application Context and this app's class loader, which threads
     * Rust starts need to find {@link RoseBle}. Called once per process, before any
     * NshView exists when a service starts the process.
     */
    static native void init(Context application);
}
