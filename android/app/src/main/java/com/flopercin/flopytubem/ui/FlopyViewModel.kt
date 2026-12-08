package com.flopercin.flopytubem.ui

import android.app.Application
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.SystemClock
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.flopercin.flopytubem.core.*
import com.flopercin.flopytubem.player.FlopyPlaybackService
import com.flopercin.flopytubem.player.PlaybackController
import com.flopercin.flopytubem.ui.theme.extractSeedColorFromArtwork
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.*
import kotlinx.coroutines.launch
import java.util.Calendar
import java.util.concurrent.ConcurrentHashMap

enum class MainTab {
    HOME,
    EXPLORE,
    SEARCH,
    LIBRARY,
    SETTINGS,
}

@Immutable
sealed class DetailScreen {
    data class Playlist(
        val browseId: String,
        val titleHint: String,
        val data: PlaylistDetail? = null,
        val loading: Boolean = true,
        val error: String? = null,
    ) : DetailScreen()

    data class Artist(
        val browseId: String,
        val titleHint: String,
        val data: ArtistDetail? = null,
        val loading: Boolean = true,
        val error: String? = null,
    ) : DetailScreen()

    data class Liked(
        val tracks: List<Track> = emptyList(),
        val loading: Boolean = true,
    ) : DetailScreen()

    data class History(
        val tracks: List<Track> = emptyList(),
        val loading: Boolean = true,
    ) : DetailScreen()

    data class Downloads(
        val tracks: List<DownloadedTrack> = emptyList(),
        val loading: Boolean = true,
    ) : DetailScreen()

    data class LocalPlaylist(
        val id: String,
        val title: String,
        val tracks: List<Track> = emptyList(),
        val loading: Boolean = true,
    ) : DetailScreen()

    data class Stats(
        val stats: ListeningStats? = null,
        val accountHistory: List<Track> = emptyList(),
        val loading: Boolean = true,
    ) : DetailScreen()
}

@Immutable
data class FlopyUiState(
    val bootDone: Boolean = false,
    val prefs: UserPreferences = UserPreferences(),
    val session: AccountSession = AccountSession(),
    val dynamicSeed: Color? = null,
    val activeTab: MainTab = MainTab.HOME,
    val detailStack: List<DetailScreen> = emptyList(),
    val nowPlayingOpen: Boolean = false,
    val inPipMode: Boolean = false,
    val authOpen: Boolean = false,
    val webLoginOpen: Boolean = false,
    val homePage: HomePage? = null,
    val homeLoading: Boolean = false,
    val homeError: String? = null,
    val explorePage: HomePage? = null,
    val exploreLoading: Boolean = false,
    val exploreError: String? = null,
    val searchQuery: String = "",
    val searchFilter: SearchFilter = SearchFilter.ALL,
    val searchPage: SearchPage? = null,
    val searchLoading: Boolean = false,
    val searchError: String? = null,
    val searchSuggestions: List<String> = emptyList(),
    val searchHistory: List<String> = emptyList(),
    val localPlaylists: List<LocalPlaylistSummary> = emptyList(),
    val ytmLibrary: HomePage? = null,
    val likedIds: Set<String> = emptySet(),
    val likedTracks: List<Track> = emptyList(),
    val downloadedTracks: List<DownloadedTrack> = emptyList(),
    val downloadingIds: Set<String> = emptySet(),
    val lyrics: LyricsData? = null,
    val lyricsLoading: Boolean = false,
    val lyricsSources: List<LyricsSourceOption> = emptyList(),
    val selectedLyricsProvider: LyricsProvider = LyricsProvider.AUTO,
    val clipMode: ClipDisplayMode = ClipDisplayMode.ARTWORK,
    val clipInfo: ResolvedVideoStream? = null,
    val clipTrackId: String? = null,
    val clipLoading: Boolean = false,
    val clipError: String? = null,
    val resumeInfo: StartupResumeInfo? = null,
    val proxyStatusText: String? = null,
    val proxyStatusIsError: Boolean = false,
    val proxyTesting: Boolean = false,
    val syncSelf: SyncPeer? = null,
    val syncPeers: List<SyncPeer> = emptyList(),
    val pairingInfo: PairingInfo? = null,
    val syncBusy: Boolean = false,
    val snackbarMessage: String? = null,
    val playlistPickerTrack: Track? = null,
    val statsSummary: ListeningStats? = null,
    val cacheSizeBytes: Long = 0L,
)

class FlopyViewModel(application: Application) : AndroidViewModel(application) {
    val playbackController = PlaybackController(application)

    private val _ui = MutableStateFlow(FlopyUiState())
    val ui: StateFlow<FlopyUiState> = _ui.asStateFlow()
    val playback: StateFlow<PlaybackUiState> = playbackController.state
    val progress: StateFlow<PlaybackProgress> = playbackController.progress

    private val clipCache = ConcurrentHashMap<String, Pair<ResolvedVideoStream?, Long>>()
    private var clipJob: Job? = null
    private var lyricsJob: Job? = null
    private var suggestJob: Job? = null
    private var lastArtUrl: String? = null
    private var lastLyricsTrackId: String? = null
    private var lastClipTrackId: String? = null

    init {
        bootstrap()
        observePlaybackForSideEffects()
        startLanSyncLoop()
    }

    private fun bootstrap() {
        viewModelScope.launch {
            runCatching { FlopyRepository.getBootstrapState() }
                .onSuccess { bs ->
                    syncServicePrefs(bs.preferences)
                    _ui.update {
                        it.copy(
                            bootDone = true,
                            prefs = bs.preferences,
                            session = bs.session,
                        )
                    }
                    loadHome(reset = true)
                    refreshLibraryMeta()
                    refreshStatsSummary()
                    refreshCacheSize()
                    launch {
                        runCatching { FlopyRepository.getSearchHistory() }
                            .onSuccess { hist -> _ui.update { it.copy(searchHistory = hist) } }
                    }
                    launch {
                        runCatching { FlopyRepository.getStartupResumeInfo() }
                            .onSuccess { info ->
                                if (playback.value.currentTrack == null &&
                                    (info.lastLocal != null || info.accountRecent != null)
                                ) {
                                    _ui.update { it.copy(resumeInfo = info) }
                                }
                            }
                    }
                }
                .onFailure { err ->
                    _ui.update {
                        it.copy(
                            bootDone = true,
                            homeError = err.message,
                        )
                    }
                }
        }
    }

