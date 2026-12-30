package io.github.envyforyou.rustifydroid;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Keeps audio decoding and streaming alive while the screen is off or the app is backgrounded. */
public class PlaybackService extends Service {
    public static final String EXTRA_ACTIVE = "active";
    public static final String EXTRA_PLAYING = "playing";
    public static final String EXTRA_TITLE = "title";
    public static final String EXTRA_ARTIST = "artist";
    public static final String EXTRA_POSITION = "position";
    public static final String EXTRA_DURATION = "duration";
    public static final String EXTRA_ARTWORK = "artwork";
    public static final String EXTRA_ARTWORK_URL = "artwork_url";

    public static final String ACTION_ARTWORK = "io.github.envyforyou.rustifydroid.ARTWORK";
    public static final String ACTION_ARTWORK_URL = "io.github.envyforyou.rustifydroid.ARTWORK_URL";
    private static final String ACTION_PLAY = "io.github.envyforyou.rustifydroid.PLAY";
    private static final String ACTION_PAUSE = "io.github.envyforyou.rustifydroid.PAUSE";
    private static final String ACTION_PREVIOUS = "io.github.envyforyou.rustifydroid.PREVIOUS";
    private static final String ACTION_NEXT = "io.github.envyforyou.rustifydroid.NEXT";

    private static final String CHANNEL_ID = "rustify_playback";
    private static final int NOTIFICATION_ID = 101;
    private final Handler mainHandler = new Handler(Looper.getMainLooper());
    // Artwork decoding and network fetches must not block service callbacks on the main thread.
    // A single worker also bounds thread and bitmap allocation pressure during rapid track changes.
    private final ExecutorService artworkExecutor = Executors.newSingleThreadExecutor(r -> {
        Thread thread = new Thread(r, "Rustify-artwork");
        thread.setDaemon(true);
        return thread;
    });
    private PowerManager.WakeLock wakeLock;
    private MediaSession mediaSession;
    private Bitmap albumArt;
    private String currentTitle = "Rustify";
    private String currentArtist = "";
    private boolean currentPlaying;
    private long currentPosition;
    private long currentDuration;
    private boolean foregroundStarted;
    private String notificationTitle;
    private String notificationArtist;
    private boolean notificationPlaying;
    private String metadataTitle;
    private String metadataArtist;
    private long metadataDuration = -1L;
    private Bitmap metadataArt;
    private volatile long artworkRequest;

