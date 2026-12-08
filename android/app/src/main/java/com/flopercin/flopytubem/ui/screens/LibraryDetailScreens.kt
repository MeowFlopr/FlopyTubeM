@file:OptIn(ExperimentalMaterial3Api::class)

package com.flopercin.flopytubem.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import com.flopercin.flopytubem.core.*
import com.flopercin.flopytubem.ui.DetailScreen
import com.flopercin.flopytubem.ui.FlopyUiState
import com.flopercin.flopytubem.ui.FlopyViewModel
import com.flopercin.flopytubem.ui.components.FlopySurfaceCard
import com.flopercin.flopytubem.ui.components.TrackRowItem

@Composable
fun LibraryScreen(
    ui: FlopyUiState,
    strings: AppStrings,
    vm: FlopyViewModel,
) {
    var createDialogOpen by remember { mutableStateOf(false) }
    var newPlTitle by remember { mutableStateOf("") }
    var refreshing by remember { mutableStateOf(false) }

    PullToRefreshBox(
        isRefreshing = refreshing,
        onRefresh = {
            refreshing = true
            vm.refreshLibraryMeta()
            vm.refreshStatsSummary()
            refreshing = false
        },
        modifier = Modifier.fillMaxSize(),
    ) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = 150.dp),
        ) {
            item(key = "lib_header") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 14.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(strings.library, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.ExtraBold)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        FilledTonalIconButton(onClick = { createDialogOpen = true }) {
                            Icon(Icons.Rounded.Add, contentDescription = strings.createPlaylist)
                        }
                        FilledTonalIconButton(onClick = {
                            vm.refreshLibraryMeta()
                            vm.refreshStatsSummary()
                        }) {
                            Icon(Icons.Rounded.Refresh, contentDescription = strings.retry)
                        }
                    }
                }
            }

            item(key = "lib_tiles") {
                val st = ui.statsSummary
                val statsSub = if (st != null && st.allTimeMs > 0L) {
                    "${formatListenDuration(st.todayMs, ui.prefs.language)} · ${formatListenDuration(st.allTimeMs, ui.prefs.language)}"
                } else {
                    strings.statsTitle
                }
                Column(
                    modifier = Modifier.padding(horizontal = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        CollectionTile(
                            title = strings.likedSongs,
                            subtitle = "${ui.likedTracks.size} ${strings.tracksCount}",
                            icon = Icons.Rounded.Favorite,
                            modifier = Modifier.weight(1f),
                            onClick = { vm.openLikedCollection() },
                        )
                        CollectionTile(
                            title = strings.recentHistory,
                            subtitle = strings.queue,
                            icon = Icons.Rounded.History,
                            modifier = Modifier.weight(1f),
                            onClick = { vm.openHistoryCollection() },
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        CollectionTile(
                            title = strings.downloadsTitle,
                            subtitle = "${ui.downloadedTracks.size} ${strings.tracksCount}",
                            icon = Icons.Rounded.DownloadDone,
                            modifier = Modifier.weight(1f),
                            onClick = { vm.openDownloadsCollection() },
                        )
                        CollectionTile(
                            title = strings.openStats,
                            subtitle = statsSub,
                            icon = Icons.Rounded.BarChart,
                            modifier = Modifier.weight(1f),
                            onClick = { vm.openStats() },
                        )
                    }
                }
            }

            if (ui.likedTracks.isNotEmpty()) {
                item(key = "lib_shuffle") {
                    Spacer(Modifier.height(10.dp))
                    FilledTonalButton(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp),
                        onClick = {
                            val shuffled = ui.likedTracks.shuffled()
                            vm.playbackController.playTrack(shuffled.first(), shuffled)
                        },
                    ) {
                        Icon(Icons.Rounded.Shuffle, null)
                        Spacer(Modifier.width(8.dp))
                        Text(strings.shuffleLiked)
                    }
                }
            }

            item(key = "lib_local_title") {
                Text(
                    text = strings.localPlaylists,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 14.dp),
                )
            }

            itemsIndexed(ui.localPlaylists, key = { _, it -> "lpl_${it.id}" }) { _, pl ->
                ListItem(
                    headlineContent = { Text(pl.title, fontWeight = FontWeight.SemiBold) },
                    supportingContent = { Text("${pl.trackCount} ${strings.tracksCount}") },
                    leadingContent = {
                        Box(
                            modifier = Modifier
                                .size(46.dp)
                                .clip(RoundedCornerShape(12.dp))
                                .background(MaterialTheme.colorScheme.primaryContainer),
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(Icons.AutoMirrored.Rounded.QueueMusic, null, tint = MaterialTheme.colorScheme.onPrimaryContainer)
                        }
                    },
                    trailingContent = {
                        IconButton(onClick = { vm.deleteLocalPlaylist(pl.id) }) {
                            Icon(Icons.Rounded.DeleteOutline, contentDescription = strings.deletePlaylist)
                        }
                    },
                    colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                    modifier = Modifier.animateItem().clickable { vm.openLocalPlaylist(pl) },
                )
            }

            val ytmSections = ui.ytmLibrary?.sections.orEmpty()
            if (ytmSections.isNotEmpty()) {
                item(key = "lib_ytm_title") {
                    Text(
                        text = strings.ytmPlaylists,
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
                    )
                }
                itemsIndexed(ytmSections, key = { i, sec -> "ytm_${sec.title}_$i" }) { _, sec ->
                    BrowseSectionBlock(
                        section = sec,
                        onItemClick = { item -> vm.playItem(item, sec.items) },
                    )
                }
            }
        }
    }

    if (createDialogOpen) {
        AlertDialog(
            onDismissRequest = { createDialogOpen = false },
            title = { Text(strings.createPlaylist) },
            text = {
                OutlinedTextField(
                    value = newPlTitle,
                    onValueChange = { newPlTitle = it },
                    placeholder = { Text(strings.newPlaylistName) },
                    singleLine = true,
                )
            },
            confirmButton = {
                Button(onClick = {
                    vm.createLocalPlaylist(newPlTitle)
                    newPlTitle = ""
                    createDialogOpen = false
                }) { Text(strings.create) }
            },
            dismissButton = {
                TextButton(onClick = { createDialogOpen = false }) { Text(strings.cancel) }
            },
            shape = RoundedCornerShape(24.dp),
        )
    }
}

