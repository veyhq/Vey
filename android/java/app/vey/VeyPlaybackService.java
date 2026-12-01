package app.vey;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.media.session.MediaSession;
import android.os.Build;
import android.os.IBinder;
import android.app.NativeActivity;

/**
 * Keeps the Rust-owned playback process eligible for background audio.
 * MediaSession remains in VeyBridge; this service only publishes its token
 * and forwards notification actions to VeyBridge's existing Rust-polled queue.
 */
public final class VeyPlaybackService extends Service {
    public static final String ACTION_UPDATE = "app.vey.action.UPDATE_PLAYBACK";
    private static final String ACTION_CONTROL = "app.vey.action.MEDIA_CONTROL";
    private static final String EXTRA_CONTROL = "control";
    public static final String EXTRA_TITLE = "title";
    public static final String EXTRA_ARTIST = "artist";
    public static final String EXTRA_ALBUM = "album";
    public static final String EXTRA_DURATION = "duration";
    public static final String EXTRA_POSITION = "position";
    public static final String EXTRA_PLAYING = "playing";
    public static final String EXTRA_SESSION_TOKEN = "sessionToken";

    private static final String CHANNEL_ID = "vey_playback";
    private static final int NOTIFICATION_ID = 4103;

    @Override public void onCreate() {
        super.onCreate();
        createNotificationChannel();
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent == null) {
            stopSelfResult(startId);
            return START_NOT_STICKY;
        }
        if (ACTION_CONTROL.equals(intent.getAction())) {
            String control = intent.getStringExtra(EXTRA_CONTROL);
            VeyBridge.postMediaAction(control, intent.getLongExtra(EXTRA_POSITION, 0));
            return START_NOT_STICKY;
        }
        if (!ACTION_UPDATE.equals(intent.getAction())) {
            stopSelfResult(startId);
            return START_NOT_STICKY;
        }

        String title = nonEmpty(intent.getStringExtra(EXTRA_TITLE), "Vey");
        String artist = nonEmpty(intent.getStringExtra(EXTRA_ARTIST), "");
        boolean playing = intent.getBooleanExtra(EXTRA_PLAYING, false);
        MediaSession.Token token = sessionToken(intent);
        Notification notification = buildNotification(title, artist, token, playing);
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(NOTIFICATION_ID, notification,
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
            } else {
                startForeground(NOTIFICATION_ID, notification);
            }
        } catch (RuntimeException error) {
            android.util.Log.e("VeyPlaybackService", "Could not promote playback service", error);
            stopSelfResult(startId);
        }
        return START_NOT_STICKY;
    }

    @SuppressWarnings("deprecation")
    private static MediaSession.Token sessionToken(Intent intent) {
        return (MediaSession.Token) intent.getParcelableExtra(EXTRA_SESSION_TOKEN);
    }

    private Notification buildNotification(String title, String artist, MediaSession.Token token, boolean playing) {
        Intent open = new Intent(this, NativeActivity.class);
        open.setPackage(getPackageName());
        open.setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        PendingIntent content = PendingIntent.getActivity(this, 4103, open,
            PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);

        Notification.Builder builder = new Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle(title)
            .setContentText(artist)
            .setContentIntent(content)
            .setCategory(Notification.CATEGORY_TRANSPORT)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setOnlyAlertOnce(true)
            .setOngoing(true)
            .addAction(action(android.R.drawable.ic_media_previous, "Previous", "previous", 0))
            .addAction(action(playing ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play,
                playing ? "Pause" : "Play", playing ? "pause" : "play", 0))
            .addAction(action(android.R.drawable.ic_media_next, "Next", "next", 0));

        if (token != null) {
            builder.setStyle(new Notification.MediaStyle()
                .setMediaSession(token)
                .setShowActionsInCompactView(0, 1, 2));
        }
        return builder.build();
    }

    private Notification.Action action(int icon, String label, String control, long position) {
        Intent intent = new Intent(this, VeyPlaybackService.class)
            .setAction(ACTION_CONTROL)
            .putExtra(EXTRA_CONTROL, control)
            .putExtra(EXTRA_POSITION, position);
        PendingIntent pending = PendingIntent.getService(this,
            4110 + control.hashCode(), intent,
            PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Action.Builder(icon, label, pending).build();
    }

    private void createNotificationChannel() {
        if (Build.VERSION.SDK_INT < 26) return;
        NotificationChannel channel = new NotificationChannel(CHANNEL_ID,
            "Vey playback", NotificationManager.IMPORTANCE_LOW);
        channel.setDescription("Playback controls and current track");
        channel.setShowBadge(false);
        NotificationManager manager = getSystemService(NotificationManager.class);
        if (manager != null) manager.createNotificationChannel(channel);
    }

    private static String nonEmpty(String value, String fallback) {
        return value == null || value.isEmpty() ? fallback : value;
    }

    @Override public IBinder onBind(Intent intent) {
        return null;
    }
}