    @Override
    public void onCreate() {
        super.onCreate();
        ensureChannel();
        PowerManager pm = (PowerManager) getSystemService(Context.POWER_SERVICE);
        if (pm != null) {
            wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Rustify:Playback");
            wakeLock.setReferenceCounted(false);
        }
        mediaSession = new MediaSession(this, "Rustify");
        mediaSession.setFlags(MediaSession.FLAG_HANDLES_MEDIA_BUTTONS | MediaSession.FLAG_HANDLES_TRANSPORT_CONTROLS);
        mediaSession.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { MainActivity.queueMediaCommand(1); }
            @Override public void onPause() { MainActivity.queueMediaCommand(1); }
            @Override public void onSkipToPrevious() { MainActivity.queueMediaCommand(2); }
            @Override public void onSkipToNext() { MainActivity.queueMediaCommand(3); }
        });
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent != null ? intent.getAction() : null;
        if (ACTION_ARTWORK.equals(action)) {
            final long request = ++artworkRequest;
            final byte[] bytes = intent.getByteArrayExtra(EXTRA_ARTWORK);
            artworkExecutor.execute(() -> {
                if (request != artworkRequest) return;
                final Bitmap decoded = decodeArtwork(bytes);
                mainHandler.post(() -> applyArtwork(request, decoded));
            });
            return START_STICKY;
        }
        if (ACTION_ARTWORK_URL.equals(action)) {
            fetchArtwork(intent.getStringExtra(EXTRA_ARTWORK_URL));
            return START_STICKY;
        }
        if (ACTION_PLAY.equals(action) || ACTION_PAUSE.equals(action)) {
            MainActivity.queueMediaCommand(1);
            return START_STICKY;
        }
        if (ACTION_PREVIOUS.equals(action)) {
            MainActivity.queueMediaCommand(2);
            return START_STICKY;
        }
        if (ACTION_NEXT.equals(action)) {
            MainActivity.queueMediaCommand(3);
            return START_STICKY;
        }

        boolean active = intent != null && intent.getBooleanExtra(EXTRA_ACTIVE, false);
        boolean playing = intent != null && intent.getBooleanExtra(EXTRA_PLAYING, false);
        String title = intent != null ? intent.getStringExtra(EXTRA_TITLE) : null;
        String artist = intent != null ? intent.getStringExtra(EXTRA_ARTIST) : null;
        long position = intent != null ? intent.getLongExtra(EXTRA_POSITION, 0L) : 0L;
        long duration = intent != null ? intent.getLongExtra(EXTRA_DURATION, 0L) : 0L;
        if (title == null || title.isEmpty()) title = "Rustify";
        if (artist == null) artist = "";
        currentTitle = title;
        currentArtist = artist;
        currentPlaying = playing;
        currentPosition = position;
        currentDuration = duration;

        if (active) {
            if (wakeLock != null && !wakeLock.isHeld()) {
                if (playing) wakeLock.acquire();
            } else if (!playing) {
                releaseWakeLock();
            }
            updateMediaSession(playing, title, artist, position, duration);
            if (!foregroundStarted) {
                Notification notification = buildNotification(title, artist, playing);
                if (Build.VERSION.SDK_INT >= 29) {
                    startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
                } else {
                    startForeground(NOTIFICATION_ID, notification);
                }
                foregroundStarted = true;
                notificationTitle = title;
                notificationArtist = artist;
                notificationPlaying = playing;
            } else if (!title.equals(notificationTitle)
                || !artist.equals(notificationArtist)
                || playing != notificationPlaying) {
                NotificationManager nm = (NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
                if (nm != null) nm.notify(NOTIFICATION_ID, buildNotification(title, artist, playing));
                notificationTitle = title;
                notificationArtist = artist;
                notificationPlaying = playing;
            }
            return START_STICKY;
        }
        releaseWakeLock();
        if (mediaSession != null) mediaSession.setActive(false);
        stopForeground(true);
        foregroundStarted = false;
        stopSelf();
        return START_NOT_STICKY;
    }

    @Override
    public void onDestroy() {
        artworkRequest++;
        MainActivity.clearPlaybackServiceStarted();
        releaseWakeLock();
        if (mediaSession != null) {
            mediaSession.setActive(false);
            mediaSession.release();
            mediaSession = null;
        }
        artworkExecutor.shutdownNow();
        if (albumArt != null) {
            albumArt.recycle();
            albumArt = null;
        }
        metadataArt = null;
        foregroundStarted = false;
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private void releaseWakeLock() {
        if (wakeLock != null && wakeLock.isHeld()) {
            wakeLock.release();
        }
    }

    private void ensureChannel() {
        if (Build.VERSION.SDK_INT >= 26) {
            NotificationManager nm = (NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
            if (nm != null && nm.getNotificationChannel(CHANNEL_ID) == null) {
                NotificationChannel channel = new NotificationChannel(
                    CHANNEL_ID,
                    "Playback",
                    NotificationManager.IMPORTANCE_LOW
                );
                channel.setShowBadge(false);
                nm.createNotificationChannel(channel);
            }
        }
    }

    @SuppressWarnings("deprecation")
    private void updateMediaSession(boolean playing, String title, String artist, long position, long duration) {
        if (mediaSession == null) return;
        long safeDuration = Math.max(0L, duration);
        if (!title.equals(metadataTitle)
            || !artist.equals(metadataArtist)
            || safeDuration != metadataDuration
            || albumArt != metadataArt) {
            MediaMetadata.Builder metadata = new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, safeDuration);
            if (albumArt != null) {
                metadata.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, albumArt);
                metadata.putBitmap(MediaMetadata.METADATA_KEY_ART, albumArt);
            }
            mediaSession.setMetadata(metadata.build());
            metadataTitle = title;
            metadataArtist = artist;
            metadataDuration = safeDuration;
            metadataArt = albumArt;
        }
        long actions = PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE
            | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_SKIP_TO_NEXT;
        mediaSession.setPlaybackState(new PlaybackState.Builder()
            .setActions(actions)
            .setState(playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED,
                Math.max(0L, position), playing ? 1f : 0f)
            .build());
        mediaSession.setActive(true);
    }

    private Bitmap decodeArtwork(byte[] bytes) {
        if (bytes == null || bytes.length == 0 || bytes.length > 8 * 1024 * 1024) {
            return null;
        }
        BitmapFactory.Options bounds = new BitmapFactory.Options();
        bounds.inJustDecodeBounds = true;
        BitmapFactory.decodeByteArray(bytes, 0, bytes.length, bounds);
        int longest = Math.max(bounds.outWidth, bounds.outHeight);
        if (longest <= 0) {
            return null;
        }
        int sample = 1;
        while (longest / sample > 512) sample *= 2;
        BitmapFactory.Options opts = new BitmapFactory.Options();
        opts.inSampleSize = sample;
        opts.inPreferredConfig = Bitmap.Config.ARGB_8888;
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.length, opts);
    }

    private void applyArtwork(long request, Bitmap decoded) {
        if (request != artworkRequest) {
            if (decoded != null) decoded.recycle();
            return;
        }
        Bitmap previous = albumArt;
        albumArt = decoded;
        if (previous != null && previous != decoded) previous.recycle();
        updateMediaSession(currentPlaying, currentTitle, currentArtist, currentPosition, currentDuration);
        NotificationManager nm = (NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
        if (nm != null && mediaSession != null && mediaSession.isActive()) {
            nm.notify(NOTIFICATION_ID, buildNotification(currentTitle, currentArtist, currentPlaying));
        }
    }

    private void fetchArtwork(String address) {
        if (address == null) return;
        final long request = ++artworkRequest;
        artworkExecutor.execute(() -> {
            if (request != artworkRequest) return;
            HttpURLConnection connection = null;
            try {
                URL url = new URL(address);
                String host = url.getHost();
                if (!"https".equalsIgnoreCase(url.getProtocol())
                    || !("i.scdn.co".equalsIgnoreCase(host)
                        || "image-cdn-ak.spotifycdn.com".equalsIgnoreCase(host)
                        || "image-cdn-fa.spotifycdn.com".equalsIgnoreCase(host))) return;
                connection = (HttpURLConnection) url.openConnection();
                connection.setConnectTimeout(5000);
                connection.setReadTimeout(5000);
                connection.setInstanceFollowRedirects(false);
                if (connection.getResponseCode() != HttpURLConnection.HTTP_OK) return;
                try (InputStream in = connection.getInputStream(); ByteArrayOutputStream out = new ByteArrayOutputStream()) {
                    byte[] block = new byte[8192];
                    int size = 0;
                    int read;
                    while ((read = in.read(block)) != -1) {
                        size += read;
                        if (size > 8 * 1024 * 1024) return;
                        out.write(block, 0, read);
                    }
                    byte[] data = out.toByteArray();
                    if (request != artworkRequest) return;
                    Bitmap decoded = decodeArtwork(data);
                    mainHandler.post(() -> {
                        applyArtwork(request, decoded);
                    });
                }
            } catch (Exception ignored) {
            } finally {
                if (connection != null) connection.disconnect();
            }
        });
    }

    private PendingIntent actionIntent(String action, int requestCode) {
        Intent intent = new Intent(this, PlaybackService.class).setAction(action);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= 23) flags |= PendingIntent.FLAG_IMMUTABLE;
        return PendingIntent.getService(this, requestCode, intent, flags);
    }

    private Notification buildNotification(String title, String artist, boolean playing) {
        Intent open = new Intent(this, MainActivity.class);
        open.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        int piFlags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= 23) {
            piFlags |= PendingIntent.FLAG_IMMUTABLE;
        }
        PendingIntent pi = PendingIntent.getActivity(this, 0, open, piFlags);

        Notification.Builder builder = Build.VERSION.SDK_INT >= 26
            ? new Notification.Builder(this, CHANNEL_ID)
            : new Notification.Builder(this);
        builder
            .setContentTitle(title)
            .setContentText(artist)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentIntent(pi)
            .setCategory(Notification.CATEGORY_TRANSPORT)
            .setOnlyAlertOnce(true)
            .setOngoing(playing)
            .addAction(new Notification.Action.Builder(android.R.drawable.ic_media_previous, "Previous", actionIntent(ACTION_PREVIOUS, 1)).build())
            .addAction(new Notification.Action.Builder(
                playing ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play,
                playing ? "Pause" : "Play", actionIntent(playing ? ACTION_PAUSE : ACTION_PLAY, 2)).build())
            .addAction(new Notification.Action.Builder(android.R.drawable.ic_media_next, "Next", actionIntent(ACTION_NEXT, 3)).build());
        if (albumArt != null) builder.setLargeIcon(albumArt);
        if (Build.VERSION.SDK_INT >= 21) {
            builder.setVisibility(Notification.VISIBILITY_PUBLIC);
            builder.setStyle(new Notification.MediaStyle()
                .setMediaSession(mediaSession.getSessionToken())
                .setShowActionsInCompactView(0, 1, 2));
        }
        return builder.build();
    }
}
