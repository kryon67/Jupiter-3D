package app.real.studio;

import android.app.*;
import android.content.Intent;
import android.os.*;

/** Keeps the phone from putting Jupiter 3D to sleep while an AI builds, and says so in a notification. */
public final class Stay extends Service {
    private PowerManager.WakeLock lock;
    @Override public IBinder onBind(Intent i) { return null; }
    @Override public int onStartCommand(Intent i, int flags, int id) {
        try {
        getSystemService(NotificationManager.class).createNotificationChannel(new NotificationChannel("ai", "Building in the background", NotificationManager.IMPORTANCE_LOW));
        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
        startForeground(1, new Notification.Builder(this, "ai").setSmallIcon(android.R.drawable.ic_menu_edit).setContentTitle("Jupiter 3D is ready to build").setContentText("Your AI can keep building. Tap to open Jupiter 3D.").setContentIntent(open).setOngoing(true).build());
        if (lock == null) { lock = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "real:ai"); lock.acquire(6 * 3600_000L); }
        } catch (IllegalStateException | SecurityException denied) {
            android.util.Log.w("Jupiter 3D", "Background service unavailable", denied);
            stopSelf();
        }
        return START_NOT_STICKY;
    }
    @Override public void onTaskRemoved(Intent i) { stopSelf(); }
    @Override public void onDestroy() { if (lock != null && lock.isHeld()) lock.release(); super.onDestroy(); }
}
