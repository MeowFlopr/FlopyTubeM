@file:OptIn(ExperimentalSerializationApi::class)

package com.flopercin.flopytubem.core

import androidx.compose.runtime.Immutable
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonClassDiscriminator

@Serializable
enum class LikeStatus {
    NONE,
    LIKE,
    DISLIKE,
}

@Serializable
enum class SearchFilter {
    ALL,
    SONGS,
    VIDEOS,
    ALBUMS,
    ARTISTS,
    PLAYLISTS,
}

@Serializable
enum class PlaybackStatus {
    IDLE,
    RESOLVING,
    BUFFERING,
    PLAYING,
    PAUSED,
    ENDED,
    ERROR,
}

@Serializable
enum class RepeatMode {
    OFF,
    ALL,
    ONE,
}

@Serializable
enum class AudioQuality {
    AUTO,
    HIGH,
    MEDIUM,
    LOW,
}

@Serializable
enum class AppLanguage {
    RU,
    EN,
}

@Serializable
enum class ThemeMode {
    SYSTEM,
    LIGHT,
    DARK,
    AMOLED,
}

@Serializable
enum class PaletteSource {
    DYNAMIC_ALBUM_ART,
    DEFAULT_SEED,
    CUSTOM_SEED,
}

@Serializable
enum class SurfaceStyle {
    MATERIAL3_EXPRESSIVE,
    LIQUID_GLASS,
}

@Serializable
enum class AppIconStyle {
    AUTO_THEME,
    AURORA_GLASS,
    VINYL_STUDIO,
    M3_EXPRESSIVE,
    ARCTIC_FROST,
}

@Serializable
enum class ProxyMode {
    SYSTEM,
    DIRECT,
    HTTP,
    SOCKS5,
}

@Serializable
enum class DownloadFormat {
    MP3,
    ORIGINAL,
}

@Serializable
enum class CacheAudioMode {
    OFF,
    LIKED_ONLY,
    ALL,
}

@Serializable
enum class CloseBehavior {
    ASK,
    EXIT,
    TRAY,
}

@Serializable
enum class LyricsSource {
    NONE,
    YTM_TIMED,
    YTM_PLAIN,
    LRCLIB_SYNCED,
    LRCLIB_PLAIN,
    WHISPER_AI,
}

@Serializable
enum class LyricsProvider {
    AUTO,
    YTM,
    LRCLIB,
    NETEASE,
    LYRICS_OVH,
    WHISPER_AI,
}

@Immutable
@Serializable
data class LyricsSourceOption(
    val provider: LyricsProvider,
    val cached: Boolean = false,
    val synced: Boolean = false,
    val attribution: String? = null,
)

enum class ClipDisplayMode {
    ARTWORK,
    VIDEO,
    BACKGROUND,
}

@Immutable
@Serializable
data class ArtistRef(
    val id: String? = null,
    val name: String = "",
)

@Immutable
@Serializable
data class AlbumRef(
    val id: String? = null,
    val name: String = "",
)

@Immutable
@Serializable
data class Track(
    val id: String,
    val title: String,
    val artists: List<ArtistRef> = emptyList(),
    val album: AlbumRef? = null,
    val durationSeconds: Long? = null,
    val thumbnailUrl: String? = null,
    val isExplicit: Boolean = false,
    val likeStatus: LikeStatus = LikeStatus.NONE,
    val playlistId: String? = null,
    val setVideoId: String? = null,
) {
    fun artistDisplay(): String {
        val joined = artists.mapNotNull { it.name.trim().takeIf(String::isNotEmpty) }
        return if (joined.isEmpty()) "Unknown Artist" else joined.joinToString(", ")
    }
}

@Immutable
@Serializable
@JsonClassDiscriminator("kind")
sealed class MediaItem {
    @Serializable
    @SerialName("song")
    data class Song(val track: Track) : MediaItem()

    @Serializable
    @SerialName("album")
    data class Album(
        val browseId: String,
        val title: String,
        val subtitle: String = "",
        val thumbnailUrl: String? = null,
        val year: String? = null,
        val playlistId: String? = null,
    ) : MediaItem()

    @Serializable
    @SerialName("playlist")
    data class Playlist(
        val browseId: String,
        val playlistId: String,
        val title: String,
        val subtitle: String = "",
        val thumbnailUrl: String? = null,
    ) : MediaItem()