    private fun observePlaybackForSideEffects() {
        viewModelScope.launch {
            playback
                .map { it.currentTrack }
                .distinctUntilChangedBy { it?.id to it?.thumbnailUrl }
                .collect { track ->
                    val thumb = upgradeThumbUrl(track?.thumbnailUrl)
                    if (thumb != lastArtUrl) {
                        lastArtUrl = thumb
                        if (thumb == null) {
                            _ui.update { it.copy(dynamicSeed = null) }
                        } else {
                            launch {
                                val seed = extractSeedColorFromArtwork(getApplication(), thumb)
                                if (lastArtUrl == thumb && seed != null) {
                                    _ui.update { it.copy(dynamicSeed = seed) }
                                }
                            }
                        }
                    }

                    if (track != null && track.id != lastLyricsTrackId) {
                        loadLyricsForTrack(track, forceRefresh = false)
                    } else if (track == null) {
                        lastLyricsTrackId = null
                        _ui.update {
                            it.copy(
                                lyrics = null,
                                lyricsLoading = false,
                                lyricsSources = emptyList(),
                                selectedLyricsProvider = LyricsProvider.AUTO,
                            )
                        }
                    }

                    val curId = track?.id
                    if (curId != lastClipTrackId) {
                        lastClipTrackId = curId
                        handleClipTrackChanged(curId)
                    }
                }
        }
    }

    private fun handleClipTrackChanged(trackId: String?) {
        clipJob?.cancel()
        if (trackId == null) {
            _ui.update {
                it.copy(
                    clipInfo = null,
                    clipTrackId = null,
                    clipLoading = false,
                    clipError = null,
                )
            }
            return
        }
        val mode = _ui.value.clipMode
        if (mode != ClipDisplayMode.ARTWORK) {
            resolveClipForTrack(trackId, silent = false, forceRefresh = false)
        } else {
            _ui.update {
                it.copy(
                    clipInfo = null,
                    clipTrackId = null,
                    clipLoading = false,
                    clipError = null,
                )
            }
            if (_ui.value.prefs.prefetchClips) {
                clipJob = viewModelScope.launch {
                    delay(450L)
                    if (playback.value.currentTrack?.id == trackId) {
                        resolveClipForTrack(trackId, silent = true, forceRefresh = false)
                    }
                }
            }
        }
    }

    fun setClipMode(mode: ClipDisplayMode) {
        if (_ui.value.clipMode == mode) return
        _ui.update { it.copy(clipMode = mode) }
        val curId = playback.value.currentTrack?.id ?: return
        if (mode != ClipDisplayMode.ARTWORK &&
            (_ui.value.clipTrackId != curId || (_ui.value.clipInfo == null && !_ui.value.clipLoading))
        ) {
            resolveClipForTrack(curId, silent = false, forceRefresh = false)
        }
    }

    fun retryClip() {
        val curId = playback.value.currentTrack?.id ?: return
        resolveClipForTrack(curId, silent = false, forceRefresh = true)
    }

    private fun resolveClipForTrack(trackId: String, silent: Boolean, forceRefresh: Boolean) {
        val cached = if (!forceRefresh) clipCache[trackId] else null
        if (cached != null && System.currentTimeMillis() - cached.second < 20 * 60_000L) {
            if (!silent && playback.value.currentTrack?.id == trackId) {
                val hint = if (cached.first == null) stringsFor(_ui.value.prefs.language).noClipHint else null
                _ui.update {
                    it.copy(
                        clipInfo = cached.first,
                        clipTrackId = if (cached.first != null) trackId else null,
                        clipLoading = false,
                        clipError = hint,
                    )
                }
            }
            return
        }
        if (forceRefresh) clipCache.remove(trackId)

        if (!silent) {
            _ui.update {
                it.copy(
                    clipLoading = true,
                    clipError = null,
                    clipInfo = if (it.clipTrackId == trackId) it.clipInfo else null,
                )
            }
        }

        clipJob?.cancel()
        clipJob = viewModelScope.launch {
            runCatching { FlopyRepository.resolveVideoStream(trackId) }
                .onSuccess { info ->
                    clipCache[trackId] = info to System.currentTimeMillis()
                    if (!silent && playback.value.currentTrack?.id == trackId) {
                        _ui.update {
                            it.copy(
                                clipInfo = info,
                                clipTrackId = trackId,
                                clipLoading = false,
                                clipError = null,
                            )
                        }
                    }
                }
                .onFailure { err ->
                    val rawMsg = err.message.orEmpty()
                    val isNoClip = rawMsg.contains("NO_CLIP_AVAILABLE", ignoreCase = true)
                    if (isNoClip) {
                        clipCache[trackId] = null to System.currentTimeMillis()
                    }
                    if (!silent && playback.value.currentTrack?.id == trackId) {
                        val localizedErr = if (isNoClip) {
                            stringsFor(_ui.value.prefs.language).noClipHint
                        } else {
                            rawMsg.ifBlank { stringsFor(_ui.value.prefs.language).videoUnavailable }
                        }
                        _ui.update {
                            it.copy(
                                clipInfo = null,
                                clipTrackId = null,
                                clipLoading = false,
                                clipError = localizedErr,
                            )
                        }
                    }
                }
        }
    }

    fun loadLyricsForTrack(
        track: Track,
        forceRefresh: Boolean,
        provider: LyricsProvider = LyricsProvider.AUTO,
    ) {
        lastLyricsTrackId = track.id
        _ui.update {
            it.copy(
                lyricsLoading = true,
                selectedLyricsProvider = provider,
                lyrics = if (forceRefresh) it.lyrics else null,
            )
        }
        lyricsJob?.cancel()
        lyricsJob = viewModelScope.launch {
            runCatching { FlopyRepository.getLyrics(track, forceRefresh, provider) }
                .onSuccess { res ->
                    if (lastLyricsTrackId == track.id) {
                        _ui.update { it.copy(lyrics = res, lyricsLoading = false) }
                        refreshLyricsSources(track.id)
                    }
                }
                .onFailure {
                    if (lastLyricsTrackId == track.id) {
                        _ui.update { it.copy(lyricsLoading = false) }
                    }
                }
        }
    }

