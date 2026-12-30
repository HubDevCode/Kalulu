package dev.kalulu.app;

import android.Manifest;
import android.app.NativeActivity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.view.View;
import android.view.WindowManager;
import android.webkit.MimeTypeMap;
import android.webkit.WebSettings;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.Arrays;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** La finestra di Kalulu: la disegna Rust, qui c'è ciò che solo Java sa chiedere ad Android. */
public final class Main extends NativeActivity {
    private static final String[] PERMISSIONS = {"microphone", "notifications", "music", "camera"};

    @Override
    protected void onCreate(Bundle state) {
        Bridge.main = this;
        Bridge.home = getApplicationContext();
        android.content.SharedPreferences opening = getSharedPreferences("avvio", MODE_PRIVATE);
        if (Build.VERSION.SDK_INT >= 31 && !opening.contains("fondo")) {
            // Cancellati i dati, Android ricorda ancora il fondo scelto prima.
            getSplashScreen().setSplashScreenTheme(GROUNDS[2]);
            opening.edit().putInt("fondo", 2).apply();
        }
        setTheme(shown());
        super.onCreate(state);
        getWindow().getDecorView().getViewTreeObserver().addOnPreDrawListener(this::ready);
        smooth(false);
        // Kalulu disegna anche dietro alle barre di sistema.
        getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        if (Build.VERSION.SDK_INT >= 28) {
            // Anche ai lati del foro della fotocamera: i bordi li conosce l'interfaccia.
            getWindow().getAttributes().layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        }
        getWindow().setStatusBarColor(Color.TRANSPARENT);
        getWindow().setNavigationBarColor(Color.TRANSPARENT);
        if (Build.VERSION.SDK_INT >= 29) {
            getWindow().setNavigationBarContrastEnforced(false);
        }
        if (state == null) {
            receive(getIntent());
        }
    }

    /** I fondi dell'avvio, nell'ordine delle scelte dell'app: come il sistema, chiaro, scuro, nero. */
    private static final int[] GROUNDS = {R.style.Kalulu_Sistema, R.style.Kalulu_Chiaro, R.style.Kalulu, R.style.Kalulu_Nero};
    private static final int[] COLORS = {R.color.sistema, R.color.chiaro, R.color.scuro, R.color.nero};

    /** Con quale fondo Android ha aperto l'app: prima della 12 è sempre quello del manifesto. */
    private int mode() {
        int last = getSharedPreferences("avvio", MODE_PRIVATE).getInt("fondo", 2);
        return Build.VERSION.SDK_INT >= 31 && last >= 0 && last < GROUNDS.length ? last : 2;
    }

    private int shown() {
        return GROUNDS[mode()];
    }

    /** Il fondo della prossima apertura: Android lo mostra prima di avviare l'app, quindi va detto adesso. */
    private void ground(int next) {
        if (Build.VERSION.SDK_INT >= 31 && next >= 0 && next < GROUNDS.length && next != mode()) {
            getSplashScreen().setSplashScreenTheme(GROUNDS[next]);
            getSharedPreferences("avvio", MODE_PRIVATE).edit().putInt("fondo", next).apply();
        }
    }

    /** Fino a quando si aspetta il primo disegno di Kalulu nella finestra nuova; zero se c'è già. */
    private long until;
    /** Se qualcosa va storto non si resta sul fondo dell'avvio per sempre. */
    private static final int LONGEST = 8000;

    @Override
    public void surfaceCreated(android.view.SurfaceHolder holder) {
        until = android.os.SystemClock.uptimeMillis() + LONGEST;
        super.surfaceCreated(holder);
        Bridge.say("paint", "");
    }

    /** Finché la finestra è vuota Android tiene il fondo dell'avvio: toglierlo prima fa vedere un lampo nero. */
    private boolean ready() {
        return until == 0 || android.os.SystemClock.uptimeMillis() > until;
    }

    /** Lo schermo va svelto quanto può: senza chiederlo, a chi disegna da sé Android ne dà sessanta.
     *  Nell'app minimale invece bastano quelle. */
    private void smooth(boolean calm) {
        android.view.Display screen = getWindowManager().getDefaultDisplay();
        android.view.Display.Mode now = screen.getMode();
        android.view.Display.Mode best = now;
        for (android.view.Display.Mode one : screen.getSupportedModes()) {
            if (one.getPhysicalWidth() == now.getPhysicalWidth() && one.getPhysicalHeight() == now.getPhysicalHeight() && (calm ? one.getRefreshRate() < best.getRefreshRate() && one.getRefreshRate() > 59 : one.getRefreshRate() > best.getRefreshRate())) {
                best = one;
            }
        }
        WindowManager.LayoutParams look = getWindow().getAttributes();
        look.preferredDisplayModeId = best.getModeId();
        getWindow().setAttributes(look);
    }

