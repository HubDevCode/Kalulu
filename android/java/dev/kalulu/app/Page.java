package dev.kalulu.app;

import android.annotation.SuppressLint;
import android.content.Context;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.webkit.WebChromeClient;
import android.webkit.ConsoleMessage;
import java.util.ArrayList;
import java.util.List;

/** La pagina nascosta che fa i token per gli ascolti: non si vede e non va in rete, ci pensa Rust. */
final class Page {
    private static WebView view;
    private static boolean loaded;
    private static final List<String> waiting = new ArrayList<>();

    private Page() {}

    /** `script` sono le funzioni che la pagina deve conoscere. */
    @SuppressLint("SetJavaScriptEnabled")
    static void open(Context context, String script) {
        close();
        WebView page = new WebView(context);
        view = page;
        WebSettings settings = page.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setBlockNetworkLoads(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        // Ciò che una pagina scrive nella sua console non finisce nel registro di Android.
        page.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onConsoleMessage(ConsoleMessage message) {
                return true;
            }
        });
        page.setWebViewClient(new WebViewClient() {
            @Override
            public void onPageFinished(WebView from, String url) {
                if (from != view || loaded) {
                    return;
                }
                from.evaluateJavascript(script, done -> {
                    if (from != view) {
                        return;
                    }
                    loaded = true;
                    List<String> all = new ArrayList<>(waiting);
                    waiting.clear();
                    all.forEach(Page::run);
                });
            }

            @Override
            public boolean onRenderProcessGone(WebView from, RenderProcessGoneDetail why) {
                if (from == view) {
                    close();
                    Bridge.say("page", "{\"error\":\"la pagina si è chiusa\"}");
                }
                return true;
            }
        });
        page.loadDataWithBaseURL("https://www.youtube.com", "<!doctype html><html><head></head><body></body></html>", "text/html", "utf-8", null);
    }

    static void run(String script) {
        if (view == null) {
            Bridge.say("page", "{\"error\":\"nessuna pagina\"}");
        } else if (!loaded) {
            waiting.add(script);
        } else {
            // La risposta è già scritta in JSON; `null` se lo script è fallito.
            view.evaluateJavascript(script, answer -> Bridge.say("page", "{\"value\":" + (answer == null ? "null" : answer) + "}"));
        }
    }

    static void close() {
        if (view != null) {
            view.destroy();
        }
        view = null;
        loaded = false;
        waiting.clear();
    }
}