    fun refreshLyricsSources(trackId: String) {
        viewModelScope.launch {
            runCatching { FlopyRepository.getLyricsSources(trackId) }
                .onSuccess { list ->
                    if (lastLyricsTrackId == trackId) {
                        _ui.update { it.copy(lyricsSources = list) }
                    }
                }
        }
    }

    private fun startLanSyncLoop() {
        viewModelScope.launch {
            delay(1200L)
            val devName = "${Build.MANUFACTURER} ${Build.MODEL}".trim().ifEmpty { "Android" }
            while (true) {
                runCatching {
                    val pb = playback.value
                    val prog = progress.value
                    val curPos = if (pb.status == PlaybackStatus.PLAYING && prog.anchorWallMs > 0L) {
                        (prog.positionMs + (SystemClock.elapsedRealtime() - prog.anchorWallMs)).coerceAtLeast(0L)
                    } else {
                        prog.positionMs
                    }
                    val update = FlopyRepository.updateLanSyncState(
                        deviceName = devName,
                        queue = pb.queue,
                        currentIndex = pb.currentIndex,
                        positionMs = curPos,
                        isPlaying = pb.status == PlaybackStatus.PLAYING,
                        queueSource = pb.queueSource,
                    )
                    update.pendingHandoff?.let { applyIncomingHandoff(it) }
                    if (update.bundleApplied) {
                        reloadAfterBundleSync()
                    }
                    if (update.sessionUpdated && update.session != null) {
                        _ui.update { it.copy(session = update.session) }
                        loadHome(reset = true)
                        refreshLibraryMeta()
                    }
                    val me = FlopyRepository.getLanSyncStatus()
                    val peers = FlopyRepository.getLanPeers()
                    val pairing = runCatching { FlopyRepository.getPairingInfo(false) }.getOrNull()
                    _ui.update {
                        it.copy(
                            syncSelf = me,
                            syncPeers = peers,
                            pairingInfo = pairing ?: it.pairingInfo,
                        )
                    }
                }
                delay(2500L)
            }
        }
    }

    private fun applyIncomingHandoff(payload: SyncPlaybackPayload) {
        if (payload.queue.isEmpty()) return
        val idx = payload.currentIndex.coerceIn(0, payload.queue.lastIndex)
        val track = payload.queue[idx]
        playbackController.playTrack(
            track = track,
            contextQueue = payload.queue,
            startPositionMs = payload.positionMs.coerceAtLeast(0L),
            autoPlay = payload.isPlaying,
        )
    }

    private fun reloadAfterBundleSync() {
        viewModelScope.launch {
            runCatching { FlopyRepository.getBootstrapState() }
                .onSuccess { bs ->
                    syncServicePrefs(bs.preferences)
                    _ui.update { it.copy(prefs = bs.preferences) }
                    refreshLibraryMeta()
                }
        }
    }

    fun refreshLanSync(refreshCode: Boolean = false) {
        viewModelScope.launch {
            runCatching {
                val me = FlopyRepository.getLanSyncStatus()
                val peers = FlopyRepository.getLanPeers()
                val pairing = FlopyRepository.getPairingInfo(refreshCode)
                _ui.update { it.copy(syncSelf = me, syncPeers = peers, pairingInfo = pairing) }
            }
        }
    }

    fun pairByCode(code: String) {
        val clean = code.filter(Char::isDigit)
        if (clean.length < 4) return
        viewModelScope.launch {
            _ui.update { it.copy(syncBusy = true) }
            runCatching { FlopyRepository.pairByCode(clean) }
                .onSuccess { applyPairClaimResult(it) }
                .onFailure { err ->
                    _ui.update { it.copy(syncBusy = false, snackbarMessage = err.message) }
                }
        }
    }

    fun handlePairingInput(rawPayload: String) {
        val trimmed = rawPayload.trim()
        if (trimmed.isEmpty()) return
        if (trimmed.startsWith("flopytubem://", ignoreCase = true)) {
            val uri = Uri.parse(trimmed)
            val code = uri.getQueryParameter("code").orEmpty()
            val port = uri.getQueryParameter("port")?.toIntOrNull() ?: 0
            val host = uri.getQueryParameter("host").orEmpty()
            val hostsParam = uri.getQueryParameter("hosts").orEmpty()
            val hosts = (hostsParam.split(",") + host)
                .map { it.trim() }
                .filter { it.isNotEmpty() }
                .distinct()
            if (code.isNotEmpty() && port in 1..65535 && hosts.isNotEmpty()) {
                viewModelScope.launch {
                    _ui.update { it.copy(syncBusy = true) }
                    runCatching { FlopyRepository.claimPairing(hosts, port, code) }
                        .onSuccess { applyPairClaimResult(it) }
                        .onFailure { err ->
                            _ui.update { it.copy(syncBusy = false, snackbarMessage = err.message) }
                        }
                }
                return
            }
        }
        // Fallback: allow scanning a plain 6-digit pairing code or host:port
        if (trimmed.all { it.isDigit() || it.isWhitespace() } && trimmed.filter(Char::isDigit).length >= 4) {
            pairByCode(trimmed)
        } else if (trimmed.contains(':')) {
            probeLanPeer(trimmed)
        }
    }

    private suspend fun applyPairClaimResult(res: PairClaimResult) {
        val st = stringsFor(_ui.value.prefs.language)
        if (res.accountReceived) {
            runCatching { FlopyRepository.getBootstrapState() }.onSuccess { bs ->
                _ui.update { it.copy(session = bs.session) }
                loadHome(reset = true)
                refreshLibraryMeta()
            }
        }
        val peers = runCatching { FlopyRepository.getLanPeers() }.getOrDefault(_ui.value.syncPeers)
        val msg = if (res.accountReceived) {
            st.syncAccountShared.replace("{name}", res.peer.deviceName)
        } else {
            st.syncPairedSuccess.replace("{name}", res.peer.deviceName)
        }
        _ui.update { it.copy(syncPeers = peers, syncBusy = false, snackbarMessage = msg) }
    }

