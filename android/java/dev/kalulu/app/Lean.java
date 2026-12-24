package dev.kalulu.app;

import android.content.Context;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.view.Surface;
import java.util.Locale;

/**
 * Quanto è inclinato il telefono rispetto a come lo si tiene: la posizione di riposo segue piano la mano, così
 * la copertina torna sempre dritta. Si ascolta solo mentre serve.
 */
final class Lean implements SensorEventListener {
    /** Gradi al massimo, e quanto in fretta la mano ferma diventa il nuovo riposo. */
    private static final float MOST = 16f;
    private static final float DRIFT = 0.012f;
    private final Main app;
    private final SensorManager sensors;
    private final Sensor sensor;
    private final float[] turn = new float[9];
    private boolean on;
    private boolean fresh;
    private float restX, restY, x, y, saidX, saidY;

    Lean(Main app) {
        this.app = app;
        sensors = (SensorManager) app.getSystemService(Context.SENSOR_SERVICE);
        Sensor best = sensors.getDefaultSensor(Sensor.TYPE_GAME_ROTATION_VECTOR);
        best = best != null ? best : sensors.getDefaultSensor(Sensor.TYPE_GRAVITY);
        sensor = best != null ? best : sensors.getDefaultSensor(Sensor.TYPE_ACCELEROMETER);
    }

    void listen(boolean want) {
        if (want == on || sensor == null) {
            return;
        }
        on = want;
        if (want) {
            fresh = true;
            x = y = saidX = saidY = 0;
            sensors.registerListener(this, sensor, SensorManager.SENSOR_DELAY_GAME);
        } else {
            sensors.unregisterListener(this);
        }
    }

    @Override
    public void onSensorChanged(SensorEvent event) {
        float across;
        float along;
        if (event.sensor.getType() == Sensor.TYPE_GAME_ROTATION_VECTOR) {
            SensorManager.getRotationMatrixFromVector(turn, event.values);
            across = turn[6];
            along = turn[7];
        } else {
            across = event.values[0] / SensorManager.GRAVITY_EARTH;
            along = event.values[1] / SensorManager.GRAVITY_EARTH;
        }
        // Col telefono girato destra e su cambiano posto.
        float right = across;
        float up = along;
        switch (app.getWindowManager().getDefaultDisplay().getRotation()) {
            case Surface.ROTATION_90:
                right = -along;
                up = across;
                break;
            case Surface.ROTATION_180:
                right = -across;
                up = -along;
                break;
            case Surface.ROTATION_270:
                right = along;
                up = -across;
                break;
            default:
        }
        if (fresh) {
            fresh = false;
            restX = up;
            restY = right;
        }
        restX += (up - restX) * DRIFT;
        restY += (right - restY) * DRIFT;
        x += (soft(up - restX) - x) * 0.3f;
        y += (soft(restY - right) - y) * 0.3f;
        // Le vibrazioni della mano non fanno ridisegnare niente.
        if (Math.abs(x - saidX) + Math.abs(y - saidY) > 0.12f) {
            saidX = x;
            saidY = y;
            Bridge.say("tilt", String.format(Locale.ROOT, "%.2f %.2f", x, y));
        }
    }

    /** Subito sensibile, poi sempre meno. */
    private static float soft(float by) {
        return MOST * (float) Math.tanh(by * 2.4f);
    }

    @Override
    public void onAccuracyChanged(Sensor sensor, int accuracy) {}
}
