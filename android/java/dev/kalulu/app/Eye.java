package dev.kalulu.app;

import android.annotation.SuppressLint;
import android.graphics.ImageFormat;
import android.hardware.camera2.CameraAccessException;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.media.Image;
import android.media.ImageReader;
import android.os.Handler;
import android.os.HandlerThread;
import android.util.Size;
import java.util.Collections;

/** La fotocamera: ogni immagine va a Rust, che la mostra e ci cerca il codice. Tutto succede nel suo thread. */
final class Eye {
    /** Quella che si sta usando; `null` se è chiusa. */
    private static Eye now;

    private final Main main;
    private final HandlerThread thread = new HandlerThread("kalulu-fotocamera");
    private final Handler hand;
    private CameraDevice device;
    private CameraCaptureSession session;
    private CaptureRequest.Builder request;
    private ImageReader reader;
    private int sensor;
    private boolean front;
    private boolean closed;

    private Eye(Main main) {
        this.main = main;
        thread.start();
        hand = new Handler(thread.getLooper());
    }

    static synchronized void open(Main main) {
        close();
        Eye eye = new Eye(main);
        now = eye;
        eye.hand.post(eye::begin);
    }

    static synchronized void torch(boolean on) {
        Eye eye = now;
        if (eye != null) {
            eye.hand.post(() -> eye.light(on));
        }
    }

    static synchronized void close() {
        Eye eye = now;
        now = null;
        if (eye != null) {
            eye.hand.post(eye::end);
            // Dopo un attimo: Android avvisa ancora che la fotocamera si è chiusa.
            eye.hand.postDelayed(eye.thread::quitSafely, 1000);
        }
    }

    @SuppressLint("MissingPermission")
    private void begin() {
        try {
            CameraManager all = main.getSystemService(CameraManager.class);
            String chosen = null;
            for (String id : all.getCameraIdList()) {
                Integer facing = all.getCameraCharacteristics(id).get(CameraCharacteristics.LENS_FACING);
                boolean back = facing != null && facing == CameraCharacteristics.LENS_FACING_BACK;
                // La prima che guarda fuori; se non ce n'è, quella che c'è.
                if (chosen == null || back) {
                    chosen = id;
                    front = facing != null && facing == CameraCharacteristics.LENS_FACING_FRONT;
                }
                if (back) {
                    break;
                }
            }
            if (chosen == null) {
                fail();
                return;
            }
            CameraCharacteristics about = all.getCameraCharacteristics(chosen);
            Integer turned = about.get(CameraCharacteristics.SENSOR_ORIENTATION);
            sensor = turned == null ? 0 : turned;
            Size size = size(about.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP).getOutputSizes(ImageFormat.YUV_420_888));
            reader = ImageReader.newInstance(size.getWidth(), size.getHeight(), ImageFormat.YUV_420_888, 3);
            reader.setOnImageAvailableListener(this::look, hand);
            boolean torch = Boolean.TRUE.equals(about.get(CameraCharacteristics.FLASH_INFO_AVAILABLE));
            int[] ways = about.get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES);
            all.openCamera(chosen, new CameraDevice.StateCallback() {
                @Override
                public void onOpened(CameraDevice opened) {
                    device = opened;
                    if (closed) {
                        opened.close();
                        return;
                    }
                    start(torch, ways);
                }

                @Override
                public void onDisconnected(CameraDevice lost) {
                    fail();
                }

                @Override
                public void onError(CameraDevice broken, int why) {
                    fail();
                }
            }, hand);
        } catch (CameraAccessException | RuntimeException e) {
            android.util.Log.e("Kalulu", "fotocamera", e);
            fail();
        }
    }

    /** La più vicina a 1280 per 720: basta per leggere e resta fluida. */
    private static Size size(Size[] all) {
        Size best = all[0];
        for (Size one : all) {
            if (far(one) < far(best)) {
                best = one;
            }
        }
        return best;
    }

    private static int far(Size one) {
        return Math.abs(one.getWidth() - 1280) + Math.abs(one.getHeight() - 720);
    }

    @SuppressWarnings("deprecation")
    private void start(boolean torch, int[] ways) {
        try {
            request = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW);
            request.addTarget(reader.getSurface());
            for (int way : ways == null ? new int[0] : ways) {
                if (way == CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE) {
                    request.set(CaptureRequest.CONTROL_AF_MODE, way);
                }
            }
            device.createCaptureSession(Collections.singletonList(reader.getSurface()), new CameraCaptureSession.StateCallback() {
                @Override
                public void onConfigured(CameraCaptureSession ready) {
                    if (closed) {
                        return;
                    }
                    session = ready;
                    if (repeat()) {
                        Bridge.say("eye", torch ? "torch" : "open");
                    } else {
                        fail();
                    }
                }

                @Override
                public void onConfigureFailed(CameraCaptureSession broken) {
                    fail();
                }
            }, hand);
        } catch (CameraAccessException | RuntimeException e) {
            android.util.Log.e("Kalulu", "fotocamera", e);
            fail();
        }
    }

    private boolean repeat() {
        try {
            session.setRepeatingRequest(request.build(), null, hand);
            return true;
        } catch (CameraAccessException | RuntimeException e) {
            return false;
        }
    }

    private void light(boolean on) {
        if (session != null && !closed) {
            request.set(CaptureRequest.FLASH_MODE, on ? CaptureRequest.FLASH_MODE_TORCH : CaptureRequest.FLASH_MODE_OFF);
            repeat();
        }
    }

    @SuppressWarnings("deprecation")
    private void look(ImageReader from) {
        if (closed) {
            return;
        }
        // Se Rust è rimasto indietro si salta alla più nuova.
        try (Image image = from.acquireLatestImage()) {
            if (image == null) {
                return;
            }
            Image.Plane[] all = image.getPlanes();
            int screen = main.getWindowManager().getDefaultDisplay().getRotation() * 90;
            int turn = front ? -1 - (sensor + screen) % 360 : (sensor - screen + 360) % 360;
            Bridge.frame(all[0].getBuffer(), all[1].getBuffer(), all[2].getBuffer(), image.getWidth(), image.getHeight(),
                    all[0].getRowStride(), all[1].getRowStride(), all[1].getPixelStride(), turn);
        } catch (IllegalStateException e) {
            // Chiusa proprio adesso.
        }
    }

    private void fail() {
        if (!closed) {
            Bridge.say("eye", "failed");
            end();
        }
    }

    private void end() {
        closed = true;
        if (device != null) {
            device.close();
        }
        if (reader != null) {
            reader.close();
        }
    }
}
