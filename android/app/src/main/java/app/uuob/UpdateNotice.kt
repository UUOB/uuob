package app.uuob

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.app.NotificationCompat

/**
 * "Update UUOB to 0.5.4": another of your devices asked this phone to update.
 * Android lets only an app store install it, so this asks you to; a tap opens
 * UUOB in F-Droid (or whichever store answers market links).
 */
object UpdateNotice {
  private const val CHANNEL = "updates"

  fun show(ctx: Context, to: String) {
    val nm = ctx.getSystemService(NotificationManager::class.java)
    nm.createNotificationChannel(NotificationChannel(CHANNEL, "Updates", NotificationManager.IMPORTANCE_DEFAULT))
    val store = Intent(Intent.ACTION_VIEW, Uri.parse("market://details?id=${ctx.packageName}")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    val n = NotificationCompat.Builder(ctx, CHANNEL)
      .setSmallIcon(R.drawable.ic_notify)
      .setContentTitle("Update UUOB to $to")
      .setContentText("Another of your devices asked. Install it in F-Droid.")
      .setContentIntent(PendingIntent.getActivity(ctx, 2, store, PendingIntent.FLAG_IMMUTABLE))
      .setAutoCancel(true)
      .build()
    runCatching { nm.notify(2, n) }
  }
}
