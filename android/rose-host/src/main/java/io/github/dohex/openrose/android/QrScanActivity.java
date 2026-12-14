package io.github.dohex.openrose.android;

import android.Manifest;
import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ArgbEvaluator;
import android.animation.ValueAnimator;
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
import android.view.HapticFeedbackConstants;
import android.view.Surface;
import android.view.TextureView;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.AccelerateDecelerateInterpolator;
import android.view.animation.OvershootInterpolator;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.nio.ByteBuffer;
import java.util.Arrays;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Full-screen Camera2 QR scanner for handoff pairing codes. Feeds the Y (luma) plane of each
 * preview frame directly to Rust ({@code rqrr}) with zero byte copies and finishes on the first
 * decoded QR code, handing the string (or null on cancel) back to {@link RoseHost#onScanResult}, then closes once the
 * viewfinder's guides have locked onto the code.
 */
public final class QrScanActivity extends Activity {
    private TextureView preview;
    private ViewfinderView overlay;
    private float previewScaleX = 1f;
    private float previewScaleY = 1f;
    private final int[] qrCorners = new int[8];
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

        overlay = new ViewfinderView(this);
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
        previewScaleX = scaleX;
        previewScaleY = scaleY;
        Matrix matrix = new Matrix();
        matrix.setScale(scaleX, scaleY, viewWidth / 2f, viewHeight / 2f);
        preview.setTransform(matrix);
    }

    /**
     * The bounding box, in preview view pixels, of the corners {@code nativeDecodeQr} found in a frame: the frame turned
     * upright by the sensor's orientation (the activity is portrait), stretched to the view, then cropped by the
     * preview's center-crop scale.
     */
    private RectF frameToView(int[] corners, int frameW, int frameH) {
        boolean swapped = sensorOrientation == 90 || sensorOrientation == 270;
        float uprightW = swapped ? frameH : frameW;
        float uprightH = swapped ? frameW : frameH;
        float vw = preview.getWidth();
        float vh = preview.getHeight();
        RectF out = new RectF();
        for (int i = 0; i < 4; i++) {
            float x = corners[2 * i];
            float y = corners[2 * i + 1];
            float ux;
            float uy;
            switch (sensorOrientation) {
                case 90:
                    ux = frameH - y;
                    uy = x;
                    break;
                case 180:
                    ux = frameW - x;
                    uy = frameH - y;
                    break;
                case 270:
                    ux = y;
                    uy = frameW - x;
                    break;
                default:
                    ux = x;
                    uy = y;
            }
            float px = vw / 2f + (ux / uprightW * vw - vw / 2f) * previewScaleX;
            float py = vh / 2f + (uy / uprightH * vh - vh / 2f) * previewScaleY;
            if (i == 0) out.set(px, py, px, py);
            else out.union(px, py);
        }
        return out;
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
                int frameW = image.getWidth();
                int frameH = image.getHeight();
                String decoded = nativeDecodeQr(buf, frameW, frameH, yPlane.getRowStride(), qrCorners);
                if (decoded != null && !decoded.isEmpty()) {
                    deliver(decoded);
                    int[] corners = qrCorners.clone();
                    runOnUiThread(() -> overlay.lock(frameToView(corners, frameW, frameH), this::finish));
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

    /**
     * Translucent scrim with a centered square cutout and corner guides. The cutout settles in with a spring and the
     * scrim fades in; while it waits the guides draw in and out together, their arms unchanged; {@link #lock} springs
     * them onto the decoded code in the system blue. With animations off (Developer options, Remove animations)
     * everything rests and only the lock's color and haptic remain.
     */
    private static final class ViewfinderView extends View {
        private static final int LOCKED_COLOR = 0xFF0A84FF;
        private static final int SCRIM_ALPHA = 0x99;

        private final Paint scrim = new Paint();
        private final Paint corner = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path cutout = new Path();
        private final Path guides = new Path();
        private final RectF box = new RectF();
        private final RectF frame = new RectF();
        private final RectF lockFrom = new RectF();
        private final RectF lockTo = new RectF();
        private final RectF arc = new RectF();
        private final ArgbEvaluator argb = new ArgbEvaluator();
        private final boolean animated = ValueAnimator.areAnimatorsEnabled();
        private final float dp;

        private float enter;
        private float breath;
        private float lock;
        private boolean locked;
        private ValueAnimator enterAnim;
        private ValueAnimator breathAnim;
        private ValueAnimator lockAnim;

        ViewfinderView(Context context) {
            super(context);
            dp = context.getResources().getDisplayMetrics().density;
            corner.setStyle(Paint.Style.STROKE);
            corner.setStrokeCap(Paint.Cap.ROUND);
        }

        @Override
        protected void onAttachedToWindow() {
            super.onAttachedToWindow();
            if (!animated) {
                enter = 1f;
                return;
            }
            enterAnim = ValueAnimator.ofFloat(0f, 1f);
            enterAnim.setDuration(520);
            enterAnim.setInterpolator(new OvershootInterpolator(1.2f));
            enterAnim.addUpdateListener(a -> {
                enter = (float) a.getAnimatedValue();
                invalidate();
            });
            enterAnim.start();
            breathAnim = ValueAnimator.ofFloat(0f, 1f);
            breathAnim.setStartDelay(520);
            breathAnim.setDuration(1600);
            breathAnim.setRepeatMode(ValueAnimator.REVERSE);
            breathAnim.setRepeatCount(ValueAnimator.INFINITE);
            breathAnim.setInterpolator(new AccelerateDecelerateInterpolator());
            breathAnim.addUpdateListener(a -> {
                breath = (float) a.getAnimatedValue();
                invalidate();
            });
            breathAnim.start();
        }

        @Override
        protected void onDetachedFromWindow() {
            for (ValueAnimator a : new ValueAnimator[] {enterAnim, breathAnim, lockAnim}) {
                if (a != null) a.cancel();
            }
            super.onDetachedFromWindow();
        }

        /** Springs the guides onto {@code target} (view pixels), turns them blue, then runs {@code done} after a beat. */
        void lock(RectF target, Runnable done) {
            if (locked) return;
            locked = true;
            if (breathAnim != null) breathAnim.cancel();
            if (enterAnim != null) enterAnim.end();
            performHapticFeedback(
                    Build.VERSION.SDK_INT >= 30 ? HapticFeedbackConstants.CONFIRM : HapticFeedbackConstants.VIRTUAL_KEY);
            lockFrom.set(frame);
            lockTo.set(target);
            float pad = 10f * dp;
            lockTo.inset(-pad, -pad);
            if (!animated) {
                lock = 1f;
                invalidate();
                postDelayed(done, 300);
                return;
            }
            lockAnim = ValueAnimator.ofFloat(0f, 1f);
            lockAnim.setDuration(380);
            lockAnim.setInterpolator(new OvershootInterpolator(1.6f));
            lockAnim.addUpdateListener(a -> {
                lock = (float) a.getAnimatedValue();
                invalidate();
            });
            lockAnim.addListener(new AnimatorListenerAdapter() {
                @Override
                public void onAnimationEnd(Animator animation) {
                    postDelayed(done, 260);
                }
            });
            lockAnim.start();
        }

        @Override
        protected void onDraw(Canvas canvas) {
            int w = getWidth();
            int h = getHeight();
            float side = Math.min(w, h) * 0.68f;
            float left = (w - side) / 2f;
            float top = (h - side) / 2f - 20f * dp;
            box.set(left, top, left + side, top + side);
            float shown = Math.min(Math.max(enter, 0f), 1f);
            float grow = 1.12f - 0.12f * enter;
            float halfW = box.width() * grow / 2f;
            float halfH = box.height() * grow / 2f;
            box.set(box.centerX() - halfW, box.centerY() - halfH, box.centerX() + halfW, box.centerY() + halfH);
            float boxRadius = 16f * dp;

            canvas.save();
            cutout.reset();
            cutout.addRoundRect(box, boxRadius, boxRadius, Path.Direction.CW);
            canvas.clipOutPath(cutout);
            scrim.setColor(Color.argb(Math.round(SCRIM_ALPHA * shown), 0, 0, 0));
            canvas.drawRect(0, 0, w, h, scrim);
            canvas.restore();

            float arm;
            if (locked) {
                frame.set(
                        lockFrom.left + (lockTo.left - lockFrom.left) * lock,
                        lockFrom.top + (lockTo.top - lockFrom.top) * lock,
                        lockFrom.right + (lockTo.right - lockFrom.right) * lock,
                        lockFrom.bottom + (lockTo.bottom - lockFrom.bottom) * lock);
                arm = 32f * dp - 8f * dp * Math.min(lock, 1f);
            } else {
                frame.set(box);
                float breathe = 4f * dp * breath;
                frame.inset(breathe, breathe);
                arm = 32f * dp;
            }
            float shortSide = Math.min(frame.width(), frame.height());
            float radius = Math.min(boxRadius, shortSide * 0.12f);
            arm = Math.max(radius, Math.min(arm, shortSide * 0.35f));
            float tone = Math.min(Math.max(lock, 0f), 1f);
            int color = (int) argb.evaluate(tone, Color.WHITE, LOCKED_COLOR);
            corner.setColor(color);
            corner.setAlpha(Math.round(Color.alpha(color) * shown));
            corner.setStrokeWidth((3f + tone) * dp);
            float d = radius * 2f;
            RectF f = frame;
            guides.reset();
            guides.moveTo(f.left, f.top + arm);
            arc.set(f.left, f.top, f.left + d, f.top + d);
            guides.arcTo(arc, 180f, 90f, false);
            guides.lineTo(f.left + arm, f.top);
            guides.moveTo(f.right - arm, f.top);
            arc.set(f.right - d, f.top, f.right, f.top + d);
            guides.arcTo(arc, 270f, 90f, false);
            guides.lineTo(f.right, f.top + arm);
            guides.moveTo(f.right, f.bottom - arm);
            arc.set(f.right - d, f.bottom - d, f.right, f.bottom);
            guides.arcTo(arc, 0f, 90f, false);
            guides.lineTo(f.right - arm, f.bottom);
            guides.moveTo(f.left + arm, f.bottom);
            arc.set(f.left, f.bottom - d, f.left + d, f.bottom);
            guides.arcTo(arc, 90f, 90f, false);
            guides.lineTo(f.left, f.bottom - arm);
            canvas.drawPath(guides, corner);
        }
    }

    private static native String nativeDecodeQr(
            ByteBuffer yPlane, int width, int height, int rowStride, int[] corners);
}
