package dev.kalulu.app;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** Android lo chiama quando la versione nuova di Kalulu ha preso il posto di quella vecchia. */
public final class Updated extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent news) {
        if (Intent.ACTION_MY_PACKAGE_REPLACED.equals(news.getAction())) {
            Install.done(context);
        }
    }
}