    fun shareAccountToPeer(peerId: String) {
        viewModelScope.launch {
            _ui.update { it.copy(syncBusy = true) }
            runCatching { FlopyRepository.shareAccountToPeer(peerId) }
                .onSuccess { name ->
                    val st = stringsFor(_ui.value.prefs.language)
                    _ui.update {
                        it.copy(
                            syncBusy = false,
                            snackbarMessage = st.syncAccountShared.replace("{name}", name),
                        )
                    }
                }
                .onFailure { err ->
                    _ui.update { it.copy(syncBusy = false, snackbarMessage = err.message) }
                }
        }
    }

    fun probeLanPeer(hostPort: String) {
        val parts = hostPort.trim().split(":")
        val host = parts.getOrNull(0)?.trim().orEmpty()
        val port = parts.getOrNull(1)?.trim()?.toIntOrNull()
        if (host.isEmpty() || port == null || port !in 1..65535) {
            _ui.update { it.copy(snackbarMessage = stringsFor(it.prefs.language).syncManualHint) }
            return
        }
        viewModelScope.launch {
            _ui.update { it.copy(syncBusy = true) }
            runCatching { FlopyRepository.probeLanPeer(host, port) }
                .onSuccess {
                    val peers = runCatching { FlopyRepository.getLanPeers() }.getOrDefault(_ui.value.syncPeers)
                    _ui.update { it.copy(syncPeers = peers, syncBusy = false) }
                }
                .onFailure { err ->
                    _ui.update { it.copy(syncBusy = false, snackbarMessage = err.message) }
                }
        }
    }

    fun sendPlaybackHandoff(peerId: String) {
        val pb = playback.value
        if (pb.queue.isEmpty()) return
        val prog = progress.value
        val curPos = if (pb.status == PlaybackStatus.PLAYING && prog.anchorWallMs > 0L) {
            (prog.positionMs + (SystemClock.elapsedRealtime() - prog.anchorWallMs)).coerceAtLeast(0L)
        } else {
            prog.positionMs
        }
        val payload = SyncPlaybackPayload(
            queue = pb.queue,
            currentIndex = pb.currentIndex,
            positionMs = curPos,
            isPlaying = pb.status == PlaybackStatus.PLAYING,
            queueSource = pb.queueSource,
            sentAtMs = System.currentTimeMillis(),
        )
        viewModelScope.launch {
            _ui.update { it.copy(syncBusy = true) }
            val msgOk = stringsFor(_ui.value.prefs.language).syncHandoffSent
            runCatching { FlopyRepository.sendPlaybackHandoff(peerId, payload) }
                .onSuccess { _ui.update { it.copy(syncBusy = false, snackbarMessage = msgOk) } }
                .onFailure { err -> _ui.update { it.copy(syncBusy = false, snackbarMessage = err.message) } }
        }
    }

    fun pullPlaybackHandoff(peerId: String) {
        viewModelScope.launch {
            _ui.update { it.copy(syncBusy = true) }
            val strings = stringsFor(_ui.value.prefs.language)
            runCatching { FlopyRepository.pullPlaybackHandoff(peerId) }
                .onSuccess { payload ->
                    if (payload != null && payload.queue.isNotEmpty()) {
                        applyIncomingHandoff(payload)
                        _ui.update { it.copy(syncBusy = false, snackbarMessage = strings.syncHandoffPulled) }
                    } else {
                        _ui.update { it.copy(syncBusy = false, snackbarMessage = strings.syncHandoffEmpty) }
                    }
                }
                .onFailure { err -> _ui.update { it.copy(syncBusy = false, snackbarMessage = err.message) } }
        }
    }

    fun syncDataWithPeer(peerId: String, push: Boolean) {
        viewModelScope.launch {
            _ui.update { it.copy(syncBusy = true) }
            val strings = stringsFor(_ui.value.prefs.language)
            runCatching { FlopyRepository.syncDataWithPeer(peerId, push) }
                .onSuccess { summary ->
                    if (!push) {
                        reloadAfterBundleSync()
                    }
                    val msg = strings.syncBundleDone
                        .replace("{presets}", summary.presetsCount.toString())
                        .replace("{tracks}", summary.addedTracks.toString())
                    _ui.update { it.copy(syncBusy = false, snackbarMessage = msg) }
                }
                .onFailure { err -> _ui.update { it.copy(syncBusy = false, snackbarMessage = err.message) } }
        }
    }

    private fun applyAppIconAlias(prefs: UserPreferences) {
        val ctx = getApplication<Application>()
        val pkg = ctx.packageName
        val targetSuffix = when (prefs.appIcon) {
            AppIconStyle.AUTO_THEME -> when {
                prefs.winterTheme -> ".MainActivityFrost"
                prefs.surfaceStyle == SurfaceStyle.LIQUID_GLASS -> ".MainActivityAurora"
                else -> ".MainActivityExpressive"
            }
            AppIconStyle.M3_EXPRESSIVE -> ".MainActivityExpressive"
            AppIconStyle.AURORA_GLASS -> ".MainActivityAurora"
            AppIconStyle.VINYL_STUDIO -> ".MainActivityVinyl"
            AppIconStyle.ARCTIC_FROST -> ".MainActivityFrost"
        }
        val allAliases = listOf(
            ".MainActivityExpressive",
            ".MainActivityAurora",
            ".MainActivityVinyl",
            ".MainActivityFrost",
        )
        val pm = ctx.packageManager
        val targetComp = ComponentName(pkg, "$pkg$targetSuffix")
        val targetState = pm.getComponentEnabledSetting(targetComp)
        val alreadyEnabled = targetState == PackageManager.COMPONENT_ENABLED_STATE_ENABLED ||
            (targetState == PackageManager.COMPONENT_ENABLED_STATE_DEFAULT && targetSuffix == ".MainActivityExpressive")
        if (alreadyEnabled) return

        // Enable target first so launcher never sees zero active aliases.
        pm.setComponentEnabledSetting(
            targetComp,
            PackageManager.COMPONENT_ENABLED_STATE_ENABLED,
            PackageManager.DONT_KILL_APP,
        )
        allAliases.filter { it != targetSuffix }.forEach { other ->
            pm.setComponentEnabledSetting(
                ComponentName(pkg, "$pkg$other"),
                PackageManager.COMPONENT_ENABLED_STATE_DISABLED,
                PackageManager.DONT_KILL_APP,
            )
        }
    }

