package com.flopercin.flopytubem.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.Rect
import android.graphics.RectF
import android.os.Build
import android.widget.RemoteViews
import androidx.annotation.OptIn
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import com.flopercin.flopytubem.MainActivity
import com.flopercin.flopytubem.R
import com.flopercin.flopytubem.core.FlopyRepository
import com.flopercin.flopytubem.core.upgradeThumbUrl
import com.flopercin.flopytubem.player.FlopyPlaybackService
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

class FlopyWidgetProvider : AppWidgetProvider() {

    override fun onUpdate(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetIds: IntArray,
    ) {
        val active = FlopyPlaybackService.activeService
        if (active != null) {
            updateFromPlayer(context, active.activeExoOrNull())
            return
        }
        widgetScope.launch {
            val info = runCatching { FlopyRepository.getStartupResumeInfo() }.getOrNull()
            val track = info?.lastLocal?.track ?: info?.accountRecent
            updateAll(
                context = context,
                title = track?.title ?: context.getString(R.string.app_name),
                artist = track?.artistDisplay() ?: "FlopyTubeM",
                thumbUrl = upgradeThumbUrl(track?.thumbnailUrl, 300),
                isPlaying = false,
            )
        }
    }

    companion object {
        private val widgetScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

        @Volatile
        private var lastThumbUrl: String? = null

        @Volatile
        private var lastBitmap: Bitmap? = null

        @OptIn(UnstableApi::class)
        fun updateFromPlayer(context: Context, player: Player?) {
            if (player == null || player.mediaItemCount == 0) {
                updateAll(
                    context = context,
                    title = context.getString(R.string.app_name),
                    artist = "FlopyTubeM",
                    thumbUrl = null,
                    isPlaying = false,
                )
                return
            }
            val meta = player.mediaMetadata
            val title = meta.title?.toString()?.takeIf { it.isNotBlank() }
                ?: context.getString(R.string.app_name)
            val artist = meta.artist?.toString()?.takeIf { it.isNotBlank() } ?: "FlopyTubeM"
            val thumb = meta.artworkUri?.toString()
            updateAll(
                context = context,
                title = title,
                artist = artist,
                thumbUrl = thumb,
                isPlaying = player.isPlaying,
            )
        }

        fun updateAll(
            context: Context,
            title: String,
            artist: String,
            thumbUrl: String?,
            isPlaying: Boolean,
        ) {
            val mgr = AppWidgetManager.getInstance(context)
            val ids = mgr.getAppWidgetIds(ComponentName(context, FlopyWidgetProvider::class.java))
            if (ids.isEmpty()) return

            val cachedBmp = if (thumbUrl != null && thumbUrl == lastThumbUrl) lastBitmap else null
            pushViews(context, mgr, ids, title, artist, cachedBmp, isPlaying)

            if (thumbUrl != null && thumbUrl != lastThumbUrl) {
                widgetScope.launch {
                    val bmp = loadRoundedBitmap(context, thumbUrl)
                    if (bmp != null) {
                        lastThumbUrl = thumbUrl
                        lastBitmap = bmp
                        pushViews(context, mgr, ids, title, artist, bmp, isPlaying)
                    }
                }
            }
        }

        private fun pushViews(
            context: Context,
            mgr: AppWidgetManager,
            ids: IntArray,
            title: String,
            artist: String,
            bitmap: Bitmap?,
            isPlaying: Boolean,
        ) {
            val views = RemoteViews(context.packageName, R.layout.widget_flopy)
            views.setTextViewText(R.id.widget_title, title)
            views.setTextViewText(R.id.widget_artist, artist)
            views.setImageViewResource(
                R.id.widget_play_pause,
                if (isPlaying) R.drawable.ic_widget_pause else R.drawable.ic_widget_play,
            )
            if (bitmap != null) {
                views.setImageViewBitmap(R.id.widget_art, bitmap)
            } else {
                views.setImageViewResource(R.id.widget_art, R.drawable.ic_app_logo)
            }

            val openIntent = Intent(context, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_NEW_TASK
            }
            val openPending = PendingIntent.getActivity(
                context,
                100,
                openIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            views.setOnClickPendingIntent(R.id.widget_art, openPending)
            views.setOnClickPendingIntent(R.id.widget_meta, openPending)

            views.setOnClickPendingIntent(
                R.id.widget_prev,
                servicePendingIntent(context, 101, FlopyPlaybackService.ACTION_WIDGET_PREV),
            )
            views.setOnClickPendingIntent(
                R.id.widget_play_pause,
                servicePendingIntent(context, 102, FlopyPlaybackService.ACTION_WIDGET_PLAY_PAUSE),
            )
            views.setOnClickPendingIntent(
                R.id.widget_next,
                servicePendingIntent(context, 103, FlopyPlaybackService.ACTION_WIDGET_NEXT),
            )

            mgr.updateAppWidget(ids, views)
        }

        private fun servicePendingIntent(context: Context, reqCode: Int, action: String): PendingIntent {
            val intent = Intent(context, FlopyPlaybackService::class.java).setAction(action)
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                PendingIntent.getForegroundService(context, reqCode, intent, flags)
            } else {
                PendingIntent.getService(context, reqCode, intent, flags)
            }
        }

        private suspend fun loadRoundedBitmap(context: Context, url: String): Bitmap? {
            return runCatching {
                val loader = SingletonImageLoader.get(context)
                val req = ImageRequest.Builder(context)
                    .data(url)
                    .size(168, 168)
                    .allowHardware(false)
                    .build()
                val res = loader.execute(req) as? SuccessResult ?: return null
                val raw = res.image.toBitmap()
                val size = 160
                val out = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
                val canvas = Canvas(out)
                val paint = Paint(Paint.ANTI_ALIAS_FLAG)
                val rect = Rect(0, 0, size, size)
                val rectF = RectF(rect)
                canvas.drawRoundRect(rectF, 28f, 28f, paint)
                paint.xfermode = PorterDuffXfermode(PorterDuff.Mode.SRC_IN)
                canvas.drawBitmap(raw, null, rect, paint)
                out
            }.getOrNull()
        }
    }
}