@Composable
private fun CollectionTile(
    title: String,
    subtitle: String,
    icon: ImageVector,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    FlopySurfaceCard(
        modifier = modifier,
        shape = RoundedCornerShape(18.dp),
        onClick = onClick,
    ) {
        Row(
            modifier = Modifier.padding(14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(40.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.primaryContainer),
                contentAlignment = Alignment.Center,
            ) {
                Icon(icon, null, tint = MaterialTheme.colorScheme.onPrimaryContainer)
            }
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(subtitle, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

@Composable
fun DetailOverlayScreen(
    detail: DetailScreen,
    ui: FlopyUiState,
    playback: PlaybackUiState,
    strings: AppStrings,
    vm: FlopyViewModel,
) {
    val downloadedSet = remember(ui.downloadedTracks) { ui.downloadedTracks.map { it.track.id }.toSet() }
    val title = when (detail) {
        is DetailScreen.Playlist -> detail.data?.title ?: detail.titleHint
        is DetailScreen.Artist -> detail.data?.name ?: detail.titleHint
        is DetailScreen.Liked -> strings.likedSongs
        is DetailScreen.History -> strings.recentHistory
        is DetailScreen.Downloads -> strings.downloadsTitle
        is DetailScreen.LocalPlaylist -> detail.title
        is DetailScreen.Stats -> strings.statsTitle
    }

    Column(modifier = Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 8.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = { vm.popDetail() }) {
                Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = strings.back)
            }
            Text(
                text = title,
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
        }

        when (detail) {
            is DetailScreen.Playlist -> {
                when {
                    detail.loading -> LoadingBox()
                    detail.error != null -> ErrorBox(detail.error)
                    detail.data != null -> {
                        val d = detail.data
                        TrackListDetailBody(
                            headerThumb = upgradeThumbUrl(d.thumbnailUrl, maxSize = 600),
                            headerTitle = d.title,
                            headerSub = d.subtitle ?: d.artists.joinToString(", ") { it.name },
                            artists = d.artists,
                            tracks = d.tracks,
                            playback = playback,
                            ui = ui,
                            downloadedSet = downloadedSet,
                            strings = strings,
                            vm = vm,
                        )
                    }
                }
            }
            is DetailScreen.Artist -> {
                when {
                    detail.loading -> LoadingBox()
                    detail.error != null -> ErrorBox(detail.error)
                    detail.data != null -> {
                        val d = detail.data
                        LazyColumn(
                            modifier = Modifier.fillMaxSize(),
                            contentPadding = PaddingValues(bottom = 150.dp),
                        ) {
                            item(key = "artist_hero") {
                                FlopySurfaceCard(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(horizontal = 16.dp, vertical = 8.dp),
                                    shape = RoundedCornerShape(24.dp),
                                ) {
                                    Row(
                                        modifier = Modifier.padding(16.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        val art = upgradeThumbUrl(d.thumbnailUrl, maxSize = 480)
                                        if (art != null) {
                                            AsyncImage(
                                                model = art,
                                                contentDescription = d.name,
                                                contentScale = ContentScale.Crop,
                                                modifier = Modifier.size(84.dp).clip(CircleShape),
                                            )
                                            Spacer(Modifier.width(16.dp))
                                        }
                                        Column(Modifier.weight(1f)) {
                                            Text(d.name, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.ExtraBold)
                                            if (!d.subscriberText.isNullOrBlank()) {
                                                Text(d.subscriberText, color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge)
                                            }
                                            if (!d.description.isNullOrBlank()) {
                                                Spacer(Modifier.height(4.dp))
                                                Text(
                                                    text = d.description,
                                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                                    style = MaterialTheme.typography.bodySmall,
                                                    maxLines = 3,
                                                    overflow = TextOverflow.Ellipsis,
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                            d.sections.forEachIndexed { secIdx, sec ->
                                val songs = sec.items.mapNotNull { (it as? MediaItem.Song)?.track }
                                if (songs.isNotEmpty() && songs.size == sec.items.size) {
                                    item(key = "art_sec_hdr_${sec.title}_$secIdx") {
                                        Text(
                                            text = sec.title,
                                            style = MaterialTheme.typography.titleLarge,
                                            fontWeight = FontWeight.Bold,
                                            modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                                        )
                                    }
                                    itemsIndexed(
                                        songs,
                                        key = { tIdx, tr -> "art_tr_${secIdx}_${tr.id}_$tIdx" },
                                    ) { _, tr ->
                                        TrackRowItem(
                                            track = tr,
                                            isActive = playback.currentTrack?.id == tr.id,
                                            isPlaying = playback.status == PlaybackStatus.PLAYING,
                                            isLiked = ui.likedIds.contains(tr.id),
                                            isDownloaded = downloadedSet.contains(tr.id),
                                            isDownloading = ui.downloadingIds.contains(tr.id),
                                            strings = strings,
                                            onPlay = { vm.playbackController.playTrack(tr, songs) },
                                            onPlayNext = { vm.playbackController.playNextInQueue(tr) },
                                            onAddToQueue = { vm.playbackController.addToQueueEnd(tr) },
                                            onToggleLike = { vm.toggleLikeTrack(tr) },
                                            onDownload = { vm.downloadTrack(tr) },
                                            onDeleteDownload = { vm.deleteDownloadedTrack(tr.id) },
                                            onAddToPlaylist = { vm.openPlaylistPicker(tr) },
                                            onOpenArtist = {
                                                val first = tr.artists.firstOrNull()
                                                vm.openArtist(first?.id, first?.name.orEmpty(), tr.id, tr.title)
                                            },
                                        )
                                    }
                                } else {
                                    item(key = "art_sec_row_${sec.title}_$secIdx") {
                                        BrowseSectionBlock(
                                            section = sec,
                                            onItemClick = { item -> vm.playItem(item, sec.items) },
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }
            is DetailScreen.Liked -> {
                if (detail.loading) LoadingBox() else TrackListDetailBody(
                    headerThumb = null,
                    headerTitle = strings.likedSongs,
                    headerSub = "${detail.tracks.size} ${strings.tracksCount}",
                    tracks = detail.tracks,
                    playback = playback,
                    ui = ui,
                    downloadedSet = downloadedSet,
                    strings = strings,
                    vm = vm,
                )
            }
            is DetailScreen.History -> {
                if (detail.loading) LoadingBox() else TrackListDetailBody(
                    headerThumb = null,
                    headerTitle = strings.recentHistory,
                    headerSub = "${detail.tracks.size} ${strings.tracksCount}",
                    tracks = detail.tracks,
                    playback = playback,
                    ui = ui,
                    downloadedSet = downloadedSet,
                    strings = strings,
                    vm = vm,
                )
            }
            is DetailScreen.Downloads -> {
                if (detail.loading) LoadingBox() else if (detail.tracks.isEmpty()) {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Text(strings.downloadsEmpty, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                } else {
                    TrackListDetailBody(
                        headerThumb = null,
                        headerTitle = strings.downloadsTitle,
                        headerSub = "${detail.tracks.size} ${strings.tracksCount}",
                        tracks = detail.tracks.map { it.track },
                        playback = playback,
                        ui = ui,
                        downloadedSet = downloadedSet,
                        strings = strings,
                        vm = vm,
                    )
                }
            }
            is DetailScreen.LocalPlaylist -> {
                if (detail.loading) LoadingBox() else TrackListDetailBody(
                    headerThumb = null,
                    headerTitle = detail.title,
                    headerSub = "${detail.tracks.size} ${strings.tracksCount}",
                    tracks = detail.tracks,
                    playback = playback,
                    ui = ui,
                    downloadedSet = downloadedSet,
                    strings = strings,
                    vm = vm,
                    localPlaylistId = detail.id,
                )
            }
            is DetailScreen.Stats -> {
                if (detail.loading) LoadingBox() else StatsDetailBody(
                    stats = detail.stats,
                    accountHistory = detail.accountHistory,
                    ui = ui,
                    playback = playback,
                    downloadedSet = downloadedSet,
                    strings = strings,
                    vm = vm,
                )
            }
        }
    }
}

@Composable
private fun LoadingBox() {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        CircularProgressIndicator()
    }
}

@Composable
private fun ErrorBox(msg: String) {
    Box(Modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) {
        Text(msg, color = MaterialTheme.colorScheme.error)
    }
}

@Composable
private fun TrackListDetailBody(
    headerThumb: String?,
    headerTitle: String,
    headerSub: String,
    tracks: List<Track>,
    playback: PlaybackUiState,
    ui: FlopyUiState,
    downloadedSet: Set<String>,
    strings: AppStrings,
    vm: FlopyViewModel,
    artists: List<ArtistRef> = emptyList(),
    localPlaylistId: String? = null,
) {
    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(bottom = 150.dp),
    ) {
        item(key = "detail_hero") {
            FlopySurfaceCard(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 8.dp),
                shape = RoundedCornerShape(24.dp),
            ) {
                Column(modifier = Modifier.padding(16.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (headerThumb != null) {
                            AsyncImage(
                                model = headerThumb,
                                contentDescription = headerTitle,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.size(92.dp).clip(RoundedCornerShape(16.dp)),
                            )
                            Spacer(Modifier.width(14.dp))
                        }
                        Column(Modifier.weight(1f)) {
                            Text(headerTitle, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.ExtraBold)
                            if (artists.isNotEmpty()) {
                                Spacer(Modifier.height(2.dp))
                                Text(
                                    text = artists.joinToString(", ") { it.name },
                                    color = MaterialTheme.colorScheme.primary,
                                    style = MaterialTheme.typography.bodyMedium,
                                    fontWeight = FontWeight.SemiBold,
                                    modifier = Modifier.clickable {
                                        val first = artists.firstOrNull()
                                        if (first != null) vm.openArtist(first.id, first.name)
                                    },
                                )
                            } else if (headerSub.isNotBlank()) {
                                Text(headerSub, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                            if (tracks.isNotEmpty()) {
                                Spacer(Modifier.height(2.dp))
                                Text(
                                    text = "${tracks.size} ${strings.tracksCount}",
                                    style = MaterialTheme.typography.labelMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                    if (tracks.isNotEmpty()) {
                        Spacer(Modifier.height(14.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            Button(
                                onClick = { vm.playbackController.playTrack(tracks.first(), tracks) },
                                modifier = Modifier.weight(1f),
                            ) {
                                Icon(Icons.Rounded.PlayArrow, null)
                                Spacer(Modifier.width(6.dp))
                                Text(strings.playAll, maxLines = 1, softWrap = false)
                            }
                            FilledTonalButton(
                                onClick = {
                                    val sh = tracks.shuffled()
                                    vm.playbackController.playTrack(sh.first(), sh)
                                },
                                modifier = Modifier.weight(1f),
                            ) {
                                Icon(Icons.Rounded.Shuffle, null)
                                Spacer(Modifier.width(6.dp))
                                Text(strings.shuffle, maxLines = 1, softWrap = false)
                            }
                        }
                    }
                }
            }
        }

        itemsIndexed(tracks, key = { i, t -> "${t.id}_$i" }) { _, tr ->
            TrackRowItem(
                track = tr,
                isActive = playback.currentTrack?.id == tr.id,
                isPlaying = playback.status == PlaybackStatus.PLAYING,
                isLiked = ui.likedIds.contains(tr.id),
                isDownloaded = downloadedSet.contains(tr.id),
                isDownloading = ui.downloadingIds.contains(tr.id),
                strings = strings,
                onPlay = { vm.playbackController.playTrack(tr, tracks) },
                onPlayNext = { vm.playbackController.playNextInQueue(tr) },
                onAddToQueue = { vm.playbackController.addToQueueEnd(tr) },
                onToggleLike = { vm.toggleLikeTrack(tr) },
                onDownload = { vm.downloadTrack(tr) },
                onDeleteDownload = { vm.deleteDownloadedTrack(tr.id) },
                onAddToPlaylist = { vm.openPlaylistPicker(tr) },
                onOpenArtist = {
                    val first = tr.artists.firstOrNull()
                    vm.openArtist(first?.id, first?.name.orEmpty(), tr.id, tr.title)
                },
                extraMenuAction = if (localPlaylistId != null) {
                    strings.removeFromPlaylist to { vm.removeTrackFromLocalPlaylist(localPlaylistId, tr.id) }
                } else null,
            )
        }
    }
}

@Composable
private fun StatsDetailBody(
    stats: ListeningStats?,
    accountHistory: List<Track>,
    ui: FlopyUiState,
    playback: PlaybackUiState,
    downloadedSet: Set<String>,
    strings: AppStrings,
    vm: FlopyViewModel,
) {
    val lang = ui.prefs.language
    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(bottom = 150.dp),
    ) {
        item(key = "stats_note") {
            Text(
                text = strings.statsSourceNote,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
            )
        }
        if (stats == null || stats.totalPlays == 0L) {
            item(key = "stats_empty") {
                Box(Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                    Text(strings.statsEmpty, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
        } else {
            item(key = "stats_kpi") {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        KpiCard(strings.statsToday, formatListenDuration(stats.todayMs, lang), Modifier.weight(1f))
                        KpiCard(strings.statsWeek, formatListenDuration(stats.weekMs, lang), Modifier.weight(1f))
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        KpiCard(strings.statsMonth, formatListenDuration(stats.monthMs, lang), Modifier.weight(1f))
                        KpiCard(strings.statsAllTime, formatListenDuration(stats.allTimeMs, lang), Modifier.weight(1f))
                    }
                    KpiCard(strings.statsTotalPlays, stats.totalPlays.toString(), Modifier.fillMaxWidth())
                }
            }

            stats.favoriteTrack?.let { fav ->
                item(key = "stats_fav") {
                    val thumb = remember(fav.track.thumbnailUrl) { upgradeThumbUrl(fav.track.thumbnailUrl, maxSize = 240) }
                    FlopySurfaceCard(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp, vertical = 4.dp),
                        shape = RoundedCornerShape(22.dp),
                        onClick = { vm.playbackController.playTrack(fav.track, listOf(fav.track)) },
                    ) {
                        Row(
                            modifier = Modifier.padding(14.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(64.dp)
                                    .clip(RoundedCornerShape(14.dp))
                                    .background(MaterialTheme.colorScheme.surfaceContainerHighest),
                                contentAlignment = Alignment.Center,
                            ) {
                                if (thumb != null) {
                                    AsyncImage(
                                        model = thumb,
                                        contentDescription = fav.track.title,
                                        contentScale = ContentScale.Crop,
                                        modifier = Modifier.fillMaxSize(),
                                    )
                                } else {
                                    Icon(Icons.Rounded.MusicNote, null)
                                }
                            }
                            Spacer(Modifier.width(14.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Icon(
                                        Icons.Rounded.Favorite,
                                        contentDescription = null,
                                        tint = MaterialTheme.colorScheme.primary,
                                        modifier = Modifier.size(14.dp),
                                    )
                                    Spacer(Modifier.width(4.dp))
                                    Text(
                                        text = strings.statsFavoriteTrack.uppercase(),
                                        style = MaterialTheme.typography.labelSmall,
                                        fontWeight = FontWeight.Bold,
                                        color = MaterialTheme.colorScheme.primary,
                                    )
                                }
                                Text(
                                    text = fav.track.title,
                                    style = MaterialTheme.typography.titleMedium,
                                    fontWeight = FontWeight.Bold,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    text = "${fav.track.artistDisplay()} · ${formatListenDuration(fav.totalListenedMs, lang)} · ${fav.playCount} ${strings.statsPlaysUnit}",
                                    style = MaterialTheme.typography.labelMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            FilledIconButton(
                                onClick = { vm.playbackController.playTrack(fav.track, listOf(fav.track)) },
                            ) {
                                Icon(Icons.Rounded.PlayArrow, null)
                            }
                        }
                    }
                }
            }

            if (stats.topArtists.isNotEmpty()) {
                item(key = "stats_artists_hdr") {
                    Text(
                        strings.statsTopArtists,
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                    )
                }
                item(key = "stats_artists_row") {
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        itemsIndexed(stats.topArtists.take(10), key = { i, a -> "st_a_${a.name}_$i" }) { _, artist ->
                            FlopySurfaceCard(
                                shape = RoundedCornerShape(18.dp),
                                onClick = { vm.openArtist(null, artist.name) },
                            ) {
                                Column(modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp)) {
                                    Text(artist.name, fontWeight = FontWeight.Bold, maxLines = 1)
                                    Spacer(Modifier.height(2.dp))
                                    Text(
                                        text = "${formatListenDuration(artist.totalListenedMs, lang)} · ${artist.playCount} ${strings.statsPlaysUnit}",
                                        style = MaterialTheme.typography.labelMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            }
                        }
                    }
                }
            }

            if (stats.topTracks.isNotEmpty()) {
                item(key = "stats_tracks_hdr") {
                    Text(
                        strings.statsTopTracks,
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                    )
                }
                val topList = stats.topTracks.map { it.track }
                itemsIndexed(stats.topTracks.take(15), key = { i, s -> "st_t_${s.track.id}_$i" }) { _, stat ->
                    val tr = stat.track
                    TrackRowItem(
                        track = tr,
                        isActive = playback.currentTrack?.id == tr.id,
                        isPlaying = playback.status == PlaybackStatus.PLAYING,
                        isLiked = ui.likedIds.contains(tr.id),
                        isDownloaded = downloadedSet.contains(tr.id),
                        isDownloading = ui.downloadingIds.contains(tr.id),
                        strings = strings,
                        onPlay = { vm.playbackController.playTrack(tr, topList) },
                        onPlayNext = { vm.playbackController.playNextInQueue(tr) },
                        onAddToQueue = { vm.playbackController.addToQueueEnd(tr) },
                        onToggleLike = { vm.toggleLikeTrack(tr) },
                        onDownload = { vm.downloadTrack(tr) },
                        onDeleteDownload = { vm.deleteDownloadedTrack(tr.id) },
                        onAddToPlaylist = { vm.openPlaylistPicker(tr) },
                        onOpenArtist = {
                            val first = tr.artists.firstOrNull()
                            vm.openArtist(first?.id, first?.name.orEmpty(), tr.id, tr.title)
                        },
                    )
                }
            }
        }

        if (accountHistory.isNotEmpty()) {
            item(key = "stats_acct_hdr") {
                Text(
                    strings.statsAccountHistory,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                )
            }
            itemsIndexed(accountHistory.take(20), key = { i, t -> "acct_${t.id}_$i" }) { _, tr ->
                TrackRowItem(
                    track = tr,
                    isActive = playback.currentTrack?.id == tr.id,
                    isPlaying = playback.status == PlaybackStatus.PLAYING,
                    isLiked = ui.likedIds.contains(tr.id),
                    isDownloaded = downloadedSet.contains(tr.id),
                    isDownloading = ui.downloadingIds.contains(tr.id),
                    strings = strings,
                    onPlay = { vm.playbackController.playTrack(tr, accountHistory) },
                    onPlayNext = { vm.playbackController.playNextInQueue(tr) },
                    onAddToQueue = { vm.playbackController.addToQueueEnd(tr) },
                    onToggleLike = { vm.toggleLikeTrack(tr) },
                    onDownload = { vm.downloadTrack(tr) },
                    onDeleteDownload = { vm.deleteDownloadedTrack(tr.id) },
                    onAddToPlaylist = { vm.openPlaylistPicker(tr) },
                    onOpenArtist = {
                        val first = tr.artists.firstOrNull()
                        vm.openArtist(first?.id, first?.name.orEmpty(), tr.id, tr.title)
                    },
                )
            }
        }
    }
}

@Composable
private fun KpiCard(label: String, value: String, modifier: Modifier = Modifier) {
    FlopySurfaceCard(modifier = modifier, shape = RoundedCornerShape(18.dp)) {
        Column(Modifier.padding(14.dp)) {
            Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Spacer(Modifier.height(4.dp))
            Text(value, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.ExtraBold)
        }
    }
}
