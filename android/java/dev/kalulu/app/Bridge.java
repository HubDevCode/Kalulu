package dev.kalulu.app;

import android.content.Context;
import android.os.Build;
import android.webkit.WebSettings;
import java.util.ArrayList;
import java.util.List;
import org.json.JSONObject;

/** Il ponte con Rust: da lì si chiede con `ask`, da qui si racconta con `say`. Vedi `crates/kalulu-phone`. */
final class Bridge {
    /** L'app aperta; `null` se Android l'ha chiusa. */
    static volatile Main main;
    /** Kalulu senza finestra: c'è sempre. */
    static volatile Context home;
    private static boolean ready;
    private static final List<String[]> waiting = new ArrayList<>();

    private Bridge() {}

    static native void tell(String what, String text);

    /** Un'immagine della fotocamera. Con quella davanti `turn` è negativo: -1 meno i gradi. */
    static native void frame(java.nio.ByteBuffer y, java.nio.ByteBuffer u, java.nio.ByteBuffer v, int width, int height, int row, int chromaRow, int chromaStep, int turn);

    /** Prima che Rust sia pronto le notizie si tengono da parte. */
    static void say(String what, String text) {
        synchronized (waiting) {
            if (!ready) {
                waiting.add(new String[] {what, text});
                return;
            }
        }
        tell(what, text == null ? "" : text);
    }

    /** Quello che chiede Rust, da un thread qualunque. */
    static String ask(String what, String text) {
        Main app = main;
        if (what.equals("ready")) {
            open();
            return "";
        }
        try {
            return app != null ? app.answer(what, text) : home != null ? answer(home, what, text) : "";
        } catch (Exception e) {
            android.util.Log.e("Kalulu", what, e);
            return "";
        }
    }

    private static android.net.wifi.WifiManager.MulticastLock ears;
    private static volatile boolean looked;
    private static volatile boolean playing;

    static void playing(Context context, boolean now) {
        if (playing != now) {
            playing = now;
            listen(context);
        }
    }

    /** Android butta via gli annunci degli altri dispositivi in rete se non li si chiede: si ascoltano finché
     *  si guarda Kalulu o suona, sempre costerebbe batteria. */
    private static synchronized void listen(Context context) {
        if (ears == null) {
            ears = context.getApplicationContext().getSystemService(android.net.wifi.WifiManager.class).createMulticastLock("kalulu:dispositivi");
            ears.setReferenceCounted(false);
        }
        if (looked || playing) {
            ears.acquire();
        } else if (ears.isHeld()) {
            ears.release();
        }
    }

    /** Ciò che si può chiedere anche a finestra chiusa. */
    static String answer(Context context, String what, String text) throws Exception {
        switch (what) {
            case "language":
                return java.util.Locale.getDefault().toLanguageTag();
            case "listen":
                looked = text.equals("on");
                listen(context);
                return "ok";
            case "model":
                return Build.MODEL;
            case "agent":
                return WebSettings.getDefaultUserAgent(context);
            case "now":
                Playing.show(context, new JSONObject(text));
                return "ok";
            case "can-install":
                return context.getPackageManager().canRequestPackageInstalls() ? "1" : "";
            case "tree-list":
                return Folder.list(context, text);
            case "tree-put": {
                JSONObject job = new JSONObject(text);
                return Folder.put(context, job.getString("tree"), job.getString("from"), job.getString("name"));
            }
            case "tree-remove": {
                JSONObject job = new JSONObject(text);
                return Folder.remove(context, job.getString("tree"), job.getString("name"));
            }
            case "tree-bring":
                return Folder.bring(context, text);
            case "tree-forget":
                return Folder.forget(context, text);
            case "choices":
                Playing.choose(new JSONObject(text));
                return "ok";
            default:
                return "";
        }
    }

    /** Rust ascolta: riceve ciò che è successo intanto. */
    static void open() {
        List<String[]> all;
        synchronized (waiting) {
            ready = true;
            all = new ArrayList<>(waiting);
            waiting.clear();
        }
        for (String[] one : all) {
            tell(one[0], one[1]);
        }
    }
}
