package io.github.dohex.openrose.android;

import java.util.Locale;

/**
 * What the app and the LSPosed hooks in {@code com.xiaomi.bluetooth} and
 * {@code com.milink.service} share for the Xiaomi headset disguise (docs/architecture.md 5.2):
 * the remote preferences the app publishes, and the broadcast the hooks send back when a
 * system screen switches the noise mode.
 *
 * <p>The app publishes, in the group {@link #PREFS}: {@link #ADDRESSES}, the devices to
 * disguise; {@link #DEVICE_ID}, the Xiaomi model they pass for; and {@link #STATE}, the
 * connected device's battery and noise mode ({@link State#encode}), or an empty string with
 * none connected. Values use Xiaomi's encodings, so the hooks pass them on unchanged.
 */
public final class RoseDisguise {
    public static final String PREFS = "disguise";
    public static final String ADDRESSES = "addresses";
    public static final String DEVICE_ID = "device_id";
    public static final String STATE = "state";
    /**
     * Redmi AirDots 3 Pro 原神版 (K76s): noise control off / ANC / transparency, no spatial
     * audio, and Xiaomi's own code has no special case for it (docs/architecture.md 5.2).
     */
    public static final String DEFAULT_DEVICE_ID = "01010906";

    /** From a hook to the running app: a system screen picked a noise mode. */
    public static final String ACTION_SET_NOISE = "io.github.dohex.openrose.action.SET_NOISE";
    public static final String EXTRA_ADDRESS = "address";
    /** The mode's name as TSX has it ({@link #noiseName}). */
    public static final String EXTRA_MODE = "mode";
    /** The packages whose hooks send {@link #ACTION_SET_NOISE}; the app checks the sender against them. */
    public static final String[] SENDERS = {"com.xiaomi.bluetooth", "com.milink.service"};

    /** Xiaomi's noise modes: off, ANC, transparency; -1 for unknown. */
    public static final int XIAOMI_OFF = 0, XIAOMI_ANC = 1, XIAOMI_TRANSPARENCY = 2, XIAOMI_UNKNOWN = -1;
    /** Xiaomi's byte for a battery slot that was not reported. */
    public static final int XIAOMI_ABSENT = 255;

    private RoseDisguise() {}

    /**
     * Xiaomi's noise mode for a mode name as TSX has it, or {@link #XIAOMI_UNKNOWN} for null.
     * Xiaomi knows three modes, so every kind of noise cancelling is its ANC; with
     * {@code offIsWind} (the user's choice for the device, docs/architecture.md 5.2) wind is
     * its off, as normal still is.
     */
    public static int xiaomiNoise(String noise, boolean offIsWind) {
        if (noise == null) return XIAOMI_UNKNOWN;
        switch (noise) {
            case "normal": return XIAOMI_OFF;
            case "transparency": return XIAOMI_TRANSPARENCY;
            case "wind": return offIsWind ? XIAOMI_OFF : XIAOMI_ANC;
            default: return XIAOMI_ANC;
        }
    }

    /** The mode name for a Xiaomi noise mode, or null for one Xiaomi does not have. */
    public static String noiseName(int xiaomi) {
        switch (xiaomi) {
            case XIAOMI_OFF: return "normal";
            case XIAOMI_ANC: return "anc";
            case XIAOMI_TRANSPARENCY: return "transparency";
            default: return null;
        }
    }

    /** The mode a system screen's pick ({@link #EXTRA_MODE}) sets: its off is wind with {@code offIsWind}. */
    public static String fromSystem(String mode, boolean offIsWind) {
        return offIsWind && mode.equals("normal") ? "wind" : mode;
    }

    /** Xiaomi's battery byte: the percent, with bit 7 while charging; {@link #XIAOMI_ABSENT} for -1. */
    public static int xiaomiBattery(int percent, boolean charging) {
        if (percent < 0) return XIAOMI_ABSENT;
        return Math.min(percent, 100) | (charging ? 0x80 : 0);
    }

    /** The connected device as the hooks see it. Battery slots are Xiaomi bytes. */
    public static final class State {
        /** Upper case, as {@code BluetoothDevice.getAddress()} has it. */
        public final String address;
        public final int left, right, box;
        /** A Xiaomi noise mode. */
        public final int noise;

        public State(String address, int left, int right, int box, int noise) {
            this.address = address.toUpperCase(Locale.ROOT);
            this.left = left;
            this.right = right;
            this.box = box;
            this.noise = noise;
        }

        public String encode() {
            return address + "," + left + "," + right + "," + box + "," + noise;
        }

        /** The state {@link #encode} wrote, or null for none or a value it did not write. */
        public static State decode(String value) {
            if (value == null || value.isEmpty()) return null;
            String[] f = value.split(",", -1);
            if (f.length != 5) return null;
            try {
                return new State(f[0], Integer.parseInt(f[1]), Integer.parseInt(f[2]),
                        Integer.parseInt(f[3]), Integer.parseInt(f[4]));
            } catch (NumberFormatException e) {
                return null;
            }
        }

        /** {@code "L,R,C"}, Xiaomi's cached battery. */
        public String battery() {
            return left + "," + right + "," + box;
        }
    }
}
