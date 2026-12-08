package com.flopercin.flopytubem.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.decodeFromJsonElement

object FlopyRepository {
    val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
        explicitNulls = false
    }

    @Serializable
    private data class RpcResponse(
        val ok: Boolean,
        val data: JsonElement? = null,
        val error: String? = null,
    )

    private suspend inline fun <reified T> invoke(
        command: String,
        argsJson: String = "{}",
    ): T = withContext(Dispatchers.IO) {
        val raw = NativeBridge.nativeInvoke(command, argsJson)
        val parsed = json.decodeFromString<RpcResponse>(raw)
        if (!parsed.ok) {
            throw IllegalStateException(parsed.error ?: "Unknown native error ($command)")
        }
        val dataEl = parsed.data ?: kotlinx.serialization.json.JsonNull
        json.decodeFromJsonElement(dataEl)
    }

    private suspend fun invokeUnit(command: String, argsJson: String = "{}") {
        withContext(Dispatchers.IO) {
            val raw = NativeBridge.nativeInvoke(command, argsJson)
            val parsed = json.decodeFromString<RpcResponse>(raw)
            if (!parsed.ok) {
                throw IllegalStateException(parsed.error ?: "Unknown native error ($command)")
            }
        }
    }

    @Serializable
    private data class ContinuationArgs(val continuation: String? = null)

    @Serializable
    private data class SearchArgs(
        val query: String,
        val filter: SearchFilter,
        val continuation: String? = null,
    )

    @Serializable
    private data class QueryArgs(val query: String)

    @Serializable
    private data class BrowseContArgs(val browseId: String, val continuation: String? = null)

    @Serializable
    private data class BrowseArgs(val browseId: String)

    @Serializable
    private data class ResolveArtistArgs(
        val name: String,
        val trackId: String? = null,
        val trackTitle: String? = null,
    )

    @Serializable
    private data class PrefsArgs(val prefs: UserPreferences)

    @Serializable
    private data class ProxyArgs(val proxy: ProxyConfig)

    @Serializable
    private data class TitleArgs(val title: String)

    @Serializable
    private data class PlaylistIdArgs(val playlistId: String)

    @Serializable
    private data class AddToPlaylistArgs(val playlistId: String, val track: Track)

    @Serializable
    private data class RemoveFromPlaylistArgs(val playlistId: String, val trackId: String)

    @Serializable
    private data class TrackArgs(val track: Track)

    @Serializable
    private data class SetLikeArgs(val track: Track, val liked: Boolean)

    @Serializable
    private data class StatsArgs(
        val dayStartMs: Long,
        val weekStartMs: Long,
        val monthStartMs: Long,
    )

    @Serializable
    private data class NextQueueArgs(
        val videoId: String,
        val playlistId: String? = null,
        val continuation: String? = null,
    )

    @Serializable
    private data class ResolveAudioArgs(
        val videoId: String,
        val quality: AudioQuality,
        val forceRefresh: Boolean = false,
    )

    @Serializable
    private data class VideoIdArgs(val videoId: String)

    @Serializable
    private data class TrackIdArgs(val trackId: String)

    @Serializable
    private data class LyricsArgs(
        val track: Track,
        val forceRefresh: Boolean = false,
        val provider: LyricsProvider = LyricsProvider.AUTO,
    )

    @Serializable
    private data class TranscribeArgs(
        val track: Track,
        val model: String? = null,
        val language: String? = null,
    )

    @Serializable
    private data class AlignPlainArgs(
        val track: Track,
        val plainText: String,
        val sourceLabel: String? = null,
        val model: String? = null,
        val language: String? = null,
    )

    @Serializable
    private data class ModelArgs(val model: String)

    @Serializable
    private data class ListeningMsArgs(
        val track: Track,
        val deltaMs: Long,
        val positionMs: Long,
    )

    @Serializable
    private data class WebAuthArgs(val cookieHeader: String)

    @Serializable
    private data class RawInputArgs(val rawInput: String)

    @Serializable
    private data class ProbePeerArgs(val host: String, val port: Int)

    @Serializable
    private data class UpdateLanSyncArgs(
        val deviceName: String? = null,
        val queue: List<Track>,
        val currentIndex: Int,
        val positionMs: Long,
        val isPlaying: Boolean,
        val queueSource: String? = null,
    )

    @Serializable
    private data class SendHandoffArgs(
        val peerId: String,
        val payload: SyncPlaybackPayload,
    )

    @Serializable
    private data class PeerIdArgs(val peerId: String)

    @Serializable
    private data class SyncDataArgs(val peerId: String, val push: Boolean)

    @Serializable
    private data class RefreshArgs(val refresh: Boolean = false)

    @Serializable
    private data class ClaimPairingArgs(val hosts: List<String>, val port: Int, val code: String)

    @Serializable
    private data class PairCodeArgs(val code: String)

    suspend fun getBootstrapState(): BootstrapPayload = invoke("get_bootstrap_state")

    suspend fun savePreferences(prefs: UserPreferences): UserPreferences =
        invoke("save_preferences", json.encodeToString(PrefsArgs(prefs)))

    suspend fun testProxyConnection(proxy: ProxyConfig): String =
        invoke("test_proxy_connection", json.encodeToString(ProxyArgs(proxy)))

    suspend fun clearAppCache(): Long = invoke("clear_app_cache")

    suspend fun clearLyricsCacheOnly() = invokeUnit("clear_lyrics_cache_only")

    suspend fun getHome(continuation: String? = null): HomePage =
        invoke("get_home", json.encodeToString(ContinuationArgs(continuation)))

    suspend fun getExplore(): HomePage = invoke("get_explore")

    suspend fun getSearch(
        query: String,
        filter: SearchFilter,
        continuation: String? = null,
    ): SearchPage = invoke("get_search", json.encodeToString(SearchArgs(query, filter, continuation)))

    suspend fun getSearchSuggestions(query: String): List<String> =
        invoke("get_search_suggestions", json.encodeToString(QueryArgs(query)))

    suspend fun getSearchHistory(): List<String> = invoke("get_search_history")

    suspend fun deleteSearchHistoryItem(query: String) =
        invokeUnit("delete_search_history_item", json.encodeToString(QueryArgs(query)))

    suspend fun clearSearchHistory() = invokeUnit("clear_search_history")

    suspend fun getPlaylist(browseId: String, continuation: String? = null): PlaylistDetail =
        invoke("get_playlist", json.encodeToString(BrowseContArgs(browseId, continuation)))

    suspend fun getArtist(browseId: String): ArtistDetail =
        invoke("get_artist", json.encodeToString(BrowseArgs(browseId)))

    suspend fun resolveArtistByName(
        name: String,
        trackId: String? = null,
        trackTitle: String? = null,
    ): String? =
        invoke(
            "resolve_artist_by_name",
            json.encodeToString(ResolveArtistArgs(name, trackId, trackTitle)),
        )

    suspend fun getLibraryPlaylists(): HomePage = invoke("get_library_playlists")

    suspend fun getLikedSongs(): List<Track> = invoke("get_liked_songs")

    suspend fun getHistory(): List<Track> = invoke("get_history")

    suspend fun getLocalPlaylists(): List<LocalPlaylistSummary> = invoke("get_local_playlists")

    suspend fun createLocalPlaylist(title: String): String =
        invoke("create_local_playlist", json.encodeToString(TitleArgs(title)))

    suspend fun deleteLocalPlaylist(playlistId: String) =
        invokeUnit("delete_local_playlist", json.encodeToString(PlaylistIdArgs(playlistId)))

    suspend fun getLocalPlaylistTracks(playlistId: String): List<Track> =
        invoke("get_local_playlist_tracks", json.encodeToString(PlaylistIdArgs(playlistId)))

    suspend fun addTrackToLocalPlaylist(playlistId: String, track: Track) =
        invokeUnit("add_track_to_local_playlist", json.encodeToString(AddToPlaylistArgs(playlistId, track)))

    suspend fun removeTrackFromLocalPlaylist(playlistId: String, trackId: String) =
        invokeUnit(
            "remove_track_from_local_playlist",
            json.encodeToString(RemoveFromPlaylistArgs(playlistId, trackId)),
        )

    suspend fun toggleLikeTrack(track: Track): Boolean =
        invoke("toggle_like_track", json.encodeToString(TrackArgs(track)))

    suspend fun setLikeTrack(track: Track, liked: Boolean): Boolean =
        invoke("set_like_track", json.encodeToString(SetLikeArgs(track, liked)))

    suspend fun getListeningStats(
        dayStartMs: Long,
        weekStartMs: Long,
        monthStartMs: Long,
    ): ListeningStats =
        invoke("get_listening_stats", json.encodeToString(StatsArgs(dayStartMs, weekStartMs, monthStartMs)))

    suspend fun getStartupResumeInfo(): StartupResumeInfo = invoke("get_startup_resume_info")

    suspend fun getAccountHistory(): List<Track> = invoke("get_account_history")

    suspend fun getNextQueue(
        videoId: String,
        playlistId: String? = null,
        continuation: String? = null,
    ): NextQueueResult =
        invoke("get_next_queue", json.encodeToString(NextQueueArgs(videoId, playlistId, continuation)))

    suspend fun resolveAudioStream(
        videoId: String,
        quality: AudioQuality = AudioQuality.HIGH,
        forceRefresh: Boolean = false,
    ): ResolvedStream =
        invoke("resolve_audio_stream", json.encodeToString(ResolveAudioArgs(videoId, quality, forceRefresh)))

    suspend fun resolveVideoStream(videoId: String): ResolvedVideoStream =
        invoke("resolve_video_stream", json.encodeToString(VideoIdArgs(videoId)))

    suspend fun getLyrics(
        track: Track,
        forceRefresh: Boolean = false,
        provider: LyricsProvider = LyricsProvider.AUTO,
    ): LyricsData =
        invoke("get_lyrics", json.encodeToString(LyricsArgs(track, forceRefresh, provider)))

    suspend fun getLyricsSources(trackId: String): List<LyricsSourceOption> =
        invoke("get_lyrics_sources", json.encodeToString(TrackIdArgs(trackId)))

    suspend fun getWhisperModels(): List<WhisperModelStatus> =
        invoke("get_whisper_models")

    suspend fun downloadWhisperModel(model: String): WhisperModelStatus =
        invoke("download_whisper_model", json.encodeToString(ModelArgs(model)))

    suspend fun deleteWhisperModel(model: String) =
        invokeUnit("delete_whisper_model", json.encodeToString(ModelArgs(model)))

    suspend fun transcribeLyricsAi(
        track: Track,
        model: String? = null,
        language: String? = null,
    ): LyricsData =
        invoke("transcribe_lyrics_ai", json.encodeToString(TranscribeArgs(track, model, language)))

    suspend fun alignPlainLyricsAi(
        track: Track,
        plainText: String,
        sourceLabel: String? = null,
        model: String? = null,
        language: String? = null,
    ): LyricsData =
        invoke(
            "align_plain_lyrics_ai",
            json.encodeToString(AlignPlainArgs(track, plainText, sourceLabel, model, language)),
        )

    suspend fun recordPlayback(track: Track) =
        invokeUnit("record_playback", json.encodeToString(TrackArgs(track)))

    suspend fun recordPlayStart(track: Track) =
        invokeUnit("record_play_start", json.encodeToString(TrackArgs(track)))

    suspend fun recordListeningMs(track: Track, deltaMs: Long, positionMs: Long) =
        invokeUnit("record_listening_ms", json.encodeToString(ListeningMsArgs(track, deltaMs, positionMs)))

    suspend fun getDownloadedTracks(): List<DownloadedTrack> = invoke("get_downloaded_tracks")

    suspend fun getDownloadedTrackPath(trackId: String): String? =
        invoke("get_downloaded_track_path", json.encodeToString(TrackIdArgs(trackId)))

    suspend fun downloadTrack(track: Track): DownloadedTrack =
        invoke("download_track", json.encodeToString(TrackArgs(track)))

    suspend fun deleteDownloadedTrack(trackId: String) =
        invokeUnit("delete_downloaded_track", json.encodeToString(TrackIdArgs(trackId)))

    suspend fun saveWebAuthSession(cookieHeader: String): AccountSession =
        invoke("save_web_auth_session", json.encodeToString(WebAuthArgs(cookieHeader)))

    suspend fun importAuthToken(rawInput: String): AccountSession =
        invoke("import_auth_token", json.encodeToString(RawInputArgs(rawInput)))

    suspend fun exportAuthToken(): String = invoke("export_auth_token")

    suspend fun logoutAccount(): AccountSession = invoke("logout_account")

    suspend fun getLanSyncStatus(): SyncPeer = invoke("get_lan_sync_status")

    suspend fun getLanPeers(): List<SyncPeer> = invoke("get_lan_peers")

    suspend fun probeLanPeer(host: String, port: Int): SyncPeer =
        invoke("probe_lan_peer", json.encodeToString(ProbePeerArgs(host, port)))

    suspend fun updateLanSyncState(
        deviceName: String?,
        queue: List<Track>,
        currentIndex: Int,
        positionMs: Long,
        isPlaying: Boolean,
        queueSource: String?,
    ): SyncStateUpdateResult = invoke(
        "update_lan_sync_state",
        json.encodeToString(
            UpdateLanSyncArgs(deviceName, queue, currentIndex, positionMs, isPlaying, queueSource),
        ),
    )

    suspend fun sendPlaybackHandoff(peerId: String, payload: SyncPlaybackPayload) =
        invokeUnit("send_playback_handoff", json.encodeToString(SendHandoffArgs(peerId, payload)))

    suspend fun pullPlaybackHandoff(peerId: String): SyncPlaybackPayload? =
        invoke("pull_playback_handoff", json.encodeToString(PeerIdArgs(peerId)))

    suspend fun syncDataWithPeer(peerId: String, push: Boolean): SyncBundleSummary =
        invoke("sync_data_with_peer", json.encodeToString(SyncDataArgs(peerId, push)))

    suspend fun getPairingInfo(refresh: Boolean = false): PairingInfo =
        invoke("get_pairing_info", json.encodeToString(RefreshArgs(refresh)))

    suspend fun claimPairing(hosts: List<String>, port: Int, code: String): PairClaimResult =
        invoke("claim_pairing", json.encodeToString(ClaimPairingArgs(hosts, port, code)))

    suspend fun pairByCode(code: String): PairClaimResult =
        invoke("pair_by_code", json.encodeToString(PairCodeArgs(code)))

    suspend fun shareAccountToPeer(peerId: String): String =
        invoke("share_account_to_peer", json.encodeToString(PeerIdArgs(peerId)))
}