    @Serializable
    @SerialName("artist")
    data class Artist(
        val browseId: String,
        val title: String,
        val subtitle: String = "",
        val thumbnailUrl: String? = null,
    ) : MediaItem()
}

@Immutable
@Serializable
data class BrowseSection(
    val title: String,
    val strapline: String? = null,
    val items: List<MediaItem> = emptyList(),
    val browseId: String? = null,
    val params: String? = null,
)

@Immutable
@Serializable
data class HomePage(
    val sections: List<BrowseSection> = emptyList(),
    val continuation: String? = null,
)

@Immutable
@Serializable
data class PlaylistDetail(
    val browseId: String,
    val playlistId: String,
    val title: String,
    val subtitle: String? = null,
    val description: String? = null,
    val thumbnailUrl: String? = null,
    val artists: List<ArtistRef> = emptyList(),
    val tracks: List<Track> = emptyList(),
    val continuation: String? = null,
)

@Immutable
@Serializable
data class ArtistDetail(
    val browseId: String,
    val name: String,
    val description: String? = null,
    val subscriberText: String? = null,
    val thumbnailUrl: String? = null,
    val sections: List<BrowseSection> = emptyList(),
)

@Immutable
@Serializable
data class SearchPage(
    val sections: List<BrowseSection> = emptyList(),
    val items: List<MediaItem> = emptyList(),
    val continuation: String? = null,
)

@Immutable
@Serializable
data class AccountSession(
    val cookieHeader: String = "",
    val visitorData: String? = null,
    val dataSyncId: String? = null,
    val accountName: String? = null,
    val accountHandle: String? = null,
    val avatarUrl: String? = null,
) {
    val isAuthenticated: Boolean
        get() = cookieHeader.isNotBlank() &&
            (cookieHeader.contains("SAPISID=") ||
                cookieHeader.contains("__Secure-3PAPISID=") ||
                cookieHeader.contains("__Secure-1PAPISID="))
}

@Immutable
@Serializable
data class ResolvedStream(
    val videoId: String,
    val url: String,
    val mimeType: String,
    val itag: Int,
    val bitrateBps: Long,
    val codec: String,
    val loudnessDb: Double? = null,
    val expiresAtEpochMs: Long,
    val clientUsed: String,
    val userAgent: String,
    val durationMs: Long? = null,
    val origin: String? = null,
    val referer: String? = null,
)

@Immutable
@Serializable
data class ResolvedVideoStream(
    val videoId: String,
    val url: String,
    val mimeType: String,
    val qualityLabel: String,
    val width: Int,
    val height: Int,
    val userAgent: String,
    val origin: String? = null,
    val referer: String? = null,
)

@Immutable
@Serializable
data class LyricsLine(
    val startTimeMs: Long,
    val endTimeMs: Long? = null,
    val text: String,
)

@Immutable
@Serializable
data class LyricsData(
    val trackId: String,
    val lines: List<LyricsLine> = emptyList(),
    val plainText: String? = null,
    val source: LyricsSource = LyricsSource.NONE,
    val attribution: String? = null,
    val isInstrumental: Boolean = false,
    val provider: LyricsProvider? = null,
)

@Immutable
@Serializable
data class ProxyConfig(
    val mode: ProxyMode = ProxyMode.SYSTEM,
    val host: String = "",
    val port: Int = 8080,
    val username: String? = null,
    val password: String? = null,
)

@Immutable
@Serializable
data class DownloadedTrack(
    val track: Track,
    val filePath: String,
    val fileSizeBytes: Long,
    val mimeType: String,
    val downloadedAt: Long,
)

@Immutable
@Serializable
data class WhisperModelStatus(
    val id: String,
    val displayName: String = "",
    val fileName: String,
    val approxMb: Long,
    val installed: Boolean,
    val sizeBytes: Long,
    val path: String,
    val recommended: Boolean = false,
    val badge: String = "",
    val descriptionRu: String = "",
    val descriptionEn: String = "",
    val speedTier: String = "medium",
    val qualityTier: String = "good",
    val languagesSummary: String = "",
    val engine: String = "whisper.cpp",
)

@Immutable
@Serializable
data class CustomEqPreset(
    val id: String,
    val name: String,
    val bandsDb: List<Float> = listOf(0f, 0f, 0f, 0f, 0f),
    val bassBoost: Float = 0f,
    val reverbAmount: Float = 0f,
    val spatialWidth: Float = 0f,
    val speed: Float = 1.0f,
)

