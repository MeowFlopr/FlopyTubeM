package com.flopercin.flopytubem.player

import android.content.ComponentName
import android.content.Context
import android.net.Uri
import android.os.SystemClock
import androidx.core.content.ContextCompat
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.flopercin.flopytubem.core.FlopyRepository
import com.flopercin.flopytubem.core.PlaybackProgress
import com.flopercin.flopytubem.core.PlaybackStatus
import com.flopercin.flopytubem.core.PlaybackUiState
import com.flopercin.flopytubem.core.RepeatMode
import com.flopercin.flopytubem.core.Track
import com.flopercin.flopytubem.core.upgradeThumbUrl
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

class PlaybackController(private val appContext: Context) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    private val _state = MutableStateFlow(PlaybackUiState())
    val state: StateFlow<PlaybackUiState> = _state.asStateFlow()

    private val _progress = MutableStateFlow(PlaybackProgress())
    val progress: StateFlow<PlaybackProgress> = _progress.asStateFlow()

    private var controller: MediaController? = null
    private var queueTracks: MutableList<Track> = mutableListOf()
    private var tickerJob: Job? = null
    private var radioJob: Job? = null
    private var preloadJob: Job? = null
    private var networkRetryJob: Job? = null
    private var networkRetryAttempt: Int = 0
    private var preloadedTrackId: String? = null
    private var autoplayRadioEnabled: Boolean = true
    private var queueSourceLabel: String? = null
    private var radioContinuation: String? = null
    private var radioSeedId: String? = null
    private var radioSeedPlaylistId: String? = null
    private var sleepTimerEndMs: Long? = null
    private var sleepAfterTrack: Boolean = false
    private var lastRecordedTrackId: String? = null
    private var lastPlayerState: Int = Player.STATE_IDLE
    private var lastPlayerPlaying: Boolean = false
    private var lastStatsTickMs: Long = 0L
    private var pendingListenMs: Long = 0L
    private var pendingListenTrack: Track? = null
    private var pendingListenPosMs: Long = 0L

    init {
        FlopyPlaybackService.onStreamResolved = { stream ->
            scope.launch(Dispatchers.Main.immediate) {
                _state.update { cur ->
                    if (cur.currentTrack?.id == stream.videoId) {
                        val nextDur = if (cur.durationMs <= 0L && (stream.durationMs ?: 0L) > 0L) {
                            stream.durationMs!!
                        } else {
                            cur.durationMs
                        }
                        cur.copy(activeStream = stream, durationMs = nextDur)
                    } else {
                        cur
                    }
                }
                preloadNextTrack()
            }
        }
        connectController()
    }

    private fun connectController() {
        val token = SessionToken(appContext, ComponentName(appContext, FlopyPlaybackService::class.java))
        val future = MediaController.Builder(appContext, token).buildAsync()
        future.addListener(
            {
                val mc = runCatching { future.get() }.getOrNull() ?: return@addListener
                controller = mc
                mc.addListener(playerListener)
                syncFromPlayer(mc)
                startTicker()
            },
            ContextCompat.getMainExecutor(appContext),
        )
    }

    private val playerListener = object : Player.Listener {
        override fun onPlaybackStateChanged(playbackState: Int) {
            if (playbackState == Player.STATE_READY) {
                networkRetryJob?.cancel()
                networkRetryAttempt = 0
            }
            controller?.let { syncFromPlayer(it) }
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            if (!isPlaying) {
                flushListeningStats()
            }
            lastStatsTickMs = System.currentTimeMillis()
            controller?.let { syncFromPlayer(it) }
        }

        override fun onTimelineChanged(timeline: Timeline, reason: Int) {
            controller?.let { syncFromPlayer(it) }
        }

        override fun onPositionDiscontinuity(
            oldPosition: Player.PositionInfo,
            newPosition: Player.PositionInfo,
            reason: Int,
        ) {
            controller?.let { syncFromPlayer(it) }
        }

        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            networkRetryJob?.cancel()
            networkRetryAttempt = 0
            flushListeningStats()
            controller?.let { mc ->
                if (sleepAfterTrack && reason == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO) {
                    sleepAfterTrack = false
                    sleepTimerEndMs = null
                    FlopyPlaybackService.sleepAfterTrackEnabled = false
                    mc.pause()
                    mc.seekTo(0L)
                }
                syncFromPlayer(mc)
                handleTrackEntered(mc)
            }
        }

        override fun onShuffleModeEnabledChanged(shuffleModeEnabled: Boolean) {
            _state.update { it.copy(isShuffleEnabled = shuffleModeEnabled) }
        }

        override fun onRepeatModeChanged(repeatMode: Int) {
            _state.update { it.copy(repeatMode = fromPlayerRepeat(repeatMode)) }
        }

        override fun onPlayerError(error: PlaybackException) {
            val isNetworkErr = error.errorCode == PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED ||
                error.errorCode == PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT ||
                error.errorCode == PlaybackException.ERROR_CODE_IO_UNSPECIFIED ||
                error.errorCode == PlaybackException.ERROR_CODE_TIMEOUT ||
                error.errorCode == PlaybackException.ERROR_CODE_IO_READ_POSITION_OUT_OF_RANGE
            val mc = controller
            if (isNetworkErr && mc != null && networkRetryAttempt < 12) {
                val resumeIdx = mc.currentMediaItemIndex
                val resumePos = mc.currentPosition.coerceAtLeast(0L)
                networkRetryAttempt += 1
                _state.update { it.copy(status = PlaybackStatus.BUFFERING, errorMessage = null) }
                networkRetryJob?.cancel()
                networkRetryJob = scope.launch {
                    delay((networkRetryAttempt * 1_500L).coerceAtMost(5_000L))
                    val c = controller ?: return@launch
                    if (c.currentMediaItemIndex == resumeIdx) {
                        c.seekTo(resumeIdx, resumePos)
                        c.prepare()
                        c.playWhenReady = true
                    }
                }
                return
            }
            _state.update {
                it.copy(
                    status = PlaybackStatus.ERROR,
                    errorMessage = error.localizedMessage ?: "Playback failed",
                )
            }
        }
    }

    private fun flushListeningStats() {
        val tr = pendingListenTrack ?: return
        val delta = pendingListenMs
        val pos = pendingListenPosMs
        pendingListenMs = 0L
        pendingListenTrack = null
        if (delta >= 800L) {
            scope.launch(Dispatchers.IO) {
                runCatching { FlopyRepository.recordListeningMs(tr, delta, pos) }
            }
        }
    }

    private fun startTicker() {
        tickerJob?.cancel()
        lastStatsTickMs = System.currentTimeMillis()
        tickerJob = scope.launch {
            while (isActive) {
                val mc = controller
                if (mc != null) {
                    val endMs = sleepTimerEndMs
                    if (endMs != null && System.currentTimeMillis() >= endMs) {
                        sleepTimerEndMs = null
                        sleepAfterTrack = false
                        FlopyPlaybackService.sleepAfterTrackEnabled = false
                        mc.pause()
                        syncFromPlayer(mc)
                    }
                    if (mc.isPlaying != lastPlayerPlaying || mc.playbackState != lastPlayerState) {
                        syncFromPlayer(mc)
                    }
                    val pos = mc.currentPosition.coerceAtLeast(0L)
                    val curTrack = _state.value.currentTrack
                    val streamDur = curTrack?.let { FlopyPlaybackService.resolvedStreams[it.id]?.durationMs }
                    val dur = mc.duration.takeIf { it > 0L }
                        ?: streamDur?.takeIf { it > 0L }
                        ?: (curTrack?.durationSeconds?.times(1000L) ?: 0L)
                    _progress.value = PlaybackProgress(
                        positionMs = pos,
                        durationMs = dur,
                        anchorWallMs = SystemClock.elapsedRealtime(),
                    )
                    if (dur != _state.value.durationMs) {
                        _state.update { it.copy(durationMs = dur) }
                    }

                    if (mc.isPlaying) {
                        val now = System.currentTimeMillis()
                        val delta = (now - lastStatsTickMs).coerceIn(0L, 2_000L)
                        lastStatsTickMs = now
                        val tr = _state.value.currentTrack
                        if (tr != null && delta > 0L) {
                            if (pendingListenTrack?.id != tr.id) {
                                flushListeningStats()
                                pendingListenTrack = tr
                            }
                            pendingListenMs += delta
                            pendingListenPosMs = pos
                            if (pendingListenMs >= 5_000L) {
                                flushListeningStats()
                            }
                        }
                    } else {
                        lastStatsTickMs = System.currentTimeMillis()
                    }
                }
                delay(250L)
            }
        }
    }

    private fun syncFromPlayer(mc: MediaController) {
        lastPlayerPlaying = mc.isPlaying
        lastPlayerState = mc.playbackState
        val idx = mc.currentMediaItemIndex
        val current = queueTracks.getOrNull(idx)
        handleTrackEntered(mc)
        val status = when {
            mc.playerError != null -> PlaybackStatus.ERROR
            mc.isPlaying -> PlaybackStatus.PLAYING
            mc.playbackState == Player.STATE_BUFFERING -> PlaybackStatus.BUFFERING
            mc.playbackState == Player.STATE_ENDED -> PlaybackStatus.ENDED
            current != null && mc.playbackState == Player.STATE_READY -> PlaybackStatus.PAUSED
            current != null -> PlaybackStatus.RESOLVING
            else -> PlaybackStatus.IDLE
        }
        val activeStream = current?.let { FlopyPlaybackService.resolvedStreams[it.id] }
        val pos = mc.currentPosition.coerceAtLeast(0L)
        val dur = mc.duration.takeIf { it > 0L }
            ?: activeStream?.durationMs?.takeIf { it > 0L }
            ?: (current?.durationSeconds?.times(1000L) ?: 0L)
        _progress.value = PlaybackProgress(
            positionMs = pos,
            durationMs = dur,
            anchorWallMs = SystemClock.elapsedRealtime(),
        )
        _state.update {
            it.copy(
                currentTrack = current,
                queue = queueTracks.toList(),
                currentIndex = if (current != null) idx else -1,
                status = status,
                durationMs = dur,
                isShuffleEnabled = mc.shuffleModeEnabled,
                repeatMode = fromPlayerRepeat(mc.repeatMode),
                activeStream = activeStream,
                errorMessage = mc.playerError?.localizedMessage,
                queueSource = queueSourceLabel,
                sleepTimerEndEpochMs = sleepTimerEndMs,
                sleepAfterTrack = sleepAfterTrack,
            )
        }
    }

    private fun Track.toMediaItem(): MediaItem {
        val thumbUri = upgradeThumbUrl(thumbnailUrl)?.let { Uri.parse(it) }
        val metadata = MediaMetadata.Builder()
            .setTitle(title)
            .setArtist(artistDisplay())
            .setAlbumTitle(album?.name)
            .setArtworkUri(thumbUri)
            .build()
        return MediaItem.Builder()
            .setMediaId(id)
            .setUri("flopy://track/$id")
            .setMediaMetadata(metadata)
            .build()
    }

    fun setAutoplayRadio(enabled: Boolean) {
        autoplayRadioEnabled = enabled
    }

    fun setSleepTimer(minutes: Int?, afterCurrentTrack: Boolean) {
        sleepAfterTrack = afterCurrentTrack
        sleepTimerEndMs = minutes?.takeIf { it > 0 }?.let { System.currentTimeMillis() + it * 60_000L }
        FlopyPlaybackService.sleepAfterTrackEnabled = afterCurrentTrack
        controller?.let { syncFromPlayer(it) }
    }

    private fun handleTrackEntered(mc: MediaController) {
        val idx = mc.currentMediaItemIndex
        val track = queueTracks.getOrNull(idx) ?: return
        if (track.id != lastRecordedTrackId) {
            lastRecordedTrackId = track.id
            scope.launch(Dispatchers.IO) {
                runCatching { FlopyRepository.recordPlayback(track) }
                runCatching { FlopyRepository.recordPlayStart(track) }
            }
            if (autoplayRadioEnabled && idx >= queueTracks.size - 3) {
                appendRadioIfNeeded(queueTracks.lastOrNull() ?: track)
            }
            preloadNextTrack()
        }
    }

    private fun preloadNextTrack() {
        val mc = controller ?: return
        val nextIdx = mc.currentMediaItemIndex + 1
        val nextTrack = queueTracks.getOrNull(nextIdx) ?: return
        if (nextTrack.id == preloadedTrackId || FlopyPlaybackService.resolvedStreams.containsKey(nextTrack.id)) {
            return
        }
        preloadedTrackId = nextTrack.id
        preloadJob?.cancel()
        preloadJob = scope.launch(Dispatchers.IO) {
            runCatching {
                val dlPath = FlopyRepository.getDownloadedTrackPath(nextTrack.id)
                if (dlPath.isNullOrBlank()) {
                    val resolved = FlopyRepository.resolveAudioStream(
                        videoId = nextTrack.id,
                        quality = FlopyPlaybackService.currentAudioQuality,
                        forceRefresh = false,
                    )
                    FlopyPlaybackService.resolvedStreams[nextTrack.id] = resolved
                }
            }
        }
    }

    fun startRadio(track: Track) {
        playTrack(track, emptyList(), 0L)
    }

    fun playTrack(
        track: Track,
        contextQueue: List<Track> = emptyList(),
        startPositionMs: Long = 0L,
        autoPlay: Boolean = true,
    ) {
        val mc = controller ?: return
        val effective = if (contextQueue.isNotEmpty()) {
            contextQueue.distinctBy { it.id }.toMutableList()
        } else {
            mutableListOf(track)
        }
        var startIdx = effective.indexOfFirst { it.id == track.id }
        if (startIdx < 0) {
            effective.add(0, track)
            startIdx = 0
        }
        queueTracks = effective
        lastRecordedTrackId = null
        radioContinuation = null
        val isRadioSeed = effective.size <= 1
        if (isRadioSeed) {
            queueSourceLabel = "Mix: ${track.title}"
            radioSeedId = track.id
            radioSeedPlaylistId = track.playlistId?.takeIf { it.startsWith("RD") } ?: "RDAMVM${track.id}"
        } else {
            queueSourceLabel = track.album?.name
            radioSeedId = effective.lastOrNull()?.id
            radioSeedPlaylistId = null
        }

        mc.setMediaItems(queueTracks.map { it.toMediaItem() }, startIdx, startPositionMs)
        mc.prepare()
        if (autoPlay) {
            mc.play()
        } else {
            mc.pause()
        }

        if (isRadioSeed) {
            appendRadioIfNeeded(track)
        }
        syncFromPlayer(mc)
    }

    private fun appendRadioIfNeeded(seedTrack: Track) {
        if (radioJob?.isActive == true) return
        val seedId = radioSeedId ?: seedTrack.id
        val seedPl = radioSeedPlaylistId ?: "RDAMVM$seedId"
        val cont = radioContinuation
        radioJob = scope.launch(Dispatchers.IO) {
            var next = runCatching {
                FlopyRepository.getNextQueue(seedId, seedPl, cont)
            }.getOrNull()
            if ((next == null || next.tracks.isEmpty()) && cont != null) {
                next = runCatching {
                    FlopyRepository.getNextQueue(seedTrack.id, "RDAMVM${seedTrack.id}", null)
                }.getOrNull()
            }
            if (next == null) return@launch
            scope.launch(Dispatchers.Main.immediate) {
                val mc = controller ?: return@launch
                if (!next.title.isNullOrBlank()) {
                    queueSourceLabel = next.title
                }
                radioContinuation = next.continuation
                val existing = queueTracks.map { it.id }.toHashSet()
                val newTracks = next.tracks.filter { it.id !in existing }
                if (newTracks.isNotEmpty()) {
                    queueTracks.addAll(newTracks)
                    mc.addMediaItems(newTracks.map { it.toMediaItem() })
                    radioSeedId = queueTracks.lastOrNull()?.id ?: seedId
                }
                syncFromPlayer(mc)
            }
        }
    }

    fun playQueueItem(index: Int) {
        val mc = controller ?: return
        if (index in queueTracks.indices) {
            mc.seekTo(index, 0L)
            mc.play()
        }
    }

    fun playNextInQueue(track: Track) {
        val mc = controller ?: return
        if (queueTracks.isEmpty()) {
            playTrack(track)
            return
        }
        val curIdx = mc.currentMediaItemIndex
        val existingIdx = queueTracks.indexOfFirst { it.id == track.id }
        if (existingIdx == curIdx) return
        if (existingIdx >= 0) {
            queueTracks.removeAt(existingIdx)
            mc.removeMediaItem(existingIdx)
        }
        val targetIdx = (mc.currentMediaItemIndex + 1).coerceIn(0, queueTracks.size)
        queueTracks.add(targetIdx, track)
        mc.addMediaItem(targetIdx, track.toMediaItem())
        syncFromPlayer(mc)
    }

    fun addToQueueEnd(track: Track) {
        val mc = controller ?: return
        if (queueTracks.isEmpty()) {
            playTrack(track)
            return
        }
        if (queueTracks.any { it.id == track.id }) return
        queueTracks.add(track)
        mc.addMediaItem(track.toMediaItem())
        syncFromPlayer(mc)
    }

    fun removeFromQueue(index: Int) {
        val mc = controller ?: return
        if (index !in queueTracks.indices) return
        queueTracks.removeAt(index)
        mc.removeMediaItem(index)
        syncFromPlayer(mc)
    }

    fun moveQueueItem(fromIndex: Int, toIndex: Int) {
        val mc = controller ?: return
        if (fromIndex !in queueTracks.indices || toIndex !in queueTracks.indices || fromIndex == toIndex) return
        val item = queueTracks.removeAt(fromIndex)
        queueTracks.add(toIndex, item)
        mc.moveMediaItem(fromIndex, toIndex)
        syncFromPlayer(mc)
    }

    fun clearInactiveQueue() {
        val mc = controller ?: return
        val curIdx = mc.currentMediaItemIndex
        val current = queueTracks.getOrNull(curIdx) ?: return
        if (curIdx + 1 < queueTracks.size) {
            mc.removeMediaItems(curIdx + 1, queueTracks.size)
        }
        if (curIdx > 0) {
            mc.removeMediaItems(0, curIdx)
        }
        queueTracks = mutableListOf(current)
        radioContinuation = null
        radioSeedId = current.id
        radioSeedPlaylistId = "RDAMVM${current.id}"
        syncFromPlayer(mc)
    }

    fun togglePlayPause() {
        val mc = controller ?: return
        if (mc.isPlaying) {
            mc.pause()
        } else {
            if (mc.playbackState == Player.STATE_ENDED) {
                mc.seekTo(0L)
            }
            mc.play()
        }
    }

    fun pause() {
        controller?.pause()
    }

    fun skipNext() {
        val mc = controller ?: return
        if (mc.hasNextMediaItem()) {
            mc.seekToNextMediaItem()
            mc.play()
        }
    }

    fun skipPrevious() {
        val mc = controller ?: return
        if (mc.currentPosition > 3500L) {
            mc.seekTo(0L)
        } else if (mc.hasPreviousMediaItem()) {
            mc.seekToPreviousMediaItem()
            mc.play()
        } else {
            mc.seekTo(0L)
        }
    }

    fun seekTo(positionMs: Long) {
        val clamped = positionMs.coerceAtLeast(0L)
        controller?.seekTo(clamped)
        _progress.update {
            it.copy(
                positionMs = clamped,
                anchorWallMs = SystemClock.elapsedRealtime(),
            )
        }
    }

    fun toggleShuffle() {
        val mc = controller ?: return
        mc.shuffleModeEnabled = !mc.shuffleModeEnabled
    }

    fun cycleRepeatMode() {
        val mc = controller ?: return
        mc.repeatMode = when (mc.repeatMode) {
            Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
            Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
            else -> Player.REPEAT_MODE_OFF
        }
    }

    private fun fromPlayerRepeat(mode: Int): RepeatMode = when (mode) {
        Player.REPEAT_MODE_ALL -> RepeatMode.ALL
        Player.REPEAT_MODE_ONE -> RepeatMode.ONE
        else -> RepeatMode.OFF
    }
}
