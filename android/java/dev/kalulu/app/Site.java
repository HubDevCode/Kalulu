package dev.kalulu.app;

import android.annotation.SuppressLint;
import android.app.Dialog;
import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.webkit.CookieManager;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.webkit.WebChromeClient;
import android.webkit.ConsoleMessage;
import android.widget.ImageButton;
import android.widget.LinearLayout;
import android.widget.TextView;
import org.json.JSONArray;
import org.json.JSONObject;

/** Un sito vero dentro Kalulu, a tutto schermo: per accedere o per guardare una pagina. Chiudendolo non resta niente. */
final class Site {
    /** A questo indirizzo rimanda Discord: nessuno lo apre, si consegna a Rust. */
    private static final String RETURN = "kalulu-auth://";
    private static final Handler SCREEN = new Handler(Looper.getMainLooper());
    private static Site open;

    private final Dialog window;
    private final WebView view;
    private final TextView place;
    private final LinearLayout page;
    private final String home;
    private final JSONArray proof;

    @SuppressLint("SetJavaScriptEnabled")
    private Site(Context context, JSONObject site) {
        home = site.optString("home");
        proof = site.optJSONArray("proof") == null ? new JSONArray() : site.optJSONArray("proof");
        window = new Dialog(context, android.R.style.Theme_DeviceDefault_NoActionBar);
        page = new LinearLayout(context);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setOnApplyWindowInsetsListener((v, insets) -> {
            pad(insets);
            return insets;
        });

        LinearLayout bar = new LinearLayout(context);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(dp(4), dp(4), dp(4), dp(4));
        bar.addView(key(R.drawable.close, site.optString("close", "Close"), v -> leave()));
        LinearLayout words = new LinearLayout(context);
        words.setOrientation(LinearLayout.VERTICAL);
        words.setPadding(dp(8), 0, dp(8), 0);
        TextView title = line(context, 16);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setText(site.optString("title"));
        // Solo il nome del sito, per sapere sempre dove si sta scrivendo.
        place = line(context, 13);
        words.addView(title);
        words.addView(place);
        bar.addView(words, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1));