    /** L'inclinazione, per la copertina 3D. */
    private Lean lean;
    /** Il videoclip è a tutto schermo. */
    private boolean turned;

    @Override
    protected void onStart() {
        super.onStart();
        Playing.back();
        Install.seen(this);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        receive(intent);
    }

    /** Un link aperto con Kalulu, o un testo condiviso che ne contiene uno. */
    private static void receive(Intent intent) {
        if (intent == null) {
            return;
        }
        if (UPDATES.equals(intent.getAction())) {
            Bridge.say("updates", "");
            return;
        }
        String link = null;
        if (Intent.ACTION_VIEW.equals(intent.getAction())) {
            link = intent.getDataString();
        } else if (Intent.ACTION_SEND.equals(intent.getAction())) {
            String text = intent.getStringExtra(Intent.EXTRA_TEXT);
            for (String word : text == null ? new String[0] : text.split("\\s+")) {
                if (word.startsWith("https://") || word.startsWith("http://") || word.startsWith("kalulu:")) {
                    link = word;
                }
            }
            link = link == null ? text : link;
        }
        if (link != null) {
            Bridge.say("link", link);
        }
    }

    /** Il tasto Indietro, quando non lo ha già usato la tastiera. */
    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        Bridge.say("back", "");
    }

    @Override
    public void onConfigurationChanged(Configuration now) {
        super.onConfigurationChanged(now);
        Site.turned(this);
    }

    @Override
    protected void onDestroy() {
        if (lean != null) {
            lean.listen(false);
        }
        Eye.close();
        Site.close();
        Page.close();
        // La finestra se ne va, la musica no: quando fermarsi lo decide `Playing`.
        if (Bridge.main == this) {
            Bridge.main = null;
            Playing.left(false);
        }
        super.onDestroy();
    }

    private static final String[] NAMES = {
        Manifest.permission.RECORD_AUDIO,
        Build.VERSION.SDK_INT >= 33 ? "android.permission.POST_NOTIFICATIONS" : "",
        Build.VERSION.SDK_INT >= 33 ? "android.permission.READ_MEDIA_AUDIO" : Manifest.permission.READ_EXTERNAL_STORAGE,
        Manifest.permission.CAMERA,
    };

    /** Dalla notifica di una versione nuova. */
    static final String UPDATES = "dev.kalulu.app.UPDATES";

    String answer(String what, String text) throws Exception {
        switch (what) {
            case "install":
                Install.begin(this, new JSONObject(text));
                return "ok";
            case "may-install":
                runOnUiThread(() -> Install.allow(this));
                return "ok";
            case "tell-update":
                Install.announce(this, new JSONObject(text));
                return "ok";
            case "notification-settings":
                return start(new Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, getPackageName()));
            case "share-app": {
                File folder = new File(getCacheDir(), "condivisi");
                folder.mkdirs();
                File copy = new File(folder, "Kalulu-" + text + ".apk");
                try (InputStream from = new FileInputStream(getApplicationInfo().sourceDir); OutputStream to = new java.io.FileOutputStream(copy)) {
                    copy(from, to);
                }
                return answer("share-file", copy.getPath());
            }
            case "calm":
                runOnUiThread(() -> smooth(!text.isEmpty()));
                return "ok";
            case "open":
                return start(new Intent(Intent.ACTION_VIEW, Uri.parse(text)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            case "share":
                return start(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null));
            case "share-file":
                return start(Intent.createChooser(sending(text), null));
            case "share-story": {
                // La pagina delle storie di Instagram, se c'è: quale sia lo dice il telefono, cambia con le versioni.
                Intent send = sending(text).setPackage("com.instagram.android");
                for (android.content.pm.ResolveInfo one : getPackageManager().queryIntentActivities(send, 0)) {
                    if (one.activityInfo.exported && one.activityInfo.name.contains("Story")) {
                        send.setComponent(new ComponentName(one.activityInfo.packageName, one.activityInfo.name));
                        if (!start(send).isEmpty()) {
                            return "story";
                        }
                    }
                }
                return answer("share-file", text);
            }
            case "copy-picture":
                runOnUiThread(() -> getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newUri(getContentResolver(), "Kalulu", Shared.of(new File(text)))));
                return "ok";
            case "background":
                runOnUiThread(() -> moveTaskToBack(true));
                return "ok";
            case "awake":
                runOnUiThread(() -> {
                    if (text.isEmpty()) {
                        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                    } else {
                        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                    }
                });
                return "ok";
            case "opened": {
                boolean dark = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) != Configuration.UI_MODE_NIGHT_NO;
                return String.format(java.util.Locale.ROOT, "%06x %d", getColor(COLORS[mode()]) & 0xffffff, dark ? 1 : 0);
            }
            case "painted":
                runOnUiThread(() -> until = 0);
                return "ok";
            case "ground": {
                int next = Integer.parseInt(text);
                runOnUiThread(() -> ground(next));
                return "ok";
            }
            case "icon":
                icon(text);
                return "ok";
            case "turn":
                runOnUiThread(() -> {
                    turned = !text.isEmpty();
                    setRequestedOrientation(turned
                            ? android.content.pm.ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE : android.content.pm.ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
                });
                return "ok";
            case "tilt":
                runOnUiThread(() -> {
                    lean = lean == null ? new Lean(this) : lean;
                    lean.listen(!text.isEmpty());
                });
                return "ok";
            case "bars":
                runOnUiThread(() -> bars(!text.isEmpty()));
                return "ok";
            case "buzz":
                runOnUiThread(() -> getWindow().getDecorView().performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS));
                return "ok";
            case "allowed":
                return allowed(at(text)) ? "ok" : "";
            case "permission": {
                int at = at(text);
                if (allowed(at)) {
                    return "ok";
                }
                runOnUiThread(() -> requestPermissions(new String[] {NAMES[at]}, at));
                return "";
            }
            case "folders": {
                File own = getExternalFilesDir(Environment.DIRECTORY_MUSIC);
                return new JSONObject()
                        .put("downloads", own == null ? "" : own.getPath())
                        .put("music", Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_MUSIC).getPath())
                        .put("received", Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS).getPath())
                        .toString();
            }
            case "pick":
                return pick(new JSONObject(text));
            case "deliver": {
                JSONObject job = new JSONObject(text);
                try (InputStream from = new FileInputStream(job.getString("from"));
                        OutputStream to = getContentResolver().openOutputStream(Uri.parse(job.getString("to")), "wt")) {
                    copy(from, to);
                    return "ok";
                }
            }
            case "page-open":
                runOnUiThread(() -> Page.open(this, text));
                return "ok";
            case "page-run":
                runOnUiThread(() -> Page.run(text));
                return "ok";
            case "page-close":
                runOnUiThread(Page::close);
                return "ok";
            case "site-open": {
                JSONObject site = new JSONObject(text);
                runOnUiThread(() -> Site.open(this, site));
                return "ok";
            }
            case "eye-open":
                Eye.open(this);
                return "ok";
            case "eye-torch":
                Eye.torch(!text.isEmpty());
                return "ok";
            case "eye-close":
                Eye.close();
                return "ok";
            case "site-close":
                runOnUiThread(Site::close);
                return "ok";
            default:
                return Bridge.answer(this, what, text);
        }
    }

    private static final String[] ICONS = {"natale", "ritratto", "fedele", "cuffie", "equalizzatore", "biscotto", "kappa", "nota", "primopiano", "classica"};

    /** L'icona nel telefono: prima si accende quella nuova, poi si spengono le altre, così un ingresso c'è sempre. */
    private void icon(String chosen) {
        PackageManager all = getPackageManager();
        String kept = Arrays.asList(ICONS).contains(chosen) ? chosen : ICONS[0];
        turn(all, kept, true);
        for (String name : ICONS) {
            if (!name.equals(kept)) {
                turn(all, name, false);
            }
        }
    }

    private void turn(PackageManager all, String name, boolean on) {
        ComponentName entry = new ComponentName(this, "dev.kalulu.app.Icona_" + name);
        int now = all.getComponentEnabledSetting(entry);
        boolean lit = now == PackageManager.COMPONENT_ENABLED_STATE_DEFAULT ? name.equals(ICONS[0]) : now == PackageManager.COMPONENT_ENABLED_STATE_ENABLED;
        if (lit != on) {
            all.setComponentEnabledSetting(entry, on ? PackageManager.COMPONENT_ENABLED_STATE_ENABLED : PackageManager.COMPONENT_ENABLED_STATE_DISABLED, PackageManager.DONT_KILL_APP);
        }
    }

    /** Nasconde l'ora e le icone in cima, o le rimette. Scorrendo dal bordo tornano per un momento. */
    @SuppressWarnings("deprecation")
    private void bars(boolean hide) {
        // Col video a tutto schermo se ne va anche la barra dei gesti.
        if (Build.VERSION.SDK_INT >= 30) {
            android.view.WindowInsetsController bars = getWindow().getInsetsController();
            if (bars == null) {
                return;
            }
            if (hide) {
                bars.setSystemBarsBehavior(android.view.WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                bars.hide(turned ? android.view.WindowInsets.Type.systemBars() : android.view.WindowInsets.Type.statusBars());
            } else {
                bars.show(android.view.WindowInsets.Type.systemBars());
            }
            return;
        }
        View view = getWindow().getDecorView();
        int extra = View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
        int now = view.getSystemUiVisibility();
        view.setSystemUiVisibility(hide ? now | extra : now & ~extra);
    }

    /** Un file di `condivisi` pronto da dare a un'altra app. */
    private static Intent sending(String path) {
        Uri uri = Shared.of(new File(path));
        Intent send = new Intent(Intent.ACTION_SEND).setType(Shared.kind(path)).putExtra(Intent.EXTRA_STREAM, uri);
        send.setClipData(ClipData.newRawUri(null, uri));
        return send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
    }

    private String start(Intent intent) {
        try {
            startActivity(intent);
            return "ok";
        } catch (android.content.ActivityNotFoundException e) {
            return "";
        }
    }

    private static int at(String permission) {
        return java.util.Arrays.asList(PERMISSIONS).indexOf(permission);
    }

    private boolean allowed(int at) {
        return NAMES[at].isEmpty() || checkSelfPermission(NAMES[at]) == PackageManager.PERMISSION_GRANTED;
    }

    @Override
    public void onRequestPermissionsResult(int at, String[] names, int[] results) {
        if (at >= 0 && at < PERMISSIONS.length) {
            Bridge.say("permission", PERMISSIONS[at] + (allowed(at) ? ":ok" : ":no"));
        }
    }

    // I file: Android dà un indirizzo, Rust vuole un file vero. Chi apre riceve una copia, chi salva
    // scrive in una cartella nostra e poi si consegna.

    private boolean many;

    private String pick(JSONObject job) throws JSONException {
        if (job.optBoolean("tree")) {
            many = false;
            Intent ask = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
            runOnUiThread(() -> {
                try {
                    startActivityForResult(ask, 3);
                } catch (android.content.ActivityNotFoundException e) {
                    Bridge.say("picked", "[]");
                }
            });
            return "ok";
        }
        boolean save = job.has("name");
        String name = job.optString("name");
        many = job.optBoolean("many");
        String kind = save ? MimeTypeMap.getSingleton().getMimeTypeFromExtension(ending(name)) : "*/*";
        Intent ask = new Intent(save ? Intent.ACTION_CREATE_DOCUMENT : Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType(kind == null ? "application/octet-stream" : kind)
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, many);
        if (save) {
            ask.putExtra(Intent.EXTRA_TITLE, name);
        }
        JSONArray kinds = job.optJSONArray("kinds");
        if (!save && kinds != null && kinds.length() > 0) {
            String[] all = new String[kinds.length()];
            for (int i = 0; i < all.length; i++) {
                all[i] = kinds.getString(i);
            }
            ask.putExtra(Intent.EXTRA_MIME_TYPES, all);
        }
        runOnUiThread(() -> {
            try {
                startActivityForResult(ask, save ? 2 : 1);
            } catch (android.content.ActivityNotFoundException e) {
                Bridge.say("picked", "[]");
            }
        });
        return "ok";
    }

    private static String ending(String name) {
        return name.substring(name.lastIndexOf('.') + 1).toLowerCase(java.util.Locale.ROOT);
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        java.util.List<Uri> all = new java.util.ArrayList<>();
        if (result == RESULT_OK && data != null) {
            ClipData clip = data.getClipData();
            for (int i = 0; clip != null && many && i < clip.getItemCount(); i++) {
                all.add(clip.getItemAt(i).getUri());
            }
            if (all.isEmpty() && data.getData() != null) {
                all.add(data.getData());
            }
        }
        new Thread(() -> {
            JSONArray files = new JSONArray();
            if (request == 3) {
                Bridge.say("picked", all.isEmpty() ? "[]" : Folder.keep(this, all.get(0)));
                return;
            }
            for (Uri uri : all) {
                String path = request == 2 ? uri.toString() : bring(uri, files.length());
                if (path != null) {
                    files.put(path);
                }
            }
            Bridge.say("picked", files.toString());
        }).start();
    }

    /** Una copia nella nostra cache; quelle di prima non servono più. */
    private String bring(Uri uri, int at) {
        String name = null;
        try (android.database.Cursor row = getContentResolver().query(uri, new String[] {android.provider.OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            name = row != null && row.moveToFirst() ? row.getString(0) : null;
        }
        File folder = new File(getCacheDir(), "scelti/" + at);
        folder.mkdirs();
        File[] old = folder.listFiles();
        for (File one : old == null ? new File[0] : old) {
            one.delete();
        }
        File copy = new File(folder, name == null ? "file" : name.replace('/', '-'));
        try (InputStream from = getContentResolver().openInputStream(uri); OutputStream to = new FileOutputStream(copy)) {
            copy(from, to);
            return copy.getPath();
        } catch (IOException e) {
            return null;
        }
    }

    static void copy(InputStream from, OutputStream to) throws IOException {
        byte[] part = new byte[1 << 16];
        for (int n = from.read(part); n >= 0; n = from.read(part)) {
            to.write(part, 0, n);
        }
    }
}
