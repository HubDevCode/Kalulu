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
import android.media.AudioDeviceCallback;
import android.media.AudioDeviceInfo;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.VolumeProvider;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.net.wifi.WifiManager;
import android.os.Build;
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
 * Quando la musica esce da un altro dispositivo (`remote`) si mostra e si comanda quella: l'audio di questo
 * telefono, con cuffie, telefonate e volume, non c'entra.
 */
public final class Playing extends Service {
    private static final String CHANNEL = "musica";
    private static final Handler SCREEN = new Handler(Looper.getMainLooper());
    private static Playing service;
    private static JSONObject state = new JSONObject();

    /** Le «Varie» scelte nelle impostazioni: `stop`, `like`, `bluetooth`, `mute`. */
    private static JSONObject choices = new JSONObject();
    /** La finestra è stata tolta dalle app recenti, o Android l'ha chiusa. */
    private static boolean closed;

    private MediaSession session;
    private AudioManager audio;
    private AudioFocusRequest focus;
    private PowerManager.WakeLock awake;
    private WifiManager.WifiLock wifi;
    /** Ci ha zittiti un'altra app per poco: quando finisce si riprende. */
    private boolean silenced;
    private boolean focused;
    /** Un'altra app ha preso l'audio e la pausa non è ancora arrivata: richiederlo adesso glielo toglierebbe. */
    private boolean yielding;
    /** La notifica c'è: Android la pretende da chi parte come servizio. */
    private boolean shown;
    /** Il volume a zero ha messo in pausa: quando torna si riprende. */
    private boolean muted;
    /** I tasti del volume regolano l'altro dispositivo; nullo se si suona qui. */
    private VolumeProvider distance;
    /** In pausa sull'altro dispositivo si resta collegati ancora un po', poi si lascia dormire il telefono. */
    private static final long LINGER = 10 * 60_000;
    private final Runnable rest = () -> {
        awake.release();
        wifi.release();
    };
    private String coverOf = "";
    private Bitmap cover;