    private fun syncServicePrefs(prefs: UserPreferences) {
        FlopyPlaybackService.currentAudioQuality = prefs.audioQuality
        FlopyPlaybackService.volumeNormalizationEnabled = prefs.volumeNormalization
        FlopyPlaybackService.cacheAudioMode = prefs.cacheAudioMode
        FlopyPlaybackService.currentPrefsCacheMaxMb = prefs.cacheMaxMb
        playbackController.setAutoplayRadio(prefs.autoplayRadio)
        FlopyPlaybackService.updatePlaybackFeatures(prefs.crossfadeSeconds, prefs.gaplessEnabled)
        FlopyPlaybackService.updateEqSettings(prefs.eq)
        runCatching { applyAppIconAlias(prefs) }
    }

    fun updatePreferences(next: UserPreferences) {
        val prev = _ui.value.prefs
        _ui.update { it.copy(prefs = next) }
        syncServicePrefs(next)
        viewModelScope.launch {
            runCatching { FlopyRepository.savePreferences(next) }
                .onSuccess { saved ->
                    _ui.update { it.copy(prefs = saved) }
                    syncServicePrefs(saved)
                    if (saved.contentLanguage != prev.contentLanguage ||
                        saved.contentCountry != prev.contentCountry
                    ) {
                        loadHome(reset = true)
                        if (_ui.value.explorePage != null) loadExplore()
                    }
                }
        }
    }

    fun saveCustomEqPreset(name: String) {
        val cleanName = name.trim()
        if (cleanName.isEmpty()) return
        val prefs = _ui.value.prefs
        val cur = prefs.eq
        val id = "custom_${System.currentTimeMillis()}"
        val newPreset = CustomEqPreset(
            id = id,
            name = cleanName,
            bandsDb = cur.bandsDb,
            bassBoost = cur.bassBoost,
            reverbAmount = cur.reverbAmount,
            spatialWidth = cur.spatialWidth,
            speed = cur.speed,
        )
        val updated = prefs.customEqPresets.filterNot { it.name.equals(cleanName, ignoreCase = true) } + newPreset
        updatePreferences(
            prefs.copy(
                eq = cur.copy(enabled = true, preset = id),
                customEqPresets = updated,
            ),
        )
    }

    fun deleteCustomEqPreset(id: String) {
        val prefs = _ui.value.prefs
        val updated = prefs.customEqPresets.filterNot { it.id == id }
        val nextEq = if (prefs.eq.preset == id) prefs.eq.copy(preset = "CUSTOM") else prefs.eq
        updatePreferences(prefs.copy(eq = nextEq, customEqPresets = updated))
    }

    fun selectTab(tab: MainTab) {
        _ui.update { it.copy(activeTab = tab, detailStack = emptyList(), nowPlayingOpen = false) }
        when (tab) {
            MainTab.EXPLORE -> if (_ui.value.explorePage == null && !_ui.value.exploreLoading) loadExplore()
            MainTab.LIBRARY -> refreshLibraryMeta()
            else -> Unit
        }
    }

    fun setNowPlayingOpen(open: Boolean) {
        _ui.update { it.copy(nowPlayingOpen = open) }
    }

    fun setInPipMode(inPip: Boolean) {
        _ui.update { it.copy(inPipMode = inPip) }
    }

    fun popDetail() {
        _ui.update {
            if (it.detailStack.isNotEmpty()) it.copy(detailStack = it.detailStack.dropLast(1)) else it
        }
    }

    fun dismissResumeBanner() {
        _ui.update { it.copy(resumeInfo = null) }
    }

    fun resumeLastTrack(track: Track, posMs: Long) {
        _ui.update { it.copy(resumeInfo = null) }
        playbackController.playTrack(track, emptyList(), posMs)
    }

    fun loadHome(reset: Boolean) {
        if (_ui.value.homeLoading) return
        val cont = if (reset) null else _ui.value.homePage?.continuation
        if (!reset && cont == null) return
        _ui.update { it.copy(homeLoading = true, homeError = null) }
        viewModelScope.launch {
            runCatching { FlopyRepository.getHome(cont) }
                .onSuccess { next ->
                    _ui.update { cur ->
                        val merged = if (reset || cur.homePage == null) {
                            next
                        } else {
                            HomePage(
                                sections = cur.homePage.sections + next.sections,
                                continuation = next.continuation,
                            )
                        }
                        cur.copy(homePage = merged, homeLoading = false, homeError = null)
                    }
                }
                .onFailure { err ->
                    _ui.update { it.copy(homeLoading = false, homeError = err.message) }
                }
        }
    }

    fun loadExplore() {
        if (_ui.value.exploreLoading) return
        _ui.update { it.copy(exploreLoading = true, exploreError = null) }
        viewModelScope.launch {
            runCatching { FlopyRepository.getExplore() }
                .onSuccess { page -> _ui.update { it.copy(explorePage = page, exploreLoading = false) } }
                .onFailure { err -> _ui.update { it.copy(exploreLoading = false, exploreError = err.message) } }
        }
    }

    fun onSearchQueryChange(q: String) {
        _ui.update { it.copy(searchQuery = q) }
        suggestJob?.cancel()
        if (q.isBlank()) {
            _ui.update { it.copy(searchSuggestions = emptyList()) }
            return
        }
        suggestJob = viewModelScope.launch {
            delay(220L)
            runCatching { FlopyRepository.getSearchSuggestions(q) }
                .onSuccess { list ->
                    if (_ui.value.searchQuery == q) {
                        _ui.update { it.copy(searchSuggestions = list) }
                    }
                }
        }
    }