@Immutable
@Serializable
data class EqSettings(
    val enabled: Boolean = false,
    val preset: String = "FLAT",
    val bandsDb: List<Float> = listOf(0f, 0f, 0f, 0f, 0f),
    val bassBoost: Float = 0f,
    val reverbAmount: Float = 0f,
    val spatialWidth: Float = 0f,
    val speed: Float = 1.0f,
)

@Immutable
@Serializable
data class UserPreferences(
    val language: AppLanguage = AppLanguage.RU,
    val contentLanguage: String = "ru",
    val contentCountry: String = "RU",
    val themeMode: ThemeMode = ThemeMode.DARK,
    val paletteSource: PaletteSource = PaletteSource.DYNAMIC_ALBUM_ART,
    val customSeedHex: String = "#7C5CFF",
    val surfaceStyle: SurfaceStyle = SurfaceStyle.MATERIAL3_EXPRESSIVE,
    val windowMica: Boolean = true,
    val winterTheme: Boolean = false,
    val customCursor: Boolean = false,
    val appIcon: AppIconStyle = AppIconStyle.AUTO_THEME,
    val audioQuality: AudioQuality = AudioQuality.HIGH,
    val volumeNormalization: Boolean = true,
    val crossfadeSeconds: Int = 0,
    val gaplessEnabled: Boolean = true,
    val outputDeviceName: String? = null,
    val downloadDir: String? = null,
    val downloadFormat: DownloadFormat = DownloadFormat.ORIGINAL,
    val downloadSubfolders: Boolean = true,
    val downloadEmbedCover: Boolean = true,
    val lyricsOffsetMs: Int = 0,
    val whisperModel: String = "small-q5_1",
    val whisperLanguage: String = "auto",
    val lyricsSources: List<LyricsProvider> = listOf(
        LyricsProvider.YTM,
        LyricsProvider.LRCLIB,
        LyricsProvider.NETEASE,
        LyricsProvider.LYRICS_OVH,
    ),
    val whisperAutoFallback: Boolean = false,
    val whisperUseVad: Boolean = true,
    val whisperVocalSeparation: Boolean = false,
    val whisperSmartModel: Boolean = false,
    val closeBehavior: CloseBehavior = CloseBehavior.ASK,
    val closeToTray: Boolean = false,
    val launchAnimation: Boolean = true,
    val discordOrSmtc: Boolean = true,
    val cacheMaxMb: Int = 512,
    val cacheAudioMode: CacheAudioMode = CacheAudioMode.OFF,
    val cacheLyrics: Boolean = true,
    val prefetchClips: Boolean = false,
    val cacheConfigured: Boolean = false,
    val autoplayRadio: Boolean = true,
    val eq: EqSettings = EqSettings(),
    val customEqPresets: List<CustomEqPreset> = emptyList(),
    val proxy: ProxyConfig = ProxyConfig(),
)

@Immutable
@Serializable
data class LocalPlaylistSummary(
    val id: String,
    val title: String,
    val description: String? = null,
    val createdAt: Long,
    val trackCount: Int,
)

@Immutable
@Serializable
data class LastPlaybackState(
    val track: Track,
    val positionMs: Long,
    val updatedAt: Long,
)

@Immutable
@Serializable
data class TrackPlayStat(
    val track: Track,
    val playCount: Long,
    val totalListenedMs: Long,
    val lastPlayedAt: Long,
)

@Immutable
@Serializable
data class ArtistPlayStat(
    val name: String,
    val totalListenedMs: Long,
    val playCount: Long,
)

@Immutable
@Serializable
data class ListeningStats(
    val todayMs: Long,
    val weekMs: Long,
    val monthMs: Long,
    val allTimeMs: Long,
    val totalPlays: Long,
    val favoriteTrack: TrackPlayStat? = null,
    val topTracks: List<TrackPlayStat> = emptyList(),
    val topArtists: List<ArtistPlayStat> = emptyList(),
)

@Immutable
@Serializable
data class StartupResumeInfo(
    val lastLocal: LastPlaybackState? = null,
    val accountRecent: Track? = null,
)

@Serializable
data class NextQueueResult(
    val tracks: List<Track> = emptyList(),
    val lyricsBrowseId: String? = null,
    val continuation: String? = null,
    val title: String? = null,
)

@Serializable
data class BootstrapPayload(
    val preferences: UserPreferences,
    val session: AccountSession,
    val defaultDownloadDir: String,
)