    private final BroadcastReceiver unplugged = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            if (!remote()) {
                Bridge.say("media", "pause");
            }
        }
    };

    private final BroadcastReceiver volume = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            if (remote()) {
                return;
            }
            boolean silent = audio.getStreamVolume(AudioManager.STREAM_MUSIC) == 0;
            if (silent && choices.optBoolean("mute") && state.optBoolean("playing")) {
                muted = true;
                Bridge.say("media", "pause");
            } else if (!silent && muted) {
                muted = false;
                Bridge.say("media", "play");
            }
        }
    };

    private final AudioDeviceCallback outputs = new AudioDeviceCallback() {
        /** La prima volta Android elenca ciò che era già collegato. */
        private boolean known;

        @Override
        public void onAudioDevicesAdded(AudioDeviceInfo[] all) {
            boolean first = !known;
            known = true;
            if (first || remote() || !choices.optBoolean("bluetooth") || state.optBoolean("playing")) {
                return;
            }
            for (AudioDeviceInfo one : all) {
                int kind = one.getType();
                // Cuffie e casse Bluetooth, apparecchi acustici e Bluetooth LE.
                if (one.isSink() && (kind == AudioDeviceInfo.TYPE_BLUETOOTH_A2DP || kind == 23 || kind == 26 || kind == 27)) {
                    Bridge.say("media", "play");
                    return;
                }
            }
        }
    };

    // Quando fermarsi, con la regola di Meld: chiusa l'app la musica va avanti; se è in pausa si aspetta un
    // minuto e poi ci si spegne. Se si è scelto così, ci si ferma subito.

    private static final Runnable END = () -> {
        if (closed && !state.optBoolean("playing")) {
            quit();
        }
    };

    private static void quit() {
        Bridge.say("quit", "");
        if (service != null) {
            service.stopForeground(true);
            service.stopSelf();
        }
        // Di solito esce prima Rust, dopo aver salvato.
        SCREEN.postDelayed(() -> android.os.Process.killProcess(android.os.Process.myPid()), 5_000);
    }

    /** La finestra non c'è più; `removed` se l'ha tolta chi usa il telefono. */
    static void left(boolean removed) {
        closed = true;
        if (removed && choices.optBoolean("stop")) {
            quit();
        } else {
            wait(state.optBoolean("playing"));
        }
    }

    static void back() {
        closed = false;
        SCREEN.removeCallbacks(END);
    }

    private static void wait(boolean playing) {
        SCREEN.removeCallbacks(END);
        if (closed && !playing) {
            SCREEN.postDelayed(END, 60_000);
        }
    }

    static void choose(JSONObject now) {
        SCREEN.post(() -> {
            choices = now;
            if (service != null) {
                service.refresh();
            }
        });
    }

    private static boolean remote() {
        return state.optBoolean("remote");
    }

    static void show(Context context, JSONObject now) {
        SCREEN.post(() -> {
            if (now.optBoolean("playing") != state.optBoolean("playing")) {
                wait(now.optBoolean("playing"));
            }
            state = now;
            if (service != null && !now.has("title")) {
                service.vanish();
            } else if (service != null) {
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
        NotificationChannel channel = new NotificationChannel(CHANNEL, choices.optString("channel", "Now playing"), NotificationManager.IMPORTANCE_LOW);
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
        IntentFilter louder = new IntentFilter("android.media.VOLUME_CHANGED_ACTION");
        if (Build.VERSION.SDK_INT >= 33) {
            registerReceiver(volume, louder, Context.RECEIVER_EXPORTED);
        } else {
            registerReceiver(volume, louder);
        }
        audio.registerAudioDeviceCallback(outputs, SCREEN);
        session = new MediaSession(this, "Kalulu");
        session.setCallback(new MediaSession.Callback() {
            @Override
            public void onPlay() {
                yielding = false;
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
        // Android può riusare quello che si stava spegnendo.
        service = this;
        session.setActive(true);
        if (order != null) {
            if (order.equals("pause")) {
                silenced = false;
            }
            Bridge.say("media", order);
        }
        if (state.has("title")) {
            refresh();
        } else {
            vanish();
        }
        return START_NOT_STICKY;
    }

    @Override
    public void onTaskRemoved(Intent intent) {
        left(true);
    }

    @Override
    public void onDestroy() {
        if (service == this) {
            service = null;
        }
        unregisterReceiver(unplugged);
        unregisterReceiver(volume);
        audio.unregisterAudioDeviceCallback(outputs);
        audio.abandonAudioFocusRequest(focus);
        SCREEN.removeCallbacks(rest);
        awake.release();
        wifi.release();
        Bridge.playing(this, false);
        session.release();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private void focusChanged(int change) {
        if (remote()) {
            return;
        }
        switch (change) {
            case AudioManager.AUDIOFOCUS_GAIN:
                focused = true;
                yielding = false;
                if (silenced) {
                    silenced = false;
                    Bridge.say("media", "play");
                } else if (!state.optBoolean("playing")) {
                    focused = false;
                    audio.abandonAudioFocusRequest(focus);
                }
                break;
            case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT:
                focused = false;
                silenced |= state.optBoolean("playing");
                yielding = state.optBoolean("playing");
                Bridge.say("media", "pause");
                break;
            case AudioManager.AUDIOFOCUS_LOSS:
                focused = false;
                silenced = false;
                yielding = state.optBoolean("playing");
                Bridge.say("media", "pause");
                break;
            default:
                // Per un avviso breve abbassa da solo Android.
        }
    }

    /** Non c'è più niente da suonare: via la notifica e il riquadro della schermata di blocco. */
    private void vanish() {
        if (!shown) {
            // Chi è partito come servizio deve mostrarsi almeno un attimo, se no Android chiude l'app.
            try {
                startForeground(1, notification(false, false));
            } catch (IllegalStateException e) {
                Log.w("Kalulu", "servizio della musica", e);
            }
        }
        silenced = false;
        yielding = false;
        focused = false;
        audio.abandonAudioFocusRequest(focus);
        Bridge.playing(this, false);
        SCREEN.removeCallbacks(rest);
        awake.release();
        wifi.release();
        sound(false);
        session.setPlaybackState(new PlaybackState.Builder().setState(PlaybackState.STATE_NONE, 0, 0f).build());
        session.setActive(false);
        stopForeground(true);
        shown = false;
        service = null;
        stopSelf();
    }

    private void refresh() {
        boolean playing = state.optBoolean("playing");
        boolean remote = remote();
        if (remote) {
            silenced = false;
            yielding = false;
            muted = false;
        } else if (!playing) {
            yielding = false;
        } else if (!yielding) {
            silenced = false;
        }
        if (remote) {
            // L'audio di questo telefono resta libero per le altre app.
            if (focused) {
                focused = false;
                audio.abandonAudioFocusRequest(focus);
            }
        } else if (playing && !focused && !yielding) {
            focused = audio.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
            if (!focused) {
                // C'è una telefonata.
                Bridge.say("media", "pause");
            }
        } else if (!playing && focused && !silenced) {
            focused = false;
            audio.abandonAudioFocusRequest(focus);
        }
        Bridge.playing(this, playing);
        SCREEN.removeCallbacks(rest);
        if (playing || remote) {
            awake.acquire();
            wifi.acquire();
            if (!playing) {
                SCREEN.postDelayed(rest, LINGER);
            }
        } else {
            awake.release();
            wifi.release();
        }
        sound(remote);
        fetchCover();
        session.setMetadata(new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, state.optString("title"))
                .putString(MediaMetadata.METADATA_KEY_ARTIST, state.optString("artist"))
                .putString(MediaMetadata.METADATA_KEY_ALBUM, state.optString("album"))
                .putLong(MediaMetadata.METADATA_KEY_DURATION, state.optLong("duration"))
                .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, cover)
                .build());
        boolean liked = state.optBoolean("liked");
        boolean likeFirst = choices.optBoolean("like");
        PlaybackState.CustomAction previous = new PlaybackState.CustomAction.Builder("previous", "Precedente", R.drawable.previous).build();
        PlaybackState.CustomAction like = new PlaybackState.CustomAction.Builder("like", "Mi piace", liked ? R.drawable.heart : R.drawable.heart_line).build();
        PlaybackState.Builder now = new PlaybackState.Builder().addCustomAction(like);
        if (likeFirst) {
            // Senza Precedente tra i comandi, Android mette al suo posto il primo dei nostri.
            now.addCustomAction(previous);
        }
        session.setPlaybackState(now
                .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_STOP
                        | PlaybackState.ACTION_SKIP_TO_NEXT | (likeFirst ? 0 : PlaybackState.ACTION_SKIP_TO_PREVIOUS) | PlaybackState.ACTION_SEEK_TO)
                // Mentre aspetta l'orologio sta fermo. Non BUFFERING: il tasto delle cuffie lo prenderebbe per una pausa.
                .setState(playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED,
                        state.optLong("position"), playing && !state.optBoolean("waiting") ? 1f : 0f)
                .build());
        try {
            startForeground(1, notification(playing, liked));
            shown = true;
        } catch (IllegalStateException e) {
            Log.w("Kalulu", "servizio della musica", e);
        }
    }

    /** Di chi è il volume che si regola coi tasti, anche a schermo bloccato. */
    private void sound(boolean remote) {
        int now = state.optInt("volume");
        if (!remote) {
            if (distance != null) {
                distance = null;
                session.setPlaybackToLocal(focus.getAudioAttributes());
            }
        } else if (distance == null) {
            // 25 passi: lo sa anche `pocket.rs`.
            distance = new VolumeProvider(VolumeProvider.VOLUME_CONTROL_ABSOLUTE, 25, now) {
                @Override
                public void onSetVolumeTo(int to) {
                    int volume = Math.max(0, Math.min(25, to));
                    setCurrentVolume(volume);
                    Bridge.say("media", "volume:" + volume);
                }

                @Override
                public void onAdjustVolume(int by) {
                    if (by != 0) {
                        onSetVolumeTo(getCurrentVolume() + by);
                    }
                }
            };
            session.setPlaybackToRemote(distance);
        } else if (distance.getCurrentVolume() != now) {
            distance.setCurrentVolume(now);
        }
    }

    private Notification notification(boolean playing, boolean liked) {
        Notification.Action like = key(liked ? R.drawable.heart : R.drawable.heart_line, "Mi piace", "like");
        Notification.Action previous = key(R.drawable.previous, "Precedente", "previous");
        boolean likeFirst = choices.optBoolean("like");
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
                .addAction(likeFirst ? like : previous)
                .addAction(playing ? key(R.drawable.pause, "Pausa", "pause") : key(R.drawable.play, "Riproduci", "play"))
                .addAction(key(R.drawable.next, "Successivo", "next"))
                .addAction(likeFirst ? previous : like)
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
