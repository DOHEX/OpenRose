package io.github.dohex.openrose.spike.host;

/** The Rust core in libnsh.so (the app's nshm is linked into it by nsh package). */
final class SpikeNative {
    static {
        System.loadLibrary("nsh");
    }

    private SpikeNative() {}

    /** Starts the core once per process; it calls {@link SpikeService#onTick} every second. */
    static native void startCore(SpikeService service);
}
