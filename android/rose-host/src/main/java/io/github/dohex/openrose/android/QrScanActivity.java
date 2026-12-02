package io.github.dohex.openrose.android;

import android.Manifest;
import android.app.Activity;
import android.content.Context;
import android.content.pm.PackageManager;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ImageFormat;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.SurfaceTexture;
import android.hardware.camera2.CameraAccessException;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.media.Image;
import android.media.ImageReader;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.util.Log;
import android.util.Size;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.Surface;
import android.view.TextureView;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.nio.ByteBuffer;
import java.util.Arrays;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Full-screen Camera2 QR scanner for handoff pairing codes. Feeds the Y (luma) plane of each
 * preview frame directly to Rust ({@code rqrr}) with zero byte copies and finishes on the first
 * decoded QR code, handing the string (or null on cancel) back to {@link RoseHost#onScanResult}.
 */
public final class QrScanActivity extends Activity {
    private TextureView preview;
    private CameraDevice camera;
    private CameraCaptureSession session;
    private ImageReader reader;
    private HandlerThread bgThread;
    private Handler bgHandler;
    private Size previewSize;
    private Size readerSize;
    private int sensorOrientation = 90;

    private final AtomicBoolean delivered = new AtomicBoolean(false);
    private final AtomicBoolean decoding = new AtomicBoolean(false);

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        if (Build.VERSION.SDK_INT >= 30) getWindow().setDecorFitsSystemWindows(false);

        RoseHost host = RoseHost.get();
        Context strings = host != null ? host.localizedStrings() : this;
        float dp = getResources().getDisplayMetrics().density;

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(Color.BLACK);

        preview = new TextureView(this);
        root.addView(preview, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        ViewfinderView overlay = new ViewfinderView(this);
        root.addView(overlay, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        LinearLayout topBar = new LinearLayout(this);
        topBar.setOrientation(LinearLayout.HORIZONTAL);
        topBar.setGravity(Gravity.CENTER_VERTICAL);
        int padH = Math.round(16 * dp);
        int padV = Math.round(12 * dp);
        topBar.setPadding(padH, padV, padH, padV);

        TextView close = new TextView(this);
        close.setText(strings.getString(R.string.rose_scan_cancel));
        close.setTextColor(Color.WHITE);
        close.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
        close.setGravity(Gravity.CENTER);
        close.setMinWidth(Math.round(48 * dp));
        close.setMinHeight(Math.round(48 * dp));
        close.setPadding(Math.round(8 * dp), 0, Math.round(12 * dp), 0);
        close.setOnClickListener(v -> finish());
        topBar.addView(close);

        TextView title = new TextView(this);
        title.setText(strings.getString(R.string.rose_scan_title));
        title.setTextColor(Color.WHITE);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 17);
        title.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams titleLp = new LinearLayout.LayoutParams(
                0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        titleLp.setMarginEnd(Math.round(56 * dp));
        topBar.addView(title, titleLp);

        topBar.setOnApplyWindowInsetsListener((v, insets) -> {
            int top = Build.VERSION.SDK_INT >= 30
                    ? insets.getInsets(android.view.WindowInsets.Type.statusBars()).top
                    : insets.getSystemWindowInsetTop();
            v.setPadding(padH, top + padV, padH, padV);
            return insets;
        });
        root.addView(topBar, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP));

        TextView hint = new TextView(this);
        hint.setText(strings.getString(R.string.rose_scan_hint));
        hint.setTextColor(0xE6FFFFFF);
        hint.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14);
        hint.setGravity(Gravity.CENTER);
        FrameLayout.LayoutParams hintLp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM);
        hintLp.bottomMargin = Math.round(84 * dp);
        hintLp.leftMargin = Math.round(32 * dp);
        hintLp.rightMargin = Math.round(32 * dp);
        root.addView(hint, hintLp);

        setContentView(root);
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
            Log.w(RoseHost.TAG, "QrScanActivity started without CAMERA permission");
            finish();
            return;
        }
        startBackground();
        if (preview.isAvailable()) {
            openCamera(preview.getWidth(), preview.getHeight());
        } else {
            preview.setSurfaceTextureListener(surfaceListener);
        }
    }

    @Override
    protected void onPause() {
        closeCamera();
        stopBackground();
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        deliver(null);
        super.onDestroy();
    }

    private void deliver(String code) {
        if (!delivered.compareAndSet(false, true)) return;
        RoseHost host = RoseHost.get();
        if (host != null) host.onScanResult(code);
    }

    private void startBackground() {
        bgThread = new HandlerThread("RoseQrScan");
        bgThread.start();
        bgHandler = new Handler(bgThread.getLooper());
    }

    private void stopBackground() {
        if (bgThread == null) return;
        bgThread.quitSafely();
        try {
            bgThread.join(500);
        } catch (InterruptedException ignored) {
            Thread.currentThread().interrupt();
        }
        bgThread = null;
        bgHandler = null;
    }

    private final TextureView.SurfaceTextureListener surfaceListener =
            new TextureView.SurfaceTextureListener() {
                @Override
                public void onSurfaceTextureAvailable(SurfaceTexture surface, int width, int height) {
                    openCamera(width, height);
                }

                @Override
                public void onSurfaceTextureSizeChanged(SurfaceTexture surface, int width, int height) {
                    configureTransform(width, height);
                }

                @Override
                public boolean onSurfaceTextureDestroyed(SurfaceTexture surface) {
                    return true;
                }

                @Override
                public void onSurfaceTextureUpdated(SurfaceTexture surface) {}
            };

    private void openCamera(int viewWidth, int viewHeight) {
        CameraManager manager = getSystemService(CameraManager.class);
        if (manager == null) {
            finish();
            return;
        }
        try {
            String cameraId = pickCamera(manager);
            if (cameraId == null) {
                Log.w(RoseHost.TAG, "no camera available for QR scanning");
                finish();
                return;
            }
            CameraCharacteristics chars = manager.getCameraCharacteristics(cameraId);
            Integer orient = chars.get(CameraCharacteristics.SENSOR_ORIENTATION);
            if (orient != null) sensorOrientation = orient;
            StreamConfigurationMap map = chars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
            if (map == null) {
                finish();
                return;
            }
            readerSize = pickSize(map.getOutputSizes(ImageFormat.YUV_420_888), 1280, 720, 1440);
            previewSize = pickSize(map.getOutputSizes(SurfaceTexture.class), 1280, 720, 1920);
            configureTransform(viewWidth, viewHeight);

            reader = ImageReader.newInstance(
                    readerSize.getWidth(), readerSize.getHeight(), ImageFormat.YUV_420_888, 2);
            reader.setOnImageAvailableListener(this::onImageAvailable, bgHandler);

            manager.openCamera(cameraId, cameraCallback, bgHandler);
        } catch (CameraAccessException | SecurityException e) {
            Log.w(RoseHost.TAG, "failed to open camera", e);
            finish();
        }
    }

    private static String pickCamera(CameraManager manager) throws CameraAccessException {
        String fallback = null;
        for (String id : manager.getCameraIdList()) {
            if (fallback == null) fallback = id;
            Integer facing = manager.getCameraCharacteristics(id).get(CameraCharacteristics.LENS_FACING);
            if (facing != null && facing == CameraCharacteristics.LENS_FACING_BACK) return id;
        }
        return fallback;
    }

    /** Picks a crisp 720p-class resolution (capped at {@code maxLong}) for fast, reliable QR decoding. */
    private static Size pickSize(Size[] sizes, int targetW, int targetH, int maxLong) {
        if (sizes == null || sizes.length == 0) return new Size(targetW, targetH);
        Size best = sizes[0];
        long bestScore = Long.MAX_VALUE;
        for (Size s : sizes) {
            int longSide = Math.max(s.getWidth(), s.getHeight());
            int shortSide = Math.min(s.getWidth(), s.getHeight());
            if (longSide > maxLong || shortSide < 480) continue;
            long score = Math.abs((long) longSide - targetW) + Math.abs((long) shortSide - targetH);
            if (score < bestScore) {
                bestScore = score;
                best = s;
            }
        }
        return best;
    }

    private void configureTransform(int viewWidth, int viewHeight) {
        if (previewSize == null || viewWidth <= 0 || viewHeight <= 0) return;
        boolean swapped = sensorOrientation == 90 || sensorOrientation == 270;
        float bufW = swapped ? previewSize.getHeight() : previewSize.getWidth();
        float bufH = swapped ? previewSize.getWidth() : previewSize.getHeight();
        float viewRatio = (float) viewWidth / viewHeight;
        float bufRatio = bufW / bufH;
        float scaleX = 1f;
        float scaleY = 1f;
        if (bufRatio > viewRatio) {
            scaleX = bufRatio / viewRatio;
        } else {
            scaleY = viewRatio / bufRatio;
        }
        Matrix matrix = new Matrix();
        matrix.setScale(scaleX, scaleY, viewWidth / 2f, viewHeight / 2f);
        preview.setTransform(matrix);
    }

    private final CameraDevice.StateCallback cameraCallback = new CameraDevice.StateCallback() {
        @Override
        public void onOpened(CameraDevice device) {
            camera = device;
            startPreviewSession();
        }

        @Override
        public void onDisconnected(CameraDevice device) {
            device.close();
            camera = null;
            runOnUiThread(QrScanActivity.this::finish);
        }

        @Override
        public void onError(CameraDevice device, int error) {
            Log.w(RoseHost.TAG, "camera error " + error);
            device.close();
            camera = null;
            runOnUiThread(QrScanActivity.this::finish);
        }
    };

    @SuppressWarnings("deprecation")
    private void startPreviewSession() {
        if (camera == null || reader == null || previewSize == null) return;
        SurfaceTexture texture = preview.getSurfaceTexture();
        if (texture == null) return;
        texture.setDefaultBufferSize(previewSize.getWidth(), previewSize.getHeight());
        Surface previewSurface = new Surface(texture);
        Surface readerSurface = reader.getSurface();
        try {
            CaptureRequest.Builder req = camera.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW);
            req.addTarget(previewSurface);
            req.addTarget(readerSurface);
            req.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE);
            req.set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_ON);

            camera.createCaptureSession(
                    Arrays.asList(previewSurface, readerSurface),
                    new CameraCaptureSession.StateCallback() {
                        @Override
                        public void onConfigured(CameraCaptureSession s) {
                            if (camera == null) return;
                            session = s;
                            try {
                                session.setRepeatingRequest(req.build(), null, bgHandler);
                            } catch (CameraAccessException | IllegalStateException e) {
                                Log.w(RoseHost.TAG, "camera repeating request failed", e);
                            }
                        }

                        @Override
                        public void onConfigureFailed(CameraCaptureSession s) {
                            Log.w(RoseHost.TAG, "camera capture session configure failed");
                            runOnUiThread(QrScanActivity.this::finish);
                        }
                    },
                    bgHandler);
        } catch (CameraAccessException e) {
            Log.w(RoseHost.TAG, "failed to start preview session", e);
            runOnUiThread(this::finish);
        }
    }

    private void onImageAvailable(ImageReader imageReader) {
        try (Image image = imageReader.acquireLatestImage()) {
            if (image == null || delivered.get()) return;
            if (!decoding.compareAndSet(false, true)) return;
            try {
                Image.Plane yPlane = image.getPlanes()[0];
                ByteBuffer buf = yPlane.getBuffer();
                if (!buf.isDirect() || yPlane.getPixelStride() != 1) return;
                String decoded = nativeDecodeQr(buf, image.getWidth(), image.getHeight(), yPlane.getRowStride());
                if (decoded != null && !decoded.isEmpty()) {
                    deliver(decoded);
                    runOnUiThread(this::finish);
                }
            } finally {
                decoding.set(false);
            }
        } catch (RuntimeException e) {
            Log.w(RoseHost.TAG, "QR frame decode failed", e);
        }
    }

    private void closeCamera() {
        if (session != null) {
            try {
                session.close();
            } catch (RuntimeException ignored) {}
            session = null;
        }
        if (camera != null) {
            camera.close();
            camera = null;
        }
        if (reader != null) {
            reader.close();
            reader = null;
        }
    }

    /** Translucent scrim with a centered square cutout and corner guides. */
    private static final class ViewfinderView extends View {
        private final Paint scrim = new Paint();
        private final Paint corner = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path cutout = new Path();
        private final RectF box = new RectF();
        private final float dp;

        ViewfinderView(Context context) {
            super(context);
            dp = context.getResources().getDisplayMetrics().density;
            scrim.setColor(0x99000000);
            corner.setColor(Color.WHITE);
            corner.setStyle(Paint.Style.STROKE);
            corner.setStrokeWidth(3f * dp);
            corner.setStrokeCap(Paint.Cap.ROUND);
        }

        @Override
        protected void onDraw(Canvas canvas) {
            int w = getWidth();
            int h = getHeight();
            float side = Math.min(w, h) * 0.68f;
            float left = (w - side) / 2f;
            float top = (h - side) / 2f - 20f * dp;
            float radius = 16f * dp;
            box.set(left, top, left + side, top + side);

            canvas.save();
            cutout.reset();
            cutout.addRoundRect(box, radius, radius, Path.Direction.CW);
            if (Build.VERSION.SDK_INT >= 26) {
                canvas.clipOutPath(cutout);
            }
            canvas.drawRect(0, 0, w, h, scrim);
            canvas.restore();

            float arm = 24f * dp;
            // Top-left
            canvas.drawLine(box.left, box.top + arm, box.left, box.top + radius, corner);
            canvas.drawLine(box.left + radius, box.top, box.left + arm, box.top, corner);
            // Top-right
            canvas.drawLine(box.right - arm, box.top, box.right - radius, box.top, corner);
            canvas.drawLine(box.right, box.top + radius, box.right, box.top + arm, corner);
            // Bottom-left
            canvas.drawLine(box.left, box.bottom - arm, box.left, box.bottom - radius, corner);
            canvas.drawLine(box.left + radius, box.bottom, box.left + arm, box.bottom, corner);
            // Bottom-right
            canvas.drawLine(box.right - arm, box.bottom, box.right - radius, box.bottom, corner);
            canvas.drawLine(box.right, box.bottom - arm, box.right, box.bottom - radius, corner);
        }
    }

    private static native String nativeDecodeQr(ByteBuffer yPlane, int width, int height, int rowStride);
}
