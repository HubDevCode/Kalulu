package dev.kalulu.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageInfo;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import java.io.File;
import java.io.FileInputStream;
import java.io.InputStream;
import java.io.OutputStream;
import org.json.JSONObject;

/** Installa la versione nuova di Kalulu, già scaricata e verificata da Rust. L'esito torna con `install`. */
public final class Install extends BroadcastReceiver {
    private static final String CHANNEL = "aggiornamenti";
    private static final int NOTICE = 7;

    /** Dà ad Android il pacchetto. Copia tutto il file: mai dal thread della grafica. */
    static void begin(Context context, JSONObject job) {
        boolean alone = job.optBoolean("alone");
        try {
            String wrong = check(context, new File(job.getString("file")), alone);
            if (wrong != null) {
                tell(wrong, alone);
                return;
            }
            commit(context, job, alone);
        } catch (Exception e) {
            android.util.Log.e("Kalulu", "install", e);
            String why = String.valueOf(e.getMessage()).toLowerCase(java.util.Locale.ROOT);
            tell(why.contains("space") || why.contains("enospc") ? "storage" : e instanceof SecurityException ? "blocked" : "failed", alone);
        }
    }

    /** `null` se va bene, altrimenti che cosa non va. */
    private static String check(Context context, File file, boolean alone) {
        PackageManager all = context.getPackageManager();
        PackageInfo found = all.getPackageArchiveInfo(file.getPath(), 0);
        if (found == null) {
            return "invalid";
        }
        if (!context.getPackageName().equals(found.packageName)) {
            return "conflict";
        }
        if (!all.canRequestPackageInstalls()) {
            if (!alone) {
                allow(context);
            }
            return "permission";
        }
        // Prima di Android 12 chiede sempre conferma: da solo non si può.
        return alone && Build.VERSION.SDK_INT < 31 ? "blocked" : null;
    }

    static void allow(Context context) {
        if (!context.getPackageManager().canRequestPackageInstalls()) {
            context.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + context.getPackageName())).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        }
    }

    private static void commit(Context context, JSONObject job, boolean alone) throws Exception {
        File file = new File(job.getString("file"));
        PackageInstaller installer = context.getPackageManager().getPackageInstaller();
        for (PackageInstaller.SessionInfo old : installer.getMySessions()) {
            installer.abandonSession(old.getSessionId());
        }
        PackageInstaller.SessionParams how = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        how.setAppPackageName(context.getPackageName());
        how.setSize(file.length());
        if (Build.VERSION.SDK_INT >= 31) {
            how.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
        }
        int id = installer.createSession(how);
        try (PackageInstaller.Session session = installer.openSession(id)) {
            try (InputStream from = new FileInputStream(file); OutputStream to = session.openWrite("kalulu.apk", 0, file.length())) {
                byte[] some = new byte[1 << 16];
                for (int n; (n = from.read(some)) > 0; ) {
                    to.write(some, 0, n);
                }
                session.fsync(to);
            } catch (Exception e) {
                session.abandon();
                throw e;
            }
            Intent back = new Intent(context, Install.class)
                    .putExtra("alone", alone)
                    .putExtra("ready", job.optString("ready"))
                    .putExtra("tap", job.optString("tap"))
                    .putExtra("channel", job.optString("channel"));
            // Android chiude Kalulu e non lo riapre: ci pensa Updated, con questi testi.
            context.getSharedPreferences("aggiornamento", Context.MODE_PRIVATE).edit()
                    .putBoolean("riapri", !alone)
                    .putString("title", job.optString("done"))
                    .putString("text", job.optString("open"))
                    .putString("channel", job.optString("channel"))
                    .commit();
            // Android ci scrive dentro l'esito.
            int flags = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
            session.commit(PendingIntent.getBroadcast(context, id, back, flags).getIntentSender());
        }
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onReceive(Context context, Intent news) {
        boolean alone = news.getBooleanExtra("alone", false);
        int status = news.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            Intent ask = news.getParcelableExtra(Intent.EXTRA_INTENT);
            if (ask == null) {
                tell("failed", alone);
                return;
            }
            ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            Main app = Bridge.main;
            if (app != null && app.hasWindowFocus()) {
                app.startActivity(ask);
            } else {
                // Da dietro non si può aprire niente: si lascia un avviso.
                PendingIntent tap = PendingIntent.getActivity(context, 1, ask, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
                notice(context, news.getStringExtra("channel"), news.getStringExtra("ready"), news.getStringExtra("tap"), tap);
            }
            return;
        }
        switch (status) {
            case PackageInstaller.STATUS_SUCCESS:
                return;
            case PackageInstaller.STATUS_FAILURE_ABORTED:
                tell("canceled", alone);
                return;
            case PackageInstaller.STATUS_FAILURE_BLOCKED:
                tell("blocked", alone);
                return;
            case PackageInstaller.STATUS_FAILURE_CONFLICT:
                tell("conflict", alone);
                return;
            case PackageInstaller.STATUS_FAILURE_INCOMPATIBLE:
                tell("incompatible", alone);
                return;
            case PackageInstaller.STATUS_FAILURE_INVALID:
                tell("invalid", alone);
                return;
            case PackageInstaller.STATUS_FAILURE_STORAGE:
                tell("storage", alone);
                return;
            default:
                tell("failed", alone);
        }
    }

    private static void tell(String what, boolean alone) {
        Bridge.say("install", what + (alone ? ":alone" : ":"));
    }

    /** C'è una versione nuova: toccandolo si apre la pagina degli aggiornamenti. */
    static void announce(Context context, JSONObject say) {
        Intent open = new Intent(context, Main.class).setAction(Main.UPDATES).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        PendingIntent tap = PendingIntent.getActivity(context, 2, open, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        notice(context, say.optString("channel"), say.optString("title"), say.optString("text"), tap);
    }

    /** Kalulu è appena stato aggiornato: lo si riapre se Android lo permette, altrimenti basta toccare l'avviso. */
    static void done(Context context) {
        SharedPreferences left = context.getSharedPreferences("aggiornamento", Context.MODE_PRIVATE);
        if (!left.getBoolean("riapri", false)) {
            return;
        }
        left.edit().remove("riapri").commit();
        Intent open = new Intent(context, Main.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        PendingIntent tap = PendingIntent.getActivity(context, 3, open, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        notice(context, left.getString("channel", "Kalulu"), left.getString("title", "Kalulu"), left.getString("text", ""), tap);
        try {
            context.startActivity(open);
        } catch (RuntimeException e) {
            android.util.Log.w("Kalulu", "riapertura", e);
        }
    }

    /** L'avviso non serve più: Kalulu è aperto. */
    static void seen(Context context) {
        context.getSystemService(NotificationManager.class).cancel(NOTICE);
    }

    private static void notice(Context context, String channel, String title, String text, PendingIntent tap) {
        NotificationManager all = context.getSystemService(NotificationManager.class);
        all.createNotificationChannel(new NotificationChannel(CHANNEL, channel, NotificationManager.IMPORTANCE_DEFAULT));
        all.notify(NOTICE, new Notification.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.note)
                .setContentTitle(title)
                .setContentText(text)
                .setContentIntent(tap)
                .setAutoCancel(true)
                .build());
    }
}