    fun runSearch(
        query: String = _ui.value.searchQuery,
        filter: SearchFilter = _ui.value.searchFilter,
        append: Boolean = false,
    ) {
        val clean = query.trim()
        if (clean.isEmpty()) return
        val cont = if (append) _ui.value.searchPage?.continuation else null
        if (append && cont == null) return
        suggestJob?.cancel()
        _ui.update {
            it.copy(
                searchQuery = clean,
                searchFilter = filter,
                searchSuggestions = emptyList(),
                searchLoading = true,
                searchError = null,
            )
        }
        viewModelScope.launch {
            runCatching { FlopyRepository.getSearch(clean, filter, cont) }
                .onSuccess { res ->
                    _ui.update { cur ->
                        val merged = if (append && cur.searchPage != null) {
                            SearchPage(
                                sections = cur.searchPage.sections + res.sections,
                                items = cur.searchPage.items + res.items,
                                continuation = res.continuation,
                            )
                        } else {
                            res
                        }
                        cur.copy(searchPage = merged, searchLoading = false)
                    }
                    runCatching { FlopyRepository.getSearchHistory() }
                        .onSuccess { hist -> _ui.update { it.copy(searchHistory = hist) } }
                }
                .onFailure { err ->
                    _ui.update { it.copy(searchLoading = false, searchError = err.message) }
                }
        }
    }

    fun deleteSearchHistoryItem(q: String) {
        viewModelScope.launch {
            runCatching { FlopyRepository.deleteSearchHistoryItem(q) }
            runCatching { FlopyRepository.getSearchHistory() }
                .onSuccess { hist -> _ui.update { it.copy(searchHistory = hist) } }
        }
    }

    fun clearSearchHistory() {
        viewModelScope.launch {
            runCatching { FlopyRepository.clearSearchHistory() }
            _ui.update { it.copy(searchHistory = emptyList()) }
        }
    }