        view = new WebView(context);
        bar.addView(key(R.drawable.back, site.optString("back", "Back"), v -> view.goBack()));
        bar.addView(key(R.drawable.reload, site.optString("reload", "Reload"), v -> view.reload()));
        if (proof.length() == 0 && !site.optBoolean("returns")) {
            bar.addView(key(R.drawable.open, site.optString("outside", "Open in browser"), v -> {
                context.startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(view.getUrl())));
                leave();
            }));
        }
        page.addView(bar);
        page.addView(view, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1));
        window.setContentView(page);
        window.setOnKeyListener((d, code, event) -> {
            if (code != KeyEvent.KEYCODE_BACK) {
                return false;
            }
            if (event.getAction() == KeyEvent.ACTION_UP) {
                if (view.canGoBack()) {
                    view.goBack();
                } else {
                    leave();
                }
            }
            return true;
        });

        WebSettings settings = view.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setBuiltInZoomControls(true);
        settings.setDisplayZoomControls(false);
        if (!site.optString("agent").isEmpty()) {
            settings.setUserAgentString(site.optString("agent"));
        }
        // Ciò che una pagina scrive nella sua console non finisce nel registro di Android.
        view.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onConsoleMessage(ConsoleMessage message) {
                return true;
            }
        });
        view.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView from, WebResourceRequest request) {
                String url = request.getUrl().toString();
                if (url.startsWith(RETURN)) {
                    Bridge.say("site", "returned:" + url);
                    return true;
                }
                // Le app che il sito vorrebbe aprire restano chiuse.
                return !url.startsWith("https://") && !url.startsWith("http://");
            }

            @Override
            public void doUpdateVisitedHistory(WebView from, String url, boolean reload) {
                place.setText(Uri.parse(url).getHost());
                Bridge.say("site", "place:" + url);
            }

            @Override
            public boolean onRenderProcessGone(WebView from, RenderProcessGoneDetail why) {
                close();
                Bridge.say("site", "closed:");
                return true;
            }
        });

        Window frame = window.getWindow();
        frame.setLayout(WindowManager.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.MATCH_PARENT);
        frame.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        if (Build.VERSION.SDK_INT >= 30) {
            frame.setDecorFitsSystemWindows(false);
        }
        if (proof.length() > 0) {
            // Mentre si scrive una password non si fanno schermate.
            frame.addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        }
        paint();
        window.show();
        // Si parte sempre da fuori: niente resta dalla volta prima.
        CookieManager.getInstance().removeAllCookies(done -> view.loadUrl(site.optString("start")));
        CookieManager.getInstance().setAcceptThirdPartyCookies(view, true);
    }

    static void open(Context context, JSONObject site) {
        close();
        open = new Site(context, site);
        open.look();
    }

    static void close() {
        if (open == null) {
            return;
        }
        Site old = open;
        open = null;
        old.window.dismiss();
        old.view.stopLoading();
        old.view.clearCache(true);
        old.view.destroy();
        CookieManager.getInstance().removeAllCookies(null);
        WebStorage.getInstance().deleteAllData();
    }

    /** Il telefono è passato dal chiaro allo scuro. */
    static void turned(Context context) {
        if (open != null) {
            open.paint();
        }
    }

    private void leave() {
        close();
        Bridge.say("site", "left:");
    }

    /** Se si è arrivati a casa e c'è il cookie che prova l'accesso, si è entrati. */
    private void look() {
        if (open != this) {
            return;
        }
        String url = view.getUrl();
        if (proof.length() > 0 && atHome(url)) {
            // Un cookie può valere solo per la pagina dove si è finiti, come y.music.163.com.
            for (String place : new String[] {home, url}) {
                String cookie = CookieManager.getInstance().getCookie(place);
                if (cookie != null && proven(cookie)) {
                    close();
                    Bridge.say("site", "cookie:" + cookie);
                    return;
                }
            }
        }
        SCREEN.postDelayed(this::look, 700);
    }

    /** Il sito di casa, o la sua versione per telefoni. */
    private boolean atHome(String url) {
        Uri page = url == null ? Uri.EMPTY : Uri.parse(url);
        String host = page.getHost(), ours = Uri.parse(home).getHost();
        return "https".equals(page.getScheme()) && host != null && ours != null && (host.equals(ours) || host.endsWith("." + ours));
    }

    private boolean proven(String cookie) {
        for (String one : cookie.split("; ")) {
            for (int i = 0; i < proof.length(); i++) {
                if (one.startsWith(proof.optString(i) + "=") && one.length() > proof.optString(i).length() + 1) {
                    return true;
                }
            }
        }
        return false;
    }

    private void pad(WindowInsets insets) {
        if (Build.VERSION.SDK_INT >= 30) {
            android.graphics.Insets all = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            page.setPadding(all.left, all.top, all.right, all.bottom);
        }
    }

    private boolean dark() {
        return (page.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
    }

    private void paint() {
        int back = dark() ? 0xff1d1b20 : 0xfff7f2fa;
        int ink = dark() ? 0xffe6e0e9 : 0xff1d1b20;
        page.setBackgroundColor(back);
        view.setBackgroundColor(Color.WHITE);
        window.getWindow().setStatusBarColor(back);
        window.getWindow().setNavigationBarColor(back);
        page.setSystemUiVisibility(dark() ? 0 : View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
        LinearLayout bar = (LinearLayout) page.getChildAt(0);
        for (int i = 0; i < bar.getChildCount(); i++) {
            View one = bar.getChildAt(i);
            if (one instanceof ImageButton) {
                ((ImageButton) one).setColorFilter(ink);
            } else {
                LinearLayout words = (LinearLayout) one;
                ((TextView) words.getChildAt(0)).setTextColor(ink);
                ((TextView) words.getChildAt(1)).setTextColor(ink & 0xb3ffffff);
            }
        }
    }

    private TextView line(Context context, int size) {
        TextView text = new TextView(context);
        text.setTextSize(size);
        text.setSingleLine(true);
        text.setEllipsize(android.text.TextUtils.TruncateAt.END);
        return text;
    }

    private ImageButton key(int icon, String name, View.OnClickListener does) {
        ImageButton key = new ImageButton(page.getContext());
        key.setImageResource(icon);
        key.setContentDescription(name);
        key.setBackgroundResource(android.R.drawable.list_selector_background);
        key.setMinimumWidth(dp(48));
        key.setMinimumHeight(dp(48));
        key.setOnClickListener(does);
        return key;
    }

    private int dp(int points) {
        return Math.round(points * page.getResources().getDisplayMetrics().density);
    }
}
