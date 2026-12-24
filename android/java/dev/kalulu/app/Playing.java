package dev.kalulu.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.drawable.Icon;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.net.wifi.WifiManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;
import android.util.Log;
import java.io.InputStream;
import java.net.URL;
import java.net.URLConnection;
import org.json.JSONObject;

/**
 * Tiene viva la musica a schermo spento e la mostra ad Android: notifica, schermata di blocco, cuffie, orologio.
 * Chi suona è Rust: qui si dice cosa si vede e si riportano i comandi.
 */
public final class Playing extends Service {
    private static final String CHANNEL = "musica";
    private static final Handler SCREEN = new Handler(Looper.getMainLooper());
    private static Playing service;
    private static JSONObject state = new JSONObject();

    private MediaSession session;
    private AudioManager audio;
    private AudioFocusRequest focus;
    private PowerManager.WakeLock awake;
    private WifiManager.WifiLock wifi;
    /** Ci ha zittiti un'altra app per poco: quando finisce si riprende. */
    private boolean silenced;
    private boolean focused;
    private String coverOf = "";
    private Bitmap cover;

    private final BroadcastReceiver unplugged = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            Bridge.say("media", "pause");
        }
    };

    static void show(Context context, JSONObject now) {
        SCREEN.post(() -> {
            state = now;
            if (service != null) {
                service.refresh();
            } else if (now.optBoolean("playing")) {
                try {
                    context.startForegroundService(new Intent(context, Playing.class));
                } catch (IllegalStateException e) {
                    Log.w("Kalulu", "servizio della musica", e);
                }
            }
        });
    }

    @Override
    public void onCreate() {
        super.onCreate();
        service = this;
        NotificationChannel channel = new NotificationChannel(CHANNEL, "Musica in ascolto", NotificationManager.IMPORTANCE_LOW);
        channel.setShowBadge(false);
        getSystemService(NotificationManager.class).createNotificationChannel(channel);
        audio = getSystemService(AudioManager.class);
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                .setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
                .setOnAudioFocusChangeListener(this::focusChanged, SCREEN)
                .build();
        awake = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "kalulu:musica");
        awake.setReferenceCounted(false);
        wifi = ((WifiManager) getApplicationContext().getSystemService(WIFI_SERVICE)).createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "kalulu:musica");
        wifi.setReferenceCounted(false);
        registerReceiver(unplugged, new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY));
        session = new MediaSession(this, "Kalulu");
        session.setCallback(new MediaSession.Callback() {
            @Override
            public void onPlay() {
                Bridge.say("media", "play");
            }

            @Override
            public void onPause() {
                silenced = false;
                Bridge.say("media", "pause");
            }

            @Override
            public void onStop() {
                silenced = false;
                Bridge.say("media", "pause");
            }

            @Override
            public void onSkipToNext() {
                Bridge.say("media", "next");
            }

            @Override
            public void onSkipToPrevious() {
                Bridge.say("media", "previous");
            }

            @Override
            public void onSeekTo(long to) {
                Bridge.say("media", "seek:" + to);
            }

            @Override
            public void onCustomAction(String action, Bundle extras) {
                Bridge.say("media", action);
            }
        }, SCREEN);
        session.setSessionActivity(opens());
        session.setActive(true);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        String order = intent == null ? null : intent.getAction();
        if (order != null) {
            if (order.equals("pause")) {
                silenced = false;
            }
            Bridge.say("media", order);
        }
        refresh();
        return START_NOT_STICKY;
    }

    /** Tolta dalle app recenti, la musica smette. */
    @Override
    public void onTaskRemoved(Intent intent) {
        stopSelf();
    }

    @Override
    public void onDestroy() {
        service = null;
        unregisterReceiver(unplugged);
        audio.abandonAudioFocusRequest(focus);
        awake.release();
        wifi.release();
        session.release();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private void focusChanged(int change) {
        switch (change) {
            case AudioManager.AUDIOFOCUS_GAIN:
                if (silenced) {
                    silenced = false;
                    Bridge.say("media", "play");
                }
                break;
            case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT:
                silenced = state.optBoolean("playing");
                Bridge.say("media", "pause");
                break;
            case AudioManager.AUDIOFOCUS_LOSS:
                focused = false;
                silenced = false;
                Bridge.say("media", "pause");
                break;
            default:
                // Per un avviso breve abbassa da solo Android.
        }
    }

    private void refresh() {
        boolean playing = state.optBoolean("playing");
        if (playing && !focused) {
            focused = audio.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
            if (!focused) {
                // C'è una telefonata.
                Bridge.say("media", "pause");
            }
        } else if (!playing && focused && !silenced) {
            focused = false;
            audio.abandonAudioFocusRequest(focus);
        }
        if (playing) {
            awake.acquire();
            wifi.acquire();
        } else {
            awake.release();
            wifi.release();
        }
        fetchCover();
        session.setMetadata(new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, state.optString("title"))
                .putString(MediaMetadata.METADATA_KEY_ARTIST, state.optString("artist"))
                .putString(MediaMetadata.METADATA_KEY_ALBUM, state.optString("album"))
                .putLong(MediaMetadata.METADATA_KEY_DURATION, state.optLong("duration"))
                .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, cover)
                .build());
        boolean liked = state.optBoolean("liked");
        session.setPlaybackState(new PlaybackState.Builder()
                .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_STOP
                        | PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_SEEK_TO)
                .setState(state.optBoolean("waiting") ? PlaybackState.STATE_BUFFERING : playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED,
                        state.optLong("position"), playing ? 1f : 0f)
                .addCustomAction("like", "Mi piace", liked ? R.drawable.heart : R.drawable.heart_line)
                .build());
        try {
            startForeground(1, notification(playing, liked));
        } catch (IllegalStateException e) {
            Log.w("Kalulu", "servizio della musica", e);
        }
    }

    private Notification notification(boolean playing, boolean liked) {
        return new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.note)
                .setLargeIcon(cover)
                .setContentTitle(state.optString("title"))
                .setContentText(state.optString("artist"))
                .setContentIntent(opens())
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setCategory(Notification.CATEGORY_TRANSPORT)
                .setOngoing(playing)
                .setShowWhen(false)
                .addAction(key(R.drawable.previous, "Precedente", "previous"))
                .addAction(playing ? key(R.drawable.pause, "Pausa", "pause") : key(R.drawable.play, "Riproduci", "play"))
                .addAction(key(R.drawable.next, "Successivo", "next"))
                .addAction(key(liked ? R.drawable.heart : R.drawable.heart_line, "Mi piace", "like"))
                .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0, 1, 2))
                .build();
    }

    private Notification.Action key(int icon, String name, String order) {
        PendingIntent does = PendingIntent.getService(this, 0, new Intent(this, Playing.class).setAction(order), PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Action.Builder(Icon.createWithResource(this, icon), name, does).build();
    }

    private PendingIntent opens() {
        return PendingIntent.getActivity(this, 0, new Intent(this, Main.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE);
    }

    /** La copertina arriva dopo: finché manca si mostra il resto. */
    private void fetchCover() {
        String address = state.optString("cover");
        if (address.equals(coverOf)) {
            return;
        }
        coverOf = address;
        cover = null;
        if (address.isEmpty()) {
            return;
        }
        new Thread(() -> {
            Bitmap picture = null;
            try {
                if (address.startsWith("/")) {
                    picture = BitmapFactory.decodeFile(address);
                } else {
                    URLConnection from = new URL(address).openConnection();
                    from.setConnectTimeout(10_000);
                    from.setReadTimeout(10_000);
                    try (InputStream in = from.getInputStream()) {
                        picture = BitmapFactory.decodeStream(in);
                    }
                }
            } catch (Exception e) {
                Log.w("Kalulu", "copertina della notifica: " + e);
            }
            Bitmap found = picture;
            SCREEN.post(() -> {
                if (service == this && address.equals(coverOf) && found != null) {
                    cover = found.getWidth() > 720 ? Bitmap.createScaledBitmap(found, 720, 720 * found.getHeight() / found.getWidth(), true) : found;
                    refresh();
                }
            });
        }).start();
    }
}
