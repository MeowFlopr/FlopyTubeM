package com.flopercin.flopytubem.player

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.audiofx.BassBoost
import android.media.audiofx.Equalizer
import android.media.audiofx.LoudnessEnhancer
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import androidx.annotation.OptIn
import androidx.core.app.NotificationCompat
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import androidx.media3.common.util.UnstableApi
import androidx.media3.database.StandaloneDatabaseProvider
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.ResolvingDataSource
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.LeastRecentlyUsedCacheEvictor
import androidx.media3.datasource.cache.SimpleCache
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.flopercin.flopytubem.MainActivity
import com.flopercin.flopytubem.R
import com.flopercin.flopytubem.core.AudioQuality
import com.flopercin.flopytubem.core.CacheAudioMode
import com.flopercin.flopytubem.core.EqSettings
import com.flopercin.flopytubem.core.FlopyRepository
import com.flopercin.flopytubem.core.ResolvedStream
import com.flopercin.flopytubem.core.upgradeThumbUrl
import com.flopercin.flopytubem.widget.FlopyWidgetProvider
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin

@OptIn(UnstableApi::class)
class FlopyPlaybackService : MediaSessionService() {

    private class ManagedPlayer(
        val silenceProcessor: FlopySilenceTrimProcessor,
        val spatialProcessor: FlopySpatialReverbProcessor,
        val exo: ExoPlayer,
    ) {
        var loudnessEnhancer: LoudnessEnhancer? = null
        var equalizer: Equalizer? = null
        var bassBoost: BassBoost? = null
        var baseTargetVolume: Float = 1f
        var fadeMultiplier: Float = 1f

        fun releaseEffects() {
            loudnessEnhancer?.release()
            loudnessEnhancer = null
            equalizer?.release()
            equalizer = null
            bassBoost?.release()
            bassBoost = null
        }
    }

    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private lateinit var playerA: ManagedPlayer
    private lateinit var playerB: ManagedPlayer
    private lateinit var activeManaged: ManagedPlayer
    private lateinit var standbyManaged: ManagedPlayer
    private var mediaSession: MediaSession? = null
    private var simpleCache: SimpleCache? = null
    private var dbProvider: StandaloneDatabaseProvider? = null
    private var monitorJob: Job? = null
    private var crossfadeJob: Job? = null
    private var isSwitchingCrossfade: Boolean = false

    private val musicAudioAttributes = AudioAttributes.Builder()
        .setUsage(C.USAGE_MEDIA)
        .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
        .build()

    override fun onCreate() {
        super.onCreate()
        val cacheDir = File(cacheDir, "media3_audio")
        if (!cacheDir.exists()) cacheDir.mkdirs()

        val maxMb = currentPrefsCacheMaxMb.coerceAtLeast(64)
        val evictor = LeastRecentlyUsedCacheEvictor(maxMb.toLong() * 1024L * 1024L)
        val provider = StandaloneDatabaseProvider(this)
        dbProvider = provider
        val cache = SimpleCache(cacheDir, evictor, provider)
        simpleCache = cache
        activeSimpleCache = cache

        val httpFactory = DefaultHttpDataSource.Factory()
            .setAllowCrossProtocolRedirects(true)
            .setConnectTimeoutMs(15_000)
            .setReadTimeoutMs(25_000)

        val defaultUpstream = DefaultDataSource.Factory(this, httpFactory)

        val resolvingFactory = ResolvingDataSource.Factory(defaultUpstream) { dataSpec: DataSpec ->
            val uri = dataSpec.uri
            if (uri.scheme == "flopy") {
                val videoId = uri.lastPathSegment.orEmpty()
                val localPath = runCatching {
                    runBlocking { FlopyRepository.getDownloadedTrackPath(videoId) }
                }.getOrNull()

                if (!localPath.isNullOrBlank() && File(localPath).exists()) {
                    return@Factory dataSpec.buildUpon()
                        .setUri(Uri.fromFile(File(localPath)))
                        .build()
                }

                val resolved = runBlocking {
                    FlopyRepository.resolveAudioStream(
                        videoId = videoId,
                        quality = currentAudioQuality,
                        forceRefresh = false,
                    )
                }
                resolvedStreams[videoId] = resolved
                onStreamResolved?.invoke(resolved)

                val headers = buildMap {
                    put("User-Agent", resolved.userAgent)
                    resolved.origin?.takeIf(String::isNotBlank)?.let { put("Origin", it) }
                    resolved.referer?.takeIf(String::isNotBlank)?.let { put("Referer", it) }
                }
                return@Factory dataSpec.buildUpon()
                    .setUri(Uri.parse(resolved.url))
                    .setHttpRequestHeaders(headers)
                    .build()
            }
            dataSpec
        }

        val cacheDataSourceFactory = CacheDataSource.Factory()
            .setCache(cache)
            .setUpstreamDataSourceFactory(resolvingFactory)
            .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)

