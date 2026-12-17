package io.github.dohex.openrose.android;

import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothSocket;
import android.util.Log;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.Arrays;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.RejectedExecutionException;

/**
 * One Classic RFCOMM / SPP control channel for {@link RoseBle}, under the same token and
 * callbacks as its GATT connections. SPP rides the ACL the audio link already holds, which is
 * why RoseLink controls an SPP model this way on Android (docs/architecture.md 4.1).
 *
 * <p>{@link BluetoothSocket#connect} and reads block, so each channel runs a reader thread and a
 * single write thread; {@link #close} unblocks both by closing the socket.
 */
final class RoseSpp implements RoseBle.Channel {
    private static final String TAG = "OpenRoseSpp";
    private static final int READ_CHUNK = 1024;

    private final long token;
    private final BluetoothDevice device;
    private final UUID uuid;
    private final ExecutorService writes = Executors.newSingleThreadExecutor();
    private BluetoothSocket socket;
    private boolean ready;
    private boolean closed;

    private RoseSpp(long token, BluetoothDevice device, UUID uuid) {
        this.token = token;
        this.device = device;
        this.uuid = uuid;
    }

    /**
     * Starts connecting to the paired {@code device}; {@link RoseBle#onReady} reports the outcome.
     * Returns the channel, or throws {@link IllegalStateException} with why it cannot start.
     */
    static RoseSpp open(long token, BluetoothAdapter adapter, BluetoothDevice device, UUID uuid) {
        boolean bonded;
        try {
            bonded = device.getBondState() == BluetoothDevice.BOND_BONDED;
        } catch (SecurityException e) {
            throw new IllegalStateException("SPP connect permission: " + e.getMessage(), e);
        }
        if (!bonded) {
            throw new IllegalStateException(device.getAddress() + " is not paired; SPP needs a paired device");
        }
        try {
            adapter.cancelDiscovery();
        } catch (SecurityException e) {
            Log.i(TAG, "cancelDiscovery not permitted: " + e.getMessage());
        }
        RoseSpp channel = new RoseSpp(token, device, uuid);
        Thread reader = new Thread(channel::run, "OpenRose SPP " + token);
        reader.setDaemon(true);
        reader.start();
        return channel;
    }

    private void run() {
        BluetoothSocket s;
        try {
            s = device.createRfcommSocketToServiceRecord(uuid);
        } catch (IOException | SecurityException e) {
            fail("RFCOMM socket: " + e.getMessage());
            return;
        }
        synchronized (this) {
            if (closed) {
                closeQuietly(s);
                return;
            }
            socket = s;
        }
        InputStream in;
        try {
            s.connect();
            in = s.getInputStream();
        } catch (IOException | SecurityException e) {
            fail("RFCOMM connect: " + e.getMessage());
            return;
        }
        synchronized (this) {
            if (closed) return;
            ready = true;
        }
        RoseBle.onReady(token, null);
        read(in);
    }

    private void read(InputStream in) {
        byte[] buffer = new byte[READ_CHUNK];
        try {
            int n;
            while ((n = in.read(buffer)) >= 0) {
                if (n == 0) continue;
                if (!RoseBle.onNotify(token, Arrays.copyOf(buffer, n))) {
                    Log.w(TAG, "lost a chunk (session queue full or value unreadable); closing channel " + token);
                    break;
                }
            }
        } catch (IOException e) {
            Log.i(TAG, "channel " + token + " ended: " + e.getMessage());
        }
        close();
    }

    private void fail(String why) {
        boolean report;
        synchronized (this) {
            report = !closed && !ready;
            ready = true;
        }
        if (report) RoseBle.onReady(token, why);
        close();
    }

    @Override
    public String writeFrame(byte[] frame) {
        BluetoothSocket s;
        synchronized (this) {
            if (!ready || closed) return "not connected";
            s = socket;
        }
        try {
            writes.execute(() -> {
                try {
                    OutputStream out = s.getOutputStream();
                    out.write(frame);
                    out.flush();
                    RoseBle.onWritten(token, null);
                } catch (IOException e) {
                    RoseBle.onWritten(token, "SPP write: " + e.getMessage());
                    close();
                }
            });
            return null;
        } catch (RejectedExecutionException e) {
            return "not connected";
        }
    }

    @Override
    public void close() {
        BluetoothSocket s;
        synchronized (this) {
            if (closed) return;
            closed = true;
            s = socket;
        }
        RoseBle.forget(token);
        writes.shutdownNow();
        if (s != null) closeQuietly(s);
        RoseBle.onClosed(token);
    }

    private static void closeQuietly(BluetoothSocket s) {
        try {
            s.close();
        } catch (IOException e) {
            Log.i(TAG, "close: " + e.getMessage());
        }
    }
}
