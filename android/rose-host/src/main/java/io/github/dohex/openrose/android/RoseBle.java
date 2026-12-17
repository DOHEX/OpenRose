package io.github.dohex.openrose.android;

import android.app.Application;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothGatt;
import android.bluetooth.BluetoothGattCallback;
import android.bluetooth.BluetoothGattCharacteristic;
import android.bluetooth.BluetoothGattDescriptor;
import android.bluetooth.BluetoothGattService;
import android.bluetooth.BluetoothManager;
import android.bluetooth.BluetoothProfile;
import android.bluetooth.BluetoothStatusCodes;
import android.bluetooth.le.BluetoothLeScanner;
import android.bluetooth.le.ScanCallback;
import android.bluetooth.le.ScanRecord;
import android.bluetooth.le.ScanResult;
import android.bluetooth.le.ScanSettings;
import android.content.Context;
import android.os.Build;
import android.util.Log;
import android.util.SparseArray;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Bluetooth for the Rust backend (`rose-platform` `android.rs`): BLE scans, GATT control
 * connections and, through {@link RoseSpp}, Classic SPP ones. Rust calls the static methods from
 * its own threads; they return {@code null} or the reason they failed, never throw. Results
 * come back through the native callbacks, on Binder or channel threads. One operation runs at a
 * time per channel: Rust writes one frame and waits for {@link #onWritten} before the next.
 */
public final class RoseBle {
    /** A control channel under a token: a GATT connection or an SPP socket. */
    interface Channel {
        /** Starts writing one frame; {@link #onWritten} follows. Null, or why it did not start. */
        String writeFrame(byte[] frame);

        /** Disconnects; {@link #onClosed} follows once. */
        void close();
    }

    private static final String TAG = "OpenRoseBle";
    private static final UUID CCCD = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb");
    /**
     * The ATT MTU requested before service discovery. Android keeps the default 23 (20-byte
     * notifications) unless asked, and a headset drops replies that do not fit (SportFeel's
     * 21-byte key record, issue #18).
     */
    private static final int MTU = 512;

    private static Application context;
    private static ScanCallback scanCallback;
    private static final Map<Long, Channel> connections = new ConcurrentHashMap<>();

    private RoseBle() {}

    static void attach(Application application) {
        context = application;
    }

    private static BluetoothAdapter adapter() {
        BluetoothManager manager = context.getSystemService(BluetoothManager.class);
        return manager == null ? null : manager.getAdapter();
    }

    private static String failure(String what, Throwable t) {
        Log.w(TAG, what, t);
        return what + ": " + t;
    }

    /** {@link RoseAudioLink#state}: 2 media, 1 call only, 0 none, -1 unknown. */
    static int audioLinkState(String address) {
        return RoseAudioLink.state(address);
    }

    /** {@link RoseAudioLink#request}; blocks up to 2 s. */
    static String audioLink(String address, boolean connect) {
        try {
            return RoseAudioLink.request(address, connect);
        } catch (Throwable t) {
            return failure(connect ? "audio connect" : "audio disconnect", t);
        }
    }

    /** {@link RoseAudioLink#pause}: 1 when something was playing. */
    static int pausePlayback() {
        return RoseAudioLink.pause() ? 1 : 0;
    }

    /** Starts a low-latency scan with no filter; each result goes to {@link #onScan}. */
    static synchronized String startScan() {
        try {
            BluetoothAdapter adapter = adapter();
            if (adapter == null) return "no Bluetooth adapter";
            if (!adapter.isEnabled()) return "Bluetooth is off";
            BluetoothLeScanner scanner = adapter.getBluetoothLeScanner();
            if (scanner == null) return "no LE scanner";
            if (scanCallback != null) scanner.stopScan(scanCallback);
            scanCallback = new ScanCallback() {
                @Override
                public void onScanResult(int type, ScanResult result) {
                    report(result);
                }

                @Override
                public void onBatchScanResults(List<ScanResult> results) {
                    for (ScanResult r : results) report(r);
                }

                @Override
                public void onScanFailed(int code) {
                    Log.w(TAG, "scan failed: " + code);
                }
            };
            ScanSettings settings = new ScanSettings.Builder()
                    .setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY)
                    .build();
            scanner.startScan(null, settings, scanCallback);
            return null;
        } catch (SecurityException e) {
            return failure("scan permission", e);
        } catch (Throwable t) {
            return failure("start scan", t);
        }
    }

    static synchronized void stopScan() {
        try {
            BluetoothAdapter adapter = adapter();
            if (scanCallback != null && adapter != null && adapter.getBluetoothLeScanner() != null) {
                adapter.getBluetoothLeScanner().stopScan(scanCallback);
            }
        } catch (SecurityException e) {
            Log.w(TAG, "stop scan permission", e);
        } catch (Throwable t) {
            Log.w(TAG, "stop scan", t);
        }
        scanCallback = null;
    }

    private static void report(ScanResult result) {
        BluetoothDevice device = result.getDevice();
        ScanRecord record = result.getScanRecord();
        String name = record != null ? record.getDeviceName() : null;
        int[] ids = new int[0];
        byte[][] data = new byte[0][];
        if (record != null && record.getManufacturerSpecificData() != null) {
            SparseArray<byte[]> m = record.getManufacturerSpecificData();
            ids = new int[m.size()];
            data = new byte[m.size()][];
            for (int i = 0; i < m.size(); i++) {
                ids[i] = m.keyAt(i);
                data[i] = m.valueAt(i);
            }
        }
        onScan(device.getAddress(), name, result.getRssi(), ids, data);
    }

    /** Paired devices as {@code "address\nname"} (name may be empty); empty when unavailable. */
    static String[] bonded() {
        try {
            BluetoothAdapter adapter = adapter();
            if (adapter == null) return new String[0];
            Set<BluetoothDevice> devices = adapter.getBondedDevices();
            List<String> out = new ArrayList<>();
            for (BluetoothDevice d : devices) {
                String name = d.getName();
                out.add(d.getAddress() + "\n" + (name == null ? "" : name));
            }
            return out.toArray(new String[0]);
        } catch (SecurityException e) {
            Log.w(TAG, "bonded devices permission", e);
            return new String[0];
        } catch (Throwable t) {
            Log.w(TAG, "bonded devices", t);
            return new String[0];
        }
    }

    /**
     * Connects over LE, finds the control characteristics and enables notifications;
     * {@link #onReady} reports the outcome. {@code token} names the connection in every
     * later call and callback.
     */
    static String connect(long token, String address, String service, String write, String notify) {
        try {
            BluetoothAdapter adapter = adapter();
            if (adapter == null) return "no Bluetooth adapter";
            if (!adapter.isEnabled()) return "Bluetooth is off";
            BluetoothDevice device = adapter.getRemoteDevice(address);
            Connection c = new Connection(token, UUID.fromString(service), UUID.fromString(write), UUID.fromString(notify));
            connections.put(token, c);
            c.gatt = device.connectGatt(context, false, c, BluetoothDevice.TRANSPORT_LE);
            if (c.gatt == null) {
                connections.remove(token);
                return "connectGatt returned null";
            }
            return null;
        } catch (SecurityException e) {
            connections.remove(token);
            return failure("connect permission", e);
        } catch (Throwable t) {
            connections.remove(token);
            return failure("connect", t);
        }
    }

    /**
     * Opens an RFCOMM channel to the paired device's SPP service {@code uuid};
     * {@link #onReady} reports the outcome, and the channel then takes {@link #write} and
     * {@link #disconnect} like a GATT connection.
     */
    static String connectSpp(long token, String address, String uuid) {
        try {
            BluetoothAdapter adapter = adapter();
            if (adapter == null) return "no Bluetooth adapter";
            if (!adapter.isEnabled()) return "Bluetooth is off";
            BluetoothDevice device = adapter.getRemoteDevice(address);
            connections.put(token, RoseSpp.open(token, adapter, device, UUID.fromString(uuid)));
            return null;
        } catch (IllegalStateException e) {
            return e.getMessage();
        } catch (SecurityException e) {
            return failure("SPP connect permission", e);
        } catch (Throwable t) {
            return failure("SPP connect", t);
        }
    }

    /** Writes one frame; {@link #onWritten} reports when the stack is done with it. */
    static String write(long token, byte[] frame) {
        Channel c = connections.get(token);
        if (c == null) return "not connected";
        try {
            return c.writeFrame(frame);
        } catch (Throwable t) {
            return failure("write", t);
        }
    }

    /** Disconnects and releases the channel; {@link #onClosed} follows once. */
    static void disconnect(long token) {
        Channel c = connections.get(token);
        if (c != null) c.close();
    }

    /** Drops a closed channel. */
    static void forget(long token) {
        connections.remove(token);
    }

    private static final class Connection extends BluetoothGattCallback implements Channel {
        final long token;
        final UUID serviceUuid;
        final UUID writeUuid;
        final UUID notifyUuid;
        volatile BluetoothGatt gatt;
        BluetoothGattCharacteristic write;
        private boolean ready;
        private boolean discovering;
        private boolean closed;

        Connection(long token, UUID service, UUID write, UUID notify) {
            this.token = token;
            this.serviceUuid = service;
            this.writeUuid = write;
            this.notifyUuid = notify;
        }

        private void fail(String why) {
            if (!ready) {
                ready = true;
                onReady(token, why);
            }
            close();
        }

        @Override
        public synchronized void close() {
            if (closed) return;
            closed = true;
            connections.remove(token);
            BluetoothGatt g = gatt;
            if (g != null) {
                try {
                    g.disconnect();
                    g.close();
                } catch (SecurityException e) {
                    Log.w(TAG, "close permission", e);
                } catch (Throwable t) {
                    Log.w(TAG, "close", t);
                }
            }
            onClosed(token);
        }

        @Override
        public void onConnectionStateChange(BluetoothGatt g, int status, int state) {
            if (state == BluetoothProfile.STATE_CONNECTED && status == BluetoothGatt.GATT_SUCCESS) {
                try {
                    if (!g.requestMtu(MTU)) discover(g);
                } catch (SecurityException e) {
                    fail("requestMtu permission: " + e.getMessage());
                }
            } else if (state == BluetoothProfile.STATE_DISCONNECTED || status != BluetoothGatt.GATT_SUCCESS) {
                fail("connection state " + state + ", status " + status);
            }
        }

        @Override
        public void onMtuChanged(BluetoothGatt g, int mtu, int status) {
            Log.i(TAG, "MTU " + mtu + ", status " + status);
            discover(g);
        }

        /** Starts service discovery once; a later MTU change (headset-initiated) is ignored. */
        private void discover(BluetoothGatt g) {
            if (discovering) return;
            discovering = true;
            try {
                if (!g.discoverServices()) fail("discoverServices refused");
            } catch (SecurityException e) {
                fail("discoverServices permission: " + e.getMessage());
            }
        }

        @Override
        public void onServicesDiscovered(BluetoothGatt g, int status) {
            if (status != BluetoothGatt.GATT_SUCCESS) {
                fail("service discovery status " + status);
                return;
            }
            BluetoothGattService service = g.getService(serviceUuid);
            if (service == null) {
                List<String> found = new ArrayList<>();
                for (BluetoothGattService s : g.getServices()) found.add(s.getUuid().toString());
                fail("control service " + serviceUuid + " not found; GATT services: " + found);
                return;
            }
            BluetoothGattCharacteristic w = service.getCharacteristic(writeUuid);
            BluetoothGattCharacteristic n = service.getCharacteristic(notifyUuid);
            if (w == null || n == null) {
                fail("control characteristics missing (write " + (w != null) + ", notify " + (n != null) + ")");
                return;
            }
            write = w;
            try {
                if (!g.setCharacteristicNotification(n, true)) {
                    fail("setCharacteristicNotification refused");
                    return;
                }
            } catch (SecurityException e) {
                fail("setCharacteristicNotification permission: " + e.getMessage());
                return;
            }
            BluetoothGattDescriptor cccd = n.getDescriptor(CCCD);
            if (cccd == null) {
                ready = true;
                onReady(token, null);
                return;
            }
            boolean indicate = (n.getProperties() & BluetoothGattCharacteristic.PROPERTY_NOTIFY) == 0;
            byte[] value = indicate
                    ? BluetoothGattDescriptor.ENABLE_INDICATION_VALUE
                    : BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE;
            String error = writeDescriptor(g, cccd, value);
            if (error != null) fail(error);
        }

        @SuppressWarnings("deprecation")
        private static String writeDescriptor(BluetoothGatt g, BluetoothGattDescriptor d, byte[] value) {
            try {
                if (Build.VERSION.SDK_INT >= 33) {
                    int code = g.writeDescriptor(d, value);
                    return code == BluetoothStatusCodes.SUCCESS ? null : "CCCD write code " + code;
                }
                d.setValue(value);
                return g.writeDescriptor(d) ? null : "CCCD write refused";
            } catch (SecurityException e) {
                return "CCCD write permission: " + e.getMessage();
            }
        }

        @Override
        public void onDescriptorWrite(BluetoothGatt g, BluetoothGattDescriptor d, int status) {
            if (ready || !CCCD.equals(d.getUuid())) return;
            if (status != BluetoothGatt.GATT_SUCCESS) {
                fail("CCCD write status " + status);
                return;
            }
            ready = true;
            onReady(token, null);
        }

        @Override
        @SuppressWarnings("deprecation")
        public String writeFrame(byte[] frame) {
            BluetoothGatt g = gatt;
            if (write == null) return "not connected";
            int type = (write.getProperties() & BluetoothGattCharacteristic.PROPERTY_WRITE) != 0
                    ? BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT
                    : BluetoothGattCharacteristic.WRITE_TYPE_NO_RESPONSE;
            try {
                if (Build.VERSION.SDK_INT >= 33) {
                    int code = g.writeCharacteristic(write, frame, type);
                    return code == BluetoothStatusCodes.SUCCESS ? null : "writeCharacteristic code " + code;
                }
                write.setWriteType(type);
                write.setValue(frame);
                return g.writeCharacteristic(write) ? null : "writeCharacteristic refused";
            } catch (SecurityException e) {
                return "writeCharacteristic permission: " + e.getMessage();
            }
        }

        @Override
        public void onCharacteristicWrite(BluetoothGatt g, BluetoothGattCharacteristic c, int status) {
            onWritten(token, status == BluetoothGatt.GATT_SUCCESS ? null : "write status " + status);
        }

        @Override
        public void onCharacteristicChanged(BluetoothGatt g, BluetoothGattCharacteristic c, byte[] value) {
            if (notifyUuid.equals(c.getUuid())) deliver(value);
        }

        @SuppressWarnings("deprecation")
        @Override
        public void onCharacteristicChanged(BluetoothGatt g, BluetoothGattCharacteristic c) {
            if (Build.VERSION.SDK_INT < 33 && notifyUuid.equals(c.getUuid())) deliver(c.getValue());
        }

        /** Hands a notification to the session; a lost one would leave a gap in the stream, so it ends the link. */
        private void deliver(byte[] value) {
            if (onNotify(token, value)) return;
            Log.w(TAG, "lost a notification (session queue full or value unreadable); closing connection " + token);
            close();
        }
    }

    private static native void onScan(String address, String name, int rssi, int[] ids, byte[][] data);

    static native void onReady(long token, String error);

    static native void onWritten(long token, String error);

    static native boolean onNotify(long token, byte[] value);

    static native void onClosed(long token);
}
