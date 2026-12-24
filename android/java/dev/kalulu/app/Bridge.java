package dev.kalulu.app;

import java.util.ArrayList;
import java.util.List;

/** Il ponte con Rust: da lì si chiede con `ask`, da qui si racconta con `say`. Vedi `crates/kalulu-phone`. */
final class Bridge {
    /** L'app aperta; `null` se Android l'ha chiusa. */
    static volatile Main main;
    private static boolean ready;
    private static final List<String[]> waiting = new ArrayList<>();

    private Bridge() {}

    static native void tell(String what, String text);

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
        if (app == null) {
            return "";
        }
        try {
            return app.answer(what, text);
        } catch (Exception e) {
            android.util.Log.e("Kalulu", what, e);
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