@Immutable
@Serializable
data class SyncPlaybackPayload(
    val queue: List<Track> = emptyList(),
    val currentIndex: Int = -1,
    val positionMs: Long = 0L,
    val isPlaying: Boolean = false,
    val queueSource: String? = null,
    val sentAtMs: Long = 0L,
)

@Immutable
@Serializable
data class SyncPeer(
    val deviceId: String,
    val deviceName: String,
    val platform: String,
    val ip: String,
    val port: Int,
    val currentTrackTitle: String? = null,
    val currentArtist: String? = null,
    val isPlaying: Boolean = false,
    val lastSeenMs: Long = 0L,
    val hasAccount: Boolean = false,
    val candidateIps: List<String> = emptyList(),
)

@Immutable
@Serializable
data class PairingInfo(
    val code: String,
    val ip: String,
    val candidateIps: List<String> = emptyList(),
    val port: Int,
    val deviceName: String,
    val platform: String,
    val deepLink: String,
    val qrSvg: String = "",
    val hasAccount: Boolean = false,
    val expiresAtMs: Long = 0L,
)

@Immutable
@Serializable
data class PairClaimResult(
    val peer: SyncPeer,
    val accountReceived: Boolean = false,
    val accountName: String? = null,
)

@Immutable
@Serializable
data class SyncBundleSummary(
    val presetsCount: Int = 0,
    val playlistsCount: Int = 0,
    val addedTracks: Int = 0,
)

@Immutable
@Serializable
data class SyncStateUpdateResult(
    val pendingHandoff: SyncPlaybackPayload? = null,
    val bundleApplied: Boolean = false,
    val sessionUpdated: Boolean = false,
    val session: AccountSession? = null,
)

@Immutable
data class PlaybackUiState(
    val currentTrack: Track? = null,
    val queue: List<Track> = emptyList(),
    val currentIndex: Int = -1,
    val status: PlaybackStatus = PlaybackStatus.IDLE,
    val durationMs: Long = 0L,
    val isShuffleEnabled: Boolean = false,
    val repeatMode: RepeatMode = RepeatMode.OFF,
    val activeStream: ResolvedStream? = null,
    val errorMessage: String? = null,
    val queueSource: String? = null,
    val sleepTimerEndEpochMs: Long? = null,
    val sleepAfterTrack: Boolean = false,
)

@Immutable
data class PlaybackProgress(
    val positionMs: Long = 0L,
    val durationMs: Long = 0L,
    val anchorWallMs: Long = 0L,
)

fun upgradeThumbUrl(url: String?, maxSize: Int = 1000): String? {
    if (url.isNullOrBlank()) return null
    val normalized = if (url.startsWith("//")) "https:$url" else url
    if (normalized.contains("googleusercontent.com") || normalized.contains("ggpht.com")) {
        val wRegex = Regex("=w\\d+-h\\d+[^?]*")
        if (wRegex.containsMatchIn(normalized)) {
            return wRegex.replace(normalized, "=w$maxSize-h$maxSize-l92-rj")
        }
        val sRegex = Regex("=s\\d+")
        if (sRegex.containsMatchIn(normalized)) {
            return sRegex.replace(normalized, "=s$maxSize")
        }
    }
    if (normalized.contains("ytimg.com") || normalized.contains("img.youtube.com")) {
        val target = if (maxSize <= 320) "mqdefault" else "hqdefault"
        return normalized
            .replace("/default.jpg", "/$target.jpg")
            .replace("/mqdefault.jpg", "/$target.jpg")
            .replace("/default.webp", "/$target.webp")
            .replace("/mqdefault.webp", "/$target.webp")
    }
    return normalized
}

fun formatMs(ms: Long): String {
    val totalSec = (ms / 1000L).coerceAtLeast(0L)
    val m = totalSec / 60L
    val s = totalSec % 60L
    return "%d:%02d".format(m, s)
}

fun formatListenDuration(ms: Long, lang: AppLanguage): String {
    val totalMin = (ms.coerceAtLeast(0L) / 60_000L)
    val hours = totalMin / 60L
    val mins = totalMin % 60L
    return when {
        hours > 0L -> if (lang == AppLanguage.RU) "$hours ч $mins мин" else "${hours}h ${mins}m"
        totalMin > 0L -> if (lang == AppLanguage.RU) "$totalMin мин" else "${totalMin}m"
        else -> {
            val secs = ms.coerceAtLeast(0L) / 1000L
            if (lang == AppLanguage.RU) "$secs сек" else "${secs}s"
        }
    }
}