    fun refreshStatsSummary() {
        val cal = Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, 0)
            set(Calendar.MINUTE, 0)
            set(Calendar.SECOND, 0)
            set(Calendar.MILLISECOND, 0)
        }
        val dayStart = cal.timeInMillis
        val weekStart = dayStart - 6L * 86_400_000L
        val monthStart = dayStart - 29L * 86_400_000L
        viewModelScope.launch {
            runCatching { FlopyRepository.getListeningStats(dayStart, weekStart, monthStart) }
                .onSuccess { st -> _ui.update { it.copy(statsSummary = st) } }
        }
    }

    fun refreshLibraryMeta() {
        viewModelScope.launch {
            runCatching {
                val pls = FlopyRepository.getLocalPlaylists()
                val liked = FlopyRepository.getLikedSongs()
                val ytm = FlopyRepository.getLibraryPlaylists()
                val dls = FlopyRepository.getDownloadedTracks()
                val likedSet = liked.map { it.id }.toSet()
                FlopyPlaybackService.likedTrackIds = likedSet
                _ui.update {
                    it.copy(
                        localPlaylists = pls,
                        likedTracks = liked,
                        likedIds = likedSet,
                        ytmLibrary = ytm,
                        downloadedTracks = dls,
                    )
                }
            }
        }
    }

    fun openPlaylistOrAlbum(browseId: String, titleHint: String) {
        _ui.update {
            it.copy(
                nowPlayingOpen = false,
                detailStack = it.detailStack + DetailScreen.Playlist(browseId, titleHint),
            )
        }
        val idx = _ui.value.detailStack.lastIndex
        viewModelScope.launch {
            runCatching { FlopyRepository.getPlaylist(browseId) }
                .onSuccess { detail ->
                    updateDetailAt(idx) {
                        if (it is DetailScreen.Playlist && it.browseId == browseId) {
                            it.copy(titleHint = detail.title, data = detail, loading = false)
                        } else it
                    }
                }
                .onFailure { err ->
                    updateDetailAt(idx) {
                        if (it is DetailScreen.Playlist && it.browseId == browseId) {
                            it.copy(loading = false, error = err.message)
                        } else it
                    }
                }
        }
    }

    fun openArtist(
        browseId: String?,
        nameHint: String = "",
        trackId: String? = null,
        trackTitle: String? = null,
    ) {
        _ui.update { it.copy(nowPlayingOpen = false) }
        viewModelScope.launch {
            val resolvedId = if (!browseId.isNullOrBlank()) {
                browseId
            } else {
                val clean = nameHint.trim()
                if (clean.isEmpty() || clean.equals("Unknown Artist", ignoreCase = true)) return@launch
                runCatching { FlopyRepository.resolveArtistByName(clean, trackId, trackTitle) }
                    .getOrNull() ?: return@launch
            }
            _ui.update {
                it.copy(detailStack = it.detailStack + DetailScreen.Artist(resolvedId, nameHint))
            }
            val idx = _ui.value.detailStack.lastIndex
            runCatching { FlopyRepository.getArtist(resolvedId) }
                .onSuccess { detail ->
                    updateDetailAt(idx) {
                        if (it is DetailScreen.Artist && it.browseId == resolvedId) {
                            it.copy(titleHint = detail.name, data = detail, loading = false)
                        } else it
                    }
                }
                .onFailure { err ->
                    updateDetailAt(idx) {
                        if (it is DetailScreen.Artist && it.browseId == resolvedId) {
                            it.copy(loading = false, error = err.message)
                        } else it
                    }
                }
        }
    }

    fun openLikedCollection() {
        _ui.update { it.copy(detailStack = it.detailStack + DetailScreen.Liked()) }
        val idx = _ui.value.detailStack.lastIndex
        viewModelScope.launch {
            val tracks = runCatching { FlopyRepository.getLikedSongs() }.getOrDefault(emptyList())
            updateDetailAt(idx) {
                if (it is DetailScreen.Liked) it.copy(tracks = tracks, loading = false) else it
            }
        }
    }

    fun openHistoryCollection() {
        _ui.update { it.copy(detailStack = it.detailStack + DetailScreen.History()) }
        val idx = _ui.value.detailStack.lastIndex
        viewModelScope.launch {
            val tracks = runCatching { FlopyRepository.getHistory() }.getOrDefault(emptyList())
            updateDetailAt(idx) {
                if (it is DetailScreen.History) it.copy(tracks = tracks, loading = false) else it
            }
        }
    }

    fun openDownloadsCollection() {
        _ui.update { it.copy(detailStack = it.detailStack + DetailScreen.Downloads()) }
        val idx = _ui.value.detailStack.lastIndex
        viewModelScope.launch {
            val dls = runCatching { FlopyRepository.getDownloadedTracks() }.getOrDefault(emptyList())
            _ui.update { it.copy(downloadedTracks = dls) }
            updateDetailAt(idx) {
                if (it is DetailScreen.Downloads) it.copy(tracks = dls, loading = false) else it
            }
        }
    }

    fun openLocalPlaylist(pl: LocalPlaylistSummary) {
        _ui.update {
            it.copy(detailStack = it.detailStack + DetailScreen.LocalPlaylist(pl.id, pl.title))
        }
        val idx = _ui.value.detailStack.lastIndex
        viewModelScope.launch {
            val tracks = runCatching { FlopyRepository.getLocalPlaylistTracks(pl.id) }
                .getOrDefault(emptyList())
            updateDetailAt(idx) {
                if (it is DetailScreen.LocalPlaylist && it.id == pl.id) {
                    it.copy(tracks = tracks, loading = false)
                } else it
            }
        }
    }

    fun openStats() {
        _ui.update { it.copy(detailStack = it.detailStack + DetailScreen.Stats()) }
        val idx = _ui.value.detailStack.lastIndex
        val cal = Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, 0)
            set(Calendar.MINUTE, 0)
            set(Calendar.SECOND, 0)
            set(Calendar.MILLISECOND, 0)
        }
        val dayStart = cal.timeInMillis
        val weekStart = dayStart - 6L * 86_400_000L
        val monthStart = dayStart - 29L * 86_400_000L
        viewModelScope.launch {
            val stats = runCatching {
                FlopyRepository.getListeningStats(dayStart, weekStart, monthStart)
            }.getOrNull()
            val acctHist = runCatching { FlopyRepository.getAccountHistory() }.getOrDefault(emptyList())
            updateDetailAt(idx) {
                if (it is DetailScreen.Stats) {
                    it.copy(stats = stats, accountHistory = acctHist, loading = false)
                } else it
            }
        }
    }

    private fun updateDetailAt(idx: Int, transform: (DetailScreen) -> DetailScreen) {
        _ui.update { cur ->
            if (idx !in cur.detailStack.indices) return@update cur
            val next = cur.detailStack.toMutableList()
            next[idx] = transform(next[idx])
            cur.copy(detailStack = next)
        }
    }

    fun toggleLikeTrack(track: Track) {
        val targetLiked = !_ui.value.likedIds.contains(track.id)
        val optimistic = _ui.value.likedIds.toMutableSet().apply {
            if (targetLiked) add(track.id) else remove(track.id)
        }
        FlopyPlaybackService.likedTrackIds = optimistic
        _ui.update { it.copy(likedIds = optimistic) }

        viewModelScope.launch {
            runCatching { FlopyRepository.setLikeTrack(track, targetLiked) }
                .onSuccess { confirmed ->
                    val synced = _ui.value.likedIds.toMutableSet().apply {
                        if (confirmed) add(track.id) else remove(track.id)
                    }
                    FlopyPlaybackService.likedTrackIds = synced
                    _ui.update { it.copy(likedIds = synced) }
                    refreshLibraryMeta()
                }
                .onFailure {
                    val reverted = _ui.value.likedIds.toMutableSet().apply {
                        if (targetLiked) remove(track.id) else add(track.id)
                    }
                    FlopyPlaybackService.likedTrackIds = reverted
                    _ui.update { it.copy(likedIds = reverted) }
                }
        }
    }

    fun downloadTrack(track: Track) {
        if (_ui.value.downloadingIds.contains(track.id)) return
        _ui.update { it.copy(downloadingIds = it.downloadingIds + track.id) }
        viewModelScope.launch {
            runCatching { FlopyRepository.downloadTrack(track) }
                .onSuccess {
                    val rows = runCatching { FlopyRepository.getDownloadedTracks() }.getOrDefault(emptyList())
                    _ui.update { cur ->
                        cur.copy(
                            downloadedTracks = rows,
                            downloadingIds = cur.downloadingIds - track.id,
                            detailStack = cur.detailStack.map { d ->
                                if (d is DetailScreen.Downloads) d.copy(tracks = rows, loading = false) else d
                            },
                        )
                    }
                }
                .onFailure { err ->
                    _ui.update {
                        it.copy(
                            downloadingIds = it.downloadingIds - track.id,
                            snackbarMessage = err.message,
                        )
                    }
                }
        }
    }

    fun deleteDownloadedTrack(trackId: String) {
        viewModelScope.launch {
            runCatching { FlopyRepository.deleteDownloadedTrack(trackId) }
            val rows = runCatching { FlopyRepository.getDownloadedTracks() }.getOrDefault(emptyList())
            _ui.update { cur ->
                cur.copy(
                    downloadedTracks = rows,
                    detailStack = cur.detailStack.map { d ->
                        if (d is DetailScreen.Downloads) d.copy(tracks = rows, loading = false) else d
                    },
                )
            }
        }
    }

    fun createLocalPlaylist(title: String) {
        val clean = title.trim()
        if (clean.isEmpty()) return
        viewModelScope.launch {
            runCatching { FlopyRepository.createLocalPlaylist(clean) }
            refreshLibraryMeta()
        }
    }

    fun deleteLocalPlaylist(id: String) {
        viewModelScope.launch {
            runCatching { FlopyRepository.deleteLocalPlaylist(id) }
            _ui.update { cur ->
                cur.copy(detailStack = cur.detailStack.filterNot { it is DetailScreen.LocalPlaylist && it.id == id })
            }
            refreshLibraryMeta()
        }
    }

    fun openPlaylistPicker(track: Track?) {
        _ui.update { it.copy(playlistPickerTrack = track) }
    }

    fun addTrackToLocalPlaylist(playlistId: String, track: Track) {
        viewModelScope.launch {
            runCatching { FlopyRepository.addTrackToLocalPlaylist(playlistId, track) }
            _ui.update { it.copy(playlistPickerTrack = null) }
            refreshLibraryMeta()
        }
    }

    fun removeTrackFromLocalPlaylist(playlistId: String, trackId: String) {
        viewModelScope.launch {
            runCatching { FlopyRepository.removeTrackFromLocalPlaylist(playlistId, trackId) }
            val tracks = runCatching { FlopyRepository.getLocalPlaylistTracks(playlistId) }
                .getOrDefault(emptyList())
            _ui.update { cur ->
                cur.copy(
                    detailStack = cur.detailStack.map { d ->
                        if (d is DetailScreen.LocalPlaylist && d.id == playlistId) {
                            d.copy(tracks = tracks, loading = false)
                        } else d
                    },
                )
            }
            refreshLibraryMeta()
        }
    }

    fun testProxy(proxy: ProxyConfig) {
        _ui.update { it.copy(proxyTesting = true, proxyStatusText = null) }
        viewModelScope.launch {
            runCatching { FlopyRepository.testProxyConnection(proxy) }
                .onSuccess { res ->
                    _ui.update { it.copy(proxyTesting = false, proxyStatusText = res, proxyStatusIsError = false) }
                }
                .onFailure { err ->
                    _ui.update { it.copy(proxyTesting = false, proxyStatusText = err.message, proxyStatusIsError = true) }
                }
        }
    }

    fun applyProxy(proxy: ProxyConfig) {
        updatePreferences(_ui.value.prefs.copy(proxy = proxy))
        testProxy(proxy)
    }

    fun refreshCacheSize() {
        viewModelScope.launch(kotlinx.coroutines.Dispatchers.IO) {
            val ctx = getApplication<Application>()
            fun dirSize(dir: java.io.File): Long {
                if (!dir.exists()) return 0L
                if (dir.isFile) return dir.length()
                return dir.listFiles()?.sumOf { dirSize(it) } ?: 0L
            }
            val total = dirSize(ctx.cacheDir) + dirSize(java.io.File(ctx.filesDir, "flopy_cache"))
            _ui.update { it.copy(cacheSizeBytes = total) }
        }
    }

    fun clearAllCache(doneMsgPrefix: String) {
        viewModelScope.launch {
            val freed = runCatching { FlopyRepository.clearAppCache() }.getOrDefault(0L)
            clipCache.clear()
            refreshCacheSize()
            _ui.update {
                it.copy(
                    snackbarMessage = "$doneMsgPrefix: ${(freed / (1024.0 * 1024.0)).let { mb -> "%.1f MB".format(mb) }}",
                )
            }
        }
    }

    fun clearLyricsCache(doneMsg: String) {
        viewModelScope.launch {
            runCatching { FlopyRepository.clearLyricsCacheOnly() }
            _ui.update { it.copy(snackbarMessage = doneMsg) }
        }
    }

    fun setAuthOpen(open: Boolean) {
        _ui.update { it.copy(authOpen = open) }
    }

    fun setWebLoginOpen(open: Boolean) {
        _ui.update { it.copy(webLoginOpen = open) }
    }

    fun completeWebAuth(cookieHeader: String) {
        viewModelScope.launch {
            runCatching { FlopyRepository.saveWebAuthSession(cookieHeader) }
                .onSuccess { sess ->
                    _ui.update { it.copy(session = sess, webLoginOpen = false, authOpen = false) }
                    loadHome(reset = true)
                    refreshLibraryMeta()
                    refreshStatsSummary()
                    refreshCacheSize()
                }
                .onFailure { err ->
                    _ui.update { it.copy(webLoginOpen = false, snackbarMessage = err.message) }
                }
        }
    }

    fun importAuthToken(raw: String, onDone: (Boolean, String?) -> Unit) {
        viewModelScope.launch {
            runCatching { FlopyRepository.importAuthToken(raw) }
                .onSuccess { sess ->
                    _ui.update { it.copy(session = sess) }
                    loadHome(reset = true)
                    refreshLibraryMeta()
                    refreshStatsSummary()
                    refreshCacheSize()
                    onDone(true, null)
                }
                .onFailure { err -> onDone(false, err.message) }
        }
    }

    fun exportAuthToken(copiedMsg: String) {
        viewModelScope.launch {
            runCatching { FlopyRepository.exportAuthToken() }
                .onSuccess { token ->
                    val cm = getApplication<Application>().getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                    cm?.setPrimaryClip(ClipData.newPlainText("FlopyTubeM Token", token))
                    _ui.update { it.copy(snackbarMessage = copiedMsg) }
                }
                .onFailure { err ->
                    _ui.update { it.copy(snackbarMessage = err.message) }
                }
        }
    }

    fun logoutAccount() {
        viewModelScope.launch {
            runCatching { FlopyRepository.logoutAccount() }
                .onSuccess { sess ->
                    _ui.update { it.copy(session = sess, ytmLibrary = null) }
                    loadHome(reset = true)
                    refreshLibraryMeta()
                    refreshStatsSummary()
                    refreshCacheSize()
                }
        }
    }

    fun clearSnackbar() {
        _ui.update { it.copy(snackbarMessage = null) }
    }

    fun playItem(item: MediaItem, @Suppress("UNUSED_PARAMETER") siblingItems: List<MediaItem> = emptyList()) {
        when (item) {
            is MediaItem.Song -> playbackController.playTrack(item.track, emptyList())
            is MediaItem.Album -> openPlaylistOrAlbum(item.browseId, item.title)
            is MediaItem.Playlist -> openPlaylistOrAlbum(item.browseId, item.title)
            is MediaItem.Artist -> openArtist(item.browseId, item.title)
        }
    }
}
