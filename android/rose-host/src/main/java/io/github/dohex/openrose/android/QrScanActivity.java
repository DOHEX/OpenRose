package io.github.dohex.openrose.android;

import android.Manifest;
import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ArgbEvaluator;
import android.animation.ValueAnimator;
import android.app.Activity;
import android.content.Context;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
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
import android.hardware.display.DisplayManager;
import android.media.Image;
import android.media.ImageReader;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.util.Log;
import android.util.Size;
import android.util.TypedValue;
import android.view.Display;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.OrientationEventListener;
import android.view.Surface;
import android.view.TextureView;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.AccelerateDecelerateInterpolator;
import android.view.animation.DecelerateInterpolator;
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
    private FrameLayout root;
    private FrameLayout chrome;
    private View topBar;
    private View hint;
    private OrientationEventListener orientationListener;
    /** The system bars' insets on the window's top, right, bottom and left edges. */
    private final int[] windowInsets = new int[4];
    private boolean turnsChrome;
    private int deviceRotation;
    private int chromeRotation;
    private final Matrix previewTransform = new Matrix();
    private final int[] qrCorners = new int[8];
    private CameraDevice camera;
    private CameraCaptureSession session;
    private ImageReader reader;
    private HandlerThread bgThread;
    private Handler bgHandler;
    private Size previewSize;
    private Size readerSize;
    private int sensorOrientation = 90;
    private boolean frontFacing;

    private final AtomicBoolean delivered = new AtomicBoolean(false);
    private final AtomicBoolean decoding = new AtomicBoolean(false);

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        if (Build.VERSION.SDK_INT >= 30) getWindow().setDecorFitsSystemWindows(false);

        RoseHost host = RoseHost.get();
        Context strings = host != null ? host.localizedStrings() : this;
        float dp = getResources().getDisplayMetrics().density;

        root = new FrameLayout(this);
        root.setBackgroundColor(Color.BLACK);

        preview = new TextureView(this);
        root.addView(preview, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        overlay = new ViewfinderView(this);
        root.addView(overlay, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        chrome = new FrameLayout(this);
        root.addView(chrome, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT, Gravity.CENTER));

        LinearLayout bar = new LinearLayout(this);
        topBar = bar;
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        int padH = Math.round(16 * dp);
        int padV = Math.round(12 * dp);
        bar.setPadding(padH, padV, padH, padV);

        TextView close = new TextView(this);
        close.setText(strings.getString(R.string.rose_scan_cancel));
        close.setTextColor(Color.WHITE);
        close.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
        close.setGravity(Gravity.CENTER);
        close.setMinWidth(Math.round(48 * dp));
        close.setMinHeight(Math.round(48 * dp));
        close.setPadding(Math.round(8 * dp), 0, Math.round(12 * dp), 0);
        close.setOnClickListener(v -> finish());
        bar.addView(close);

        TextView title = new TextView(this);
        title.setText(strings.getString(R.string.rose_scan_title));
        title.setTextColor(Color.WHITE);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 17);
        title.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams titleLp = new LinearLayout.LayoutParams(
                0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        titleLp.setMarginEnd(Math.round(56 * dp));
        bar.addView(title, titleLp);
        chrome.addView(bar, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP));

        TextView hintText = new TextView(this);
        hint = hintText;
        hintText.setText(strings.getString(R.string.rose_scan_hint));
        hintText.setTextColor(0xE6FFFFFF);
        hintText.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14);
        hintText.setGravity(Gravity.CENTER);
        FrameLayout.LayoutParams hintLp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM);
        hintLp.bottomMargin = Math.round(40 * dp);
        hintLp.leftMargin = Math.round(32 * dp);
        hintLp.rightMargin = Math.round(32 * dp);
        chrome.addView(hintText, hintLp);

        root.setOnApplyWindowInsetsListener((v, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets bars = insets.getInsets(android.view.WindowInsets.Type.systemBars());
                windowInsets[0] = bars.top;
                windowInsets[1] = bars.right;
                windowInsets[2] = bars.bottom;
                windowInsets[3] = bars.left;
            } else {
                windowInsets[0] = insets.getSystemWindowInsetTop();
                windowInsets[1] = insets.getSystemWindowInsetRight();
                windowInsets[2] = insets.getSystemWindowInsetBottom();
                windowInsets[3] = insets.getSystemWindowInsetLeft();
            }
            layoutChrome();
            return insets;
        });
        root.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> layoutChrome());
        chrome.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> updateClearance());

        orientationListener = new OrientationEventListener(this) {
            @Override
            public void onOrientationChanged(int angle) {
                onDeviceTurned(angle);
            }
        };

        setContentView(root);
        applyOrientationPolicy();
    }

    /** After the system turns the window, the chrome fades in at its new place. */
    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        applyOrientationPolicy();
        if (!ValueAnimator.areAnimatorsEnabled()) return;
        chrome.setAlpha(0f);
        chrome.animate().alpha(1f).setDuration(220).start();
    }

    /**
     * Like the system camera: on a phone the window stays upright so the preview never moves, and the chrome turns with
     * the device. Large screens (Android 16 and later ignore an app's orientation there) let the window turn instead.
     */
    private void applyOrientationPolicy() {
        turnsChrome = getResources().getConfiguration().smallestScreenWidthDp < 600;
        setRequestedOrientation(turnsChrome
                ? ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
                : ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
        turnChrome(false);
    }

    /** Snaps the device's angle to a quarter turn, 15° past the halfway mark so a held tilt does not flicker. */
    private void onDeviceTurned(int angle) {
        if (angle == OrientationEventListener.ORIENTATION_UNKNOWN) return;
        int off = Math.abs(angle - deviceRotation) % 360;
        if (Math.min(off, 360 - off) < 60) return;
        deviceRotation = (angle + 45) / 90 % 4 * 90;
        turnChrome(true);
    }

    /** Turns the chrome upright for the user, fading it out and back in at its new place. */
    private void turnChrome(boolean animate) {
        int target = turnsChrome ? Math.floorMod(-deviceRotation - displayRotationDegrees(), 360) : 0;
        if (target == chromeRotation) return;
        chromeRotation = target;
        if (!animate || !ValueAnimator.areAnimatorsEnabled()) {
            layoutChrome();
            return;
        }
        chrome.animate().cancel();
        chrome.animate().alpha(0f).setDuration(120).withEndAction(() -> {
            layoutChrome();
            chrome.animate().alpha(1f).setDuration(200).start();
        }).start();
    }

    /**
     * Sizes and turns the chrome so its top faces the user's up, padded by the system bars on the window edges each of
     * its edges lies against.
     */
    private void layoutChrome() {
        int w = root.getWidth();
        int h = root.getHeight();
        if (w == 0 || h == 0) return;
        boolean sideways = chromeRotation % 180 != 0;
        int width = sideways ? h : w;
        int height = sideways ? w : h;
        FrameLayout.LayoutParams lp = (FrameLayout.LayoutParams) chrome.getLayoutParams();
        if (lp.width != width || lp.height != height) {
            lp.width = width;
            lp.height = height;
            chrome.setLayoutParams(lp);
        }
        chrome.setRotation(chromeRotation);
        int k = chromeRotation / 90;
        chrome.setPadding(
                windowInsets[(k + 3) % 4], windowInsets[k], windowInsets[(k + 1) % 4], windowInsets[(k + 2) % 4]);
        updateClearance();
    }

    /**
     * Hands the viewfinder the window area the title bar and the hint leave free. When the chrome turns with the device,
     * that area clears the chrome against every window edge, so the viewfinder stays put as the chrome turns.
     */
    private void updateClearance() {
        if (chrome.getHeight() == 0) return;
        RectF free;
        if (turnsChrome) {
            float band = Math.max(
                    topBar.getBottom() - chrome.getPaddingTop(),
                    chrome.getHeight() - chrome.getPaddingBottom() - hint.getTop());
            free = new RectF(
                    windowInsets[3] + band,
                    windowInsets[0] + band,
                    root.getWidth() - windowInsets[1] - band,
                    root.getHeight() - windowInsets[2] - band);
        } else {
            float[] corners = {0, topBar.getBottom(), chrome.getWidth(), hint.getTop()};
            chrome.getMatrix().mapPoints(corners);
            free = new RectF(
                    Math.min(corners[0], corners[2]), Math.min(corners[1], corners[3]),
                    Math.max(corners[0], corners[2]), Math.max(corners[1], corners[3]));
            free.offset(chrome.getLeft(), chrome.getTop());
        }
        overlay.setFreeArea(free);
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
        getSystemService(DisplayManager.class).registerDisplayListener(displayListener, null);
        if (orientationListener.canDetectOrientation()) orientationListener.enable();
        if (preview.isAvailable()) {
            openCamera(preview.getWidth(), preview.getHeight());
        } else {
            preview.setSurfaceTextureListener(surfaceListener);
        }
    }

    @Override
    protected void onPause() {
        getSystemService(DisplayManager.class).unregisterDisplayListener(displayListener);
        orientationListener.disable();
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

    private final DisplayManager.DisplayListener displayListener = new DisplayManager.DisplayListener() {
        @Override
        public void onDisplayAdded(int displayId) {}

        @Override
        public void onDisplayRemoved(int displayId) {}

        @Override
        public void onDisplayChanged(int displayId) {
            configureTransform(preview.getWidth(), preview.getHeight());
        }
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
            Integer facing = chars.get(CameraCharacteristics.LENS_FACING);
            frontFacing = facing != null && facing == CameraCharacteristics.LENS_FACING_FRONT;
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

    /** How far the display is turned from the device's natural orientation, in degrees. */
    @SuppressWarnings("deprecation")
    private int displayRotationDegrees() {
        Display display = Build.VERSION.SDK_INT >= 30 ? getDisplay() : getWindowManager().getDefaultDisplay();
        switch (display.getRotation()) {
            case Surface.ROTATION_90:
                return 90;
            case Surface.ROTATION_180:
                return 180;
            case Surface.ROTATION_270:
                return 270;
            default:
                return 0;
        }
    }

    /**
     * Center-crops the preview to the view, upright on the screen as it is turned now. The camera hands the
     * {@link TextureView} its frames upright for the device's natural orientation, stretched to the view; this undoes the
     * stretch, scales the frame to cover the view, and turns it back by the display's rotation.
     */
    private void configureTransform(int viewWidth, int viewHeight) {
        if (previewSize == null || viewWidth <= 0 || viewHeight <= 0) return;
        boolean sensorSideways = sensorOrientation % 180 != 0;
        float naturalW = sensorSideways ? previewSize.getHeight() : previewSize.getWidth();
        float naturalH = sensorSideways ? previewSize.getWidth() : previewSize.getHeight();
        int display = displayRotationDegrees();
        boolean displaySideways = display % 180 != 0;
        float shownW = displaySideways ? naturalH : naturalW;
        float shownH = displaySideways ? naturalW : naturalH;
        float scale = Math.max(viewWidth / shownW, viewHeight / shownH);
        float cx = viewWidth / 2f;
        float cy = viewHeight / 2f;
        previewTransform.setScale(naturalW * scale / viewWidth, naturalH * scale / viewHeight, cx, cy);
        previewTransform.postRotate(-display, cx, cy);
        preview.setTransform(previewTransform);
    }

    /**
     * The bounding box, in preview view pixels, of the corners {@code nativeDecodeQr} found in a frame: the frame turned
     * upright for the device's natural orientation by the sensor's orientation (and mirrored for a front camera, as its
     * preview is), stretched to the view, then moved by the preview's transform.
     */
    private RectF frameToView(int[] corners, int frameW, int frameH) {
        boolean sensorSideways = sensorOrientation % 180 != 0;
        float naturalW = sensorSideways ? frameH : frameW;
        float naturalH = sensorSideways ? frameW : frameH;
        float vw = preview.getWidth();
        float vh = preview.getHeight();
        float[] points = new float[8];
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
            if (frontFacing) ux = naturalW - ux;
            points[2 * i] = ux / naturalW * vw;
            points[2 * i + 1] = uy / naturalH * vh;
        }
        previewTransform.mapPoints(points);
        RectF out = new RectF(points[0], points[1], points[0], points[1]);
        for (int i = 1; i < 4; i++) out.union(points[2 * i], points[2 * i + 1]);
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
        private final RectF freeArea = new RectF();
        private final RectF freeFrom = new RectF();
        private final RectF freeShown = new RectF();
        private float freeMove = 1f;
        private ValueAnimator freeAnim;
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
            for (ValueAnimator a : new ValueAnimator[] {enterAnim, breathAnim, lockAnim, freeAnim}) {
                if (a != null) a.cancel();
            }
            super.onDetachedFromWindow();
        }

        /**
         * Fits the cutout inside {@code area} (view pixels), the part the title and hint leave free; once shown, the
         * cutout glides to its new place.
         */
        void setFreeArea(RectF area) {
            if (area.equals(freeArea)) return;
            boolean glide = animated && !freeArea.isEmpty() && isLaidOut();
            shownFreeArea(freeShown);
            freeFrom.set(freeShown);
            freeArea.set(area);
            if (freeAnim != null) freeAnim.cancel();
            freeMove = glide ? 0f : 1f;
            if (!glide) {
                invalidate();
                return;
            }
            freeAnim = ValueAnimator.ofFloat(0f, 1f);
            freeAnim.setDuration(260);
            freeAnim.setInterpolator(new DecelerateInterpolator());
            freeAnim.addUpdateListener(a -> {
                freeMove = (float) a.getAnimatedValue();
                invalidate();
            });
            freeAnim.start();
        }

        private void shownFreeArea(RectF out) {
            out.set(
                    freeFrom.left + (freeArea.left - freeFrom.left) * freeMove,
                    freeFrom.top + (freeArea.top - freeFrom.top) * freeMove,
                    freeFrom.right + (freeArea.right - freeFrom.right) * freeMove,
                    freeFrom.bottom + (freeArea.bottom - freeFrom.bottom) * freeMove);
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
            shownFreeArea(freeShown);
            if (freeShown.isEmpty()) freeShown.set(0, 0, w, h);
            float room = Math.min(freeShown.width(), freeShown.height()) - 32f * dp;
            float side = Math.min(Math.min(w, h) * 0.68f, room);
            float cx = freeShown.centerX();
            float cy = freeShown.centerY();
            box.set(cx - side / 2f, cy - side / 2f, cx + side / 2f, cy + side / 2f);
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