        val conditionalFactory = DataSource.Factory {
            val base = cacheDataSourceFactory.createDataSource()
            ConditionalCacheDataSource(base, resolvingFactory)
        }

        playerA = createManagedPlayer(conditionalFactory, handleAudioFocus = true)
        playerB = createManagedPlayer(conditionalFactory, handleAudioFocus = false)
        activeManaged = playerA
        standbyManaged = playerB

        activeService = this
        applyEqSettingsInternal()
        startCrossfadeMonitor()

        val launchIntent = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        mediaSession = MediaSession.Builder(this, activeManaged.exo)
            .setSessionActivity(launchIntent)
            .build()
    }

    private fun createManagedPlayer(
        mediaDataSourceFactory: DataSource.Factory,
        handleAudioFocus: Boolean,
    ): ManagedPlayer {
        val silenceProcessor = FlopySilenceTrimProcessor().apply {
            gaplessEnabled = currentGaplessEnabled
        }
        val spatialProcessor = FlopySpatialReverbProcessor()

        val renderersFactory = object : DefaultRenderersFactory(this) {
            override fun buildAudioSink(
                context: Context,
                enableFloatOutput: Boolean,
                enableAudioTrackPlaybackParams: Boolean,
            ): AudioSink {
                return DefaultAudioSink.Builder(context)
                    .setEnableFloatOutput(enableFloatOutput)
                    .setEnableAudioTrackPlaybackParams(enableAudioTrackPlaybackParams)
                    .setAudioProcessors(arrayOf(silenceProcessor, spatialProcessor))
                    .build()
            }
        }

        val loadErrorPolicy = object : DefaultLoadErrorHandlingPolicy(10) {
            override fun getMinimumLoadableRetryCount(dataType: Int): Int = 10

            override fun getRetryDelayMsFor(loadErrorInfo: LoadErrorHandlingPolicy.LoadErrorInfo): Long {
                val base = (loadErrorInfo.errorCount.coerceAtLeast(1) * 1_500L).coerceAtMost(8_000L)
                return if (loadErrorInfo.errorCount <= 10) base else C.TIME_UNSET
            }
        }

        val exo = ExoPlayer.Builder(this, renderersFactory)
            .setMediaSourceFactory(
                DefaultMediaSourceFactory(mediaDataSourceFactory)
                    .setLoadErrorHandlingPolicy(loadErrorPolicy),
            )
            .setAudioAttributes(musicAudioAttributes, handleAudioFocus)
            .setHandleAudioBecomingNoisy(true)
            .build()

        val managed = ManagedPlayer(silenceProcessor, spatialProcessor, exo)
        exo.addListener(object : Player.Listener {
            override fun onAudioSessionIdChanged(audioSessionId: Int) {
                recreateAudioEffects(managed, audioSessionId)
                applyLoudnessForCurrent(managed)
                applyEffectsToPlayer(managed)
            }

            override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
                applyLoudnessForCurrent(managed)
                if (managed === activeManaged) {
                    FlopyWidgetProvider.updateFromPlayer(this@FlopyPlaybackService, exo)
                }
            }

            override fun onIsPlayingChanged(isPlaying: Boolean) {
                if (managed === activeManaged) {
                    FlopyWidgetProvider.updateFromPlayer(this@FlopyPlaybackService, exo)
                }
            }

            override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
                if (!isSwitchingCrossfade && managed === activeManaged && !playWhenReady) {
                    cancelActiveCrossfade()
                }
            }

            override fun onPositionDiscontinuity(
                oldPosition: Player.PositionInfo,
                newPosition: Player.PositionInfo,
                reason: Int,
            ) {
                if (!isSwitchingCrossfade && managed === activeManaged &&
                    (reason == Player.DISCONTINUITY_REASON_SEEK || reason == Player.DISCONTINUITY_REASON_SEEK_ADJUSTMENT)
                ) {
                    cancelActiveCrossfade()
                }
            }

            override fun onTimelineChanged(timeline: Timeline, reason: Int) {
                if (!isSwitchingCrossfade && managed === activeManaged &&
                    reason == Player.TIMELINE_CHANGE_REASON_PLAYLIST_CHANGED
                ) {
                    cancelActiveCrossfade()
                }
            }
        })
        return managed
    }

    private fun startCrossfadeMonitor() {
        monitorJob?.cancel()
        monitorJob = serviceScope.launch {
            while (isActive) {
                delay(150L)
                val cfSecs = currentCrossfadeSeconds
                if (cfSecs < 2 || crossfadeJob != null || sleepAfterTrackEnabled) {
                    continue
                }
                val active = activeManaged
                val exo = active.exo
                if (!exo.isPlaying || exo.repeatMode == Player.REPEAT_MODE_ONE) {
                    continue
                }
                val dur = exo.duration
                if (dur <= 0L) continue
                val cfMs = cfSecs * 1000L
                if (dur <= cfMs + 3_000L) continue
                val remaining = dur - exo.currentPosition
                if (remaining in 1L..cfMs) {
                    val nextIdx = exo.nextMediaItemIndex
                    if (nextIdx != C.INDEX_UNSET && nextIdx in 0 until exo.mediaItemCount) {
                        beginCrossfade(nextIdx, cfMs)
                    }
                }
            }
        }
    }

    private fun beginCrossfade(nextIdx: Int, crossfadeMs: Long) {
        val outgoing = activeManaged
        val incoming = standbyManaged
        val outExo = outgoing.exo
        val inExo = incoming.exo
        val count = outExo.mediaItemCount
        if (nextIdx !in 0 until count) return

        val items = (0 until count).map { outExo.getMediaItemAt(it) }
        isSwitchingCrossfade = true
        try {
            inExo.stop()
            inExo.clearMediaItems()
            inExo.setMediaItems(items, nextIdx, 0L)
            inExo.shuffleModeEnabled = outExo.shuffleModeEnabled
            inExo.repeatMode = outExo.repeatMode

            // Transfer audio focus to incoming player before starting it so outgoing isn't paused.
            outExo.setAudioAttributes(musicAudioAttributes, false)
            inExo.setAudioAttributes(musicAudioAttributes, true)

            incoming.fadeMultiplier = 0f
            applyEffectsToPlayer(incoming)
            applyLoudnessForCurrent(incoming)
            applyPlayerVolume(incoming)

            inExo.prepare()
            inExo.play()

            activeManaged = incoming
            standbyManaged = outgoing
            mediaSession?.setPlayer(inExo)
        } finally {
            isSwitchingCrossfade = false
        }

        crossfadeJob?.cancel()
        crossfadeJob = serviceScope.launch {
            val startWall = SystemClock.elapsedRealtime()
            while (isActive) {
                val elapsed = (SystemClock.elapsedRealtime() - startWall).coerceAtLeast(0L)
                val t = (elapsed.toFloat() / crossfadeMs.toFloat()).coerceIn(0f, 1f)
                val outGain = cos(t * (PI / 2.0)).toFloat()
                val inGain = sin(t * (PI / 2.0)).toFloat()
                outgoing.fadeMultiplier = outGain
                incoming.fadeMultiplier = inGain
                applyPlayerVolume(outgoing)
                applyPlayerVolume(incoming)
                if (t >= 1f || !outExo.isPlaying) {
                    break
                }
                delay(50L)
            }
            outExo.stop()
            outExo.clearMediaItems()
            outgoing.fadeMultiplier = 1f
            incoming.fadeMultiplier = 1f
            applyPlayerVolume(incoming)
            crossfadeJob = null
        }
    }

    private fun cancelActiveCrossfade() {
        val hadCrossfade = crossfadeJob != null
        crossfadeJob?.cancel()
        crossfadeJob = null
        if (hadCrossfade) {
            standbyManaged.exo.stop()
            standbyManaged.exo.clearMediaItems()
            standbyManaged.fadeMultiplier = 1f
            activeManaged.fadeMultiplier = 1f
            applyPlayerVolume(activeManaged)
        }
    }

    private fun recreateAudioEffects(managed: ManagedPlayer, sessionId: Int) {
        managed.releaseEffects()
        if (sessionId != C.AUDIO_SESSION_ID_UNSET && sessionId > 0) {
            runCatching { managed.loudnessEnhancer = LoudnessEnhancer(sessionId) }
            runCatching { managed.equalizer = Equalizer(0, sessionId) }
            runCatching { managed.bassBoost = BassBoost(0, sessionId) }
        }
    }

    fun applyEqSettingsInternal() {
        val gapless = currentGaplessEnabled
        playerA.silenceProcessor.gaplessEnabled = gapless
        playerB.silenceProcessor.gaplessEnabled = gapless
        applyEffectsToPlayer(playerA)
        applyEffectsToPlayer(playerB)
    }

    private fun applyEffectsToPlayer(managed: ManagedPlayer) {
        val eq = currentEqSettings
        managed.spatialProcessor.update(eq.enabled, eq.reverbAmount, eq.spatialWidth)
        val spd = eq.speed.coerceIn(0.5f, 2.0f)
        runCatching { managed.exo.setPlaybackParameters(PlaybackParameters(spd, 1f)) }

        runCatching {
            val eqFx = managed.equalizer
            if (eqFx != null) {
                eqFx.enabled = eq.enabled
                if (eq.enabled) {
                    val range = eqFx.bandLevelRange
                    val minLv = range[0].toInt()
                    val maxLv = range[1].toInt()
                    val bands = eqFx.numberOfBands.toInt()
                    for (b in 0 until bands) {
                        val mappedIdx = ((b.toFloat() / bands.coerceAtLeast(1)) * eq.bandsDb.size)
                            .toInt()
                            .coerceIn(0, eq.bandsDb.lastIndex.coerceAtLeast(0))
                        val db = eq.bandsDb.getOrElse(mappedIdx) { 0f }
                        val mb = (db * 100f).roundToInt().coerceIn(minLv, maxLv).toShort()
                        eqFx.setBandLevel(b.toShort(), mb)
                    }
                }
            }
        }
        runCatching {
            val bb = managed.bassBoost
            if (bb != null) {
                val active = eq.enabled && eq.bassBoost > 0.02f
                bb.enabled = active
                if (active && bb.strengthSupported) {
                    val str = (eq.bassBoost.coerceIn(0f, 1f) * 1000f).roundToInt().toShort()
                    bb.setStrength(str)
                }
            }
        }
    }

    private fun applyLoudnessForCurrent(managed: ManagedPlayer) {
        val vid = managed.exo.currentMediaItem?.mediaId
        val stream = vid?.let { resolvedStreams[it] }
        if (!volumeNormalizationEnabled || stream?.loudnessDb == null) {
            managed.loudnessEnhancer?.enabled = false
            managed.baseTargetVolume = 1f
            applyPlayerVolume(managed)
            return
        }
        val db = stream.loudnessDb
        if (db < 0.0) {
            val gainMb = ((-db) * 100.0).roundToInt().coerceIn(0, 1000)
            runCatching {
                managed.loudnessEnhancer?.setTargetGain(gainMb)
                managed.loudnessEnhancer?.enabled = true
            }
            managed.baseTargetVolume = 1f
        } else {
            managed.loudnessEnhancer?.enabled = false
            managed.baseTargetVolume = 10.0.pow(-db / 20.0).toFloat().coerceIn(0.25f, 1f)
        }
        applyPlayerVolume(managed)
    }

    private fun applyPlayerVolume(managed: ManagedPlayer) {
        managed.exo.volume = (managed.baseTargetVolume * managed.fadeMultiplier).coerceIn(0f, 1f)
    }

    fun activeExoOrNull(): ExoPlayer? =
        if (::activeManaged.isInitialized) activeManaged.exo else null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val result = super.onStartCommand(intent, flags, startId)
        when (intent?.action) {
            ACTION_WIDGET_PLAY_PAUSE, ACTION_WIDGET_NEXT, ACTION_WIDGET_PREV -> {
                handleWidgetCommand(intent.action!!)
            }
        }
        return result
    }

    private fun ensureForegroundBootNotification() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val nm = getSystemService(NotificationManager::class.java) ?: return
        if (nm.getNotificationChannel(WIDGET_CHANNEL_ID) == null) {
            nm.createNotificationChannel(
                NotificationChannel(
                    WIDGET_CHANNEL_ID,
                    getString(R.string.app_name),
                    NotificationManager.IMPORTANCE_LOW,
                ),
            )
        }
        val notif: Notification = NotificationCompat.Builder(this, WIDGET_CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_app_logo)
            .setContentTitle(getString(R.string.app_name))
            .setOngoing(true)
            .build()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(WIDGET_NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        } else {
            startForeground(WIDGET_NOTIF_ID, notif)
        }
    }

    private fun handleWidgetCommand(action: String) {
        val exo = activeManaged.exo
        if (exo.mediaItemCount > 0) {
            when (action) {
                ACTION_WIDGET_PLAY_PAUSE -> {
                    if (exo.isPlaying) {
                        exo.pause()
                    } else {
                        if (exo.playbackState == Player.STATE_ENDED) exo.seekTo(0L)
                        exo.play()
                    }
                }
                ACTION_WIDGET_NEXT -> if (exo.hasNextMediaItem()) {
                    exo.seekToNextMediaItem()
                    exo.play()
                }
                ACTION_WIDGET_PREV -> {
                    if (exo.currentPosition > 3500L) {
                        exo.seekTo(0L)
                    } else if (exo.hasPreviousMediaItem()) {
                        exo.seekToPreviousMediaItem()
                        exo.play()
                    } else {
                        exo.seekTo(0L)
                    }
                }
            }
            FlopyWidgetProvider.updateFromPlayer(this, exo)
            return
        }

        // Service cold-started from widget while stopped: enter foreground immediately and resume last track.
        ensureForegroundBootNotification()
        serviceScope.launch {
            val info = runCatching { FlopyRepository.getStartupResumeInfo() }.getOrNull()
            val lastLocal = info?.lastLocal
            val track = lastLocal?.track ?: info?.accountRecent ?: return@launch
            val resumePos = if (lastLocal != null) lastLocal.positionMs else 0L
            val thumb = upgradeThumbUrl(track.thumbnailUrl)?.let { Uri.parse(it) }
            val metadata = MediaMetadata.Builder()
                .setTitle(track.title)
                .setArtist(track.artistDisplay())
                .setAlbumTitle(track.album?.name)
                .setArtworkUri(thumb)
                .build()
            val item = MediaItem.Builder()
                .setMediaId(track.id)
                .setUri("flopy://track/${track.id}")
                .setMediaMetadata(metadata)
                .build()
            exo.setMediaItem(item, resumePos)
            exo.prepare()
            exo.play()
            FlopyWidgetProvider.updateFromPlayer(this@FlopyPlaybackService, exo)
        }
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = mediaSession

    override fun onTaskRemoved(rootIntent: Intent?) {
        val exo = activeManaged.exo
        if (!exo.playWhenReady || exo.mediaItemCount == 0) {
            stopSelf()
        }
    }

    override fun onDestroy() {
        if (activeService === this) {
            activeService = null
        }
        monitorJob?.cancel()
        crossfadeJob?.cancel()
        serviceScope.cancel()
        playerA.releaseEffects()
        playerB.releaseEffects()
        mediaSession?.release()
        mediaSession = null
        playerA.exo.release()
        playerB.exo.release()
        runCatching { simpleCache?.release() }
        simpleCache = null
        activeSimpleCache = null
        dbProvider?.close()
        dbProvider = null
        super.onDestroy()
    }

    private class ConditionalCacheDataSource(
        private val cachedSource: DataSource,
        private val directFactory: DataSource.Factory,
    ) : DataSource {
        private var active: DataSource = cachedSource

        override fun addTransferListener(transferListener: androidx.media3.datasource.TransferListener) {
            cachedSource.addTransferListener(transferListener)
        }

        override fun open(dataSpec: DataSpec): Long {
            val uri = dataSpec.uri
            val videoId = uri.lastPathSegment.orEmpty()
            val shouldCache = when (cacheAudioMode) {
                CacheAudioMode.ALL -> true
                CacheAudioMode.LIKED_ONLY -> likedTrackIds.contains(videoId)
                CacheAudioMode.OFF -> false
            }
            active = if (shouldCache && uri.scheme == "flopy") {
                cachedSource
            } else {
                directFactory.createDataSource()
            }
            return try {
                active.open(dataSpec)
            } catch (t: Throwable) {
                Log.e("FlopyPlaybackService", "DataSource open failed for $uri", t)
                throw t
            }
        }

        override fun read(buffer: ByteArray, offset: Int, length: Int): Int =
            active.read(buffer, offset, length)

        override fun getUri(): Uri? = active.uri

        override fun getResponseHeaders(): Map<String, List<String>> = active.responseHeaders

        override fun close() {
            active.close()
        }
    }

    companion object {
        const val ACTION_WIDGET_PLAY_PAUSE = "com.flopercin.flopytubem.WIDGET_PLAY_PAUSE"
        const val ACTION_WIDGET_NEXT = "com.flopercin.flopytubem.WIDGET_NEXT"
        const val ACTION_WIDGET_PREV = "com.flopercin.flopytubem.WIDGET_PREV"
        private const val WIDGET_CHANNEL_ID = "flopy_widget_playback"
        private const val WIDGET_NOTIF_ID = 9901

        @Volatile
        var currentAudioQuality: AudioQuality = AudioQuality.HIGH

        @Volatile
        var volumeNormalizationEnabled: Boolean = true

        @Volatile
        var currentCrossfadeSeconds: Int = 0

        @Volatile
        var currentGaplessEnabled: Boolean = true

        @Volatile
        var sleepAfterTrackEnabled: Boolean = false

        @Volatile
        var cacheAudioMode: CacheAudioMode = CacheAudioMode.OFF

        @Volatile
        var currentPrefsCacheMaxMb: Int = 512

        @Volatile
        var likedTrackIds: Set<String> = emptySet()

        @Volatile
        var onStreamResolved: ((ResolvedStream) -> Unit)? = null

        @Volatile
        var activeSimpleCache: SimpleCache? = null

        @Volatile
        var currentEqSettings: EqSettings = EqSettings()

        @Volatile
        var activeService: FlopyPlaybackService? = null

        fun updateEqSettings(eq: EqSettings) {
            currentEqSettings = eq
            activeService?.let { svc ->
                Handler(Looper.getMainLooper()).post { svc.applyEqSettingsInternal() }
            }
        }

        fun updatePlaybackFeatures(crossfadeSeconds: Int, gaplessEnabled: Boolean) {
            currentCrossfadeSeconds = if (crossfadeSeconds <= 0) 0 else crossfadeSeconds.coerceIn(2, 8)
            currentGaplessEnabled = gaplessEnabled
            activeService?.let { svc ->
                Handler(Looper.getMainLooper()).post { svc.applyEqSettingsInternal() }
            }
        }

        val resolvedStreams = ConcurrentHashMap<String, ResolvedStream>()
    }
}
