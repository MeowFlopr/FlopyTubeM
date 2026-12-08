@file:OptIn(ExperimentalMaterial3Api::class)

package com.flopercin.flopytubem.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import com.flopercin.flopytubem.core.*
import com.flopercin.flopytubem.ui.FlopyUiState
import com.flopercin.flopytubem.ui.FlopyViewModel
import com.flopercin.flopytubem.ui.components.EqualizerBars
import com.flopercin.flopytubem.ui.components.FlopyPillChip
import com.flopercin.flopytubem.ui.components.FlopySurfaceCard
import com.flopercin.flopytubem.ui.components.MediaItemCard
import com.flopercin.flopytubem.ui.components.MediaListRow
import com.flopercin.flopytubem.ui.components.TrackRowItem
import com.flopercin.flopytubem.ui.components.bouncePress
import com.flopercin.flopytubem.ui.theme.FlopyThemeExtras

@Composable
fun HomeScreen(
    ui: FlopyUiState,
    playback: PlaybackUiState,
    strings: AppStrings,
    vm: FlopyViewModel,
) {
    val nick = ui.session.accountName ?: ui.session.accountHandle ?: ""
    val greeting = remember(nick, strings) {
        if (nick.isNotBlank()) strings.greetingHello.replace("{name}", nick) else strings.greetingGuest
    }
    val refreshing = ui.homeLoading && ui.homePage != null

    PullToRefreshBox(
        isRefreshing = refreshing,
        onRefresh = {
            vm.loadHome(reset = true)
            vm.refreshStatsSummary()
        },
        modifier = Modifier.fillMaxSize(),
    ) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = 150.dp),
        ) {
            item(key = "home_welcome") {
                FlopySurfaceCard(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                    shape = RoundedCornerShape(24.dp),
                ) {
                    Column(modifier = Modifier.padding(16.dp)) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = greeting,
                                    style = MaterialTheme.typography.titleLarge,
                                    fontWeight = FontWeight.ExtraBold,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                val st = ui.statsSummary
                                if (st != null && st.todayMs > 0L) {
                                    Spacer(Modifier.height(4.dp))
                                    val todayTxt = formatListenDuration(st.todayMs, ui.prefs.language)
                                    val favTxt = st.favoriteTrack?.track?.title
                                    Text(
                                        text = if (favTxt != null) {
                                            "${strings.statsToday}: $todayTxt · $favTxt"
                                        } else {
                                            "${strings.statsToday}: $todayTxt"
                                        },
                                        style = MaterialTheme.typography.labelMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                            Spacer(Modifier.width(8.dp))
                            FilledTonalIconButton(onClick = { vm.setAuthOpen(true) }) {
                                Icon(
                                    imageVector = if (ui.session.isAuthenticated) Icons.Rounded.VerifiedUser else Icons.Rounded.AccountCircle,
                                    contentDescription = strings.account,
                                )
                            }
                        }

                        Spacer(Modifier.height(12.dp))
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            if (ui.likedTracks.isNotEmpty()) {
                                Button(
                                    onClick = {
                                        val shuffled = ui.likedTracks.shuffled()
                                        vm.playbackController.playTrack(shuffled.first(), shuffled)
                                    },
                                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                                ) {
                                    Icon(Icons.Rounded.Shuffle, null, modifier = Modifier.size(18.dp))
                                    Spacer(Modifier.width(6.dp))
                                    Text(
                                        text = strings.shuffleLiked,
                                        maxLines = 1,
                                        softWrap = false,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                            FilledTonalButton(
                                onClick = { vm.openHistoryCollection() },
                                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                            ) {
                                Icon(Icons.Rounded.History, null, modifier = Modifier.size(18.dp))
                                Spacer(Modifier.width(6.dp))
                                Text(strings.quickHistory, maxLines = 1, softWrap = false)
                            }
                            FilledTonalButton(
                                onClick = { vm.openDownloadsCollection() },
                                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                            ) {
                                Icon(Icons.Rounded.DownloadDone, null, modifier = Modifier.size(18.dp))
                                Spacer(Modifier.width(6.dp))
                                Text(strings.quickDownloads, maxLines = 1, softWrap = false)
                            }
                            FilledTonalButton(
                                onClick = { vm.openStats() },
                                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                            ) {
                                Icon(Icons.Rounded.BarChart, null, modifier = Modifier.size(18.dp))
                                Spacer(Modifier.width(6.dp))
                                Text(
                                    text = strings.openStats,
                                    maxLines = 1,
                                    softWrap = false,
                                )
                            }
                        }
                    }
                }
            }

            ui.resumeInfo?.let { info ->
                val target = info.lastLocal?.track ?: info.accountRecent
                if (target != null) {
                    val pos = info.lastLocal?.positionMs ?: 0L
                    val label = if (info.lastLocal != null) strings.resumeLocalTitle else strings.resumeDeviceTitle
                    item(key = "home_resume") {
                        val thumb = remember(target.thumbnailUrl) { upgradeThumbUrl(target.thumbnailUrl, maxSize = 240) }
                        FlopySurfaceCard(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 16.dp, vertical = 4.dp),
                            shape = RoundedCornerShape(20.dp),
                            onClick = { vm.resumeLastTrack(target, pos) },
                        ) {
                            Row(
                                modifier = Modifier.padding(12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(46.dp)
                                        .clip(RoundedCornerShape(12.dp))
                                        .background(MaterialTheme.colorScheme.surfaceContainerHighest),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    if (thumb != null) {
                                        AsyncImage(
                                            model = thumb,
                                            contentDescription = target.title,
                                            contentScale = ContentScale.Crop,
                                            modifier = Modifier.fillMaxSize(),
                                        )
                                    } else {
                                        Icon(Icons.Rounded.MusicNote, null)
                                    }
                                }
                                Spacer(Modifier.width(12.dp))
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        text = label,
                                        style = MaterialTheme.typography.labelMedium,
                                        color = MaterialTheme.colorScheme.primary,
                                    )
                                    Text(
                                        text = "${target.title} — ${target.artistDisplay()}",
                                        style = MaterialTheme.typography.bodyMedium,
                                        fontWeight = FontWeight.SemiBold,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                FilledTonalIconButton(onClick = { vm.resumeLastTrack(target, pos) }) {
                                    Icon(Icons.Rounded.PlayArrow, contentDescription = strings.resumeAction)
                                }
                                IconButton(onClick = { vm.dismissResumeBanner() }) {
                                    Icon(Icons.Rounded.Close, contentDescription = null)
                                }
                            }
                        }
                    }
                }
            }

            val page = ui.homePage
            when {
                ui.homeLoading && page == null -> {
                    item(key = "home_loading") {
                        Box(Modifier.fillMaxWidth().padding(48.dp), contentAlignment = Alignment.Center) {
                            CircularProgressIndicator()
                        }
                    }
                }
                ui.homeError != null && page == null -> {
                    item(key = "home_error") {
                        Column(
                            modifier = Modifier.fillMaxWidth().padding(32.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            Text(ui.homeError, color = MaterialTheme.colorScheme.error)
                            Spacer(Modifier.height(12.dp))
                            Button(onClick = { vm.loadHome(reset = true) }) { Text(strings.retry) }
                        }
                    }
                }
                page != null -> {
                    itemsIndexed(
                        page.sections,
                        key = { idx, sec -> "h_${sec.title}_${sec.browseId ?: ""}_$idx" },
                    ) { secIdx, section ->
                        val songItems = remember(section) {
                            section.items.mapNotNull { (it as? MediaItem.Song)?.track }
                        }
                        if (secIdx == 0 && songItems.size >= 4) {
                            QuickPicksSection(
                                section = section,
                                songs = songItems,
                                activeTrackId = playback.currentTrack?.id,
                                isPlaying = playback.status == PlaybackStatus.PLAYING,
                                likedIds = ui.likedIds,
                                onPlay = { tr -> vm.playbackController.playTrack(tr, emptyList()) },
                                onToggleLike = { tr -> vm.toggleLikeTrack(tr) },
                            )
                        } else {
                            BrowseSectionBlock(
                                section = section,
                                onItemClick = { item -> vm.playItem(item, section.items) },
                            )
                        }
                    }
                    if (page.continuation != null) {
                        item(key = "home_more") {
                            Box(Modifier.fillMaxWidth().padding(16.dp), contentAlignment = Alignment.Center) {
                                FilledTonalButton(
                                    enabled = !ui.homeLoading,
                                    onClick = { vm.loadHome(reset = false) },
                                ) {
                                    if (ui.homeLoading) {
                                        CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                                    } else {
                                        Text(strings.loadMore)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun QuickPicksSection(
    section: BrowseSection,
    songs: List<Track>,
    activeTrackId: String?,
    isPlaying: Boolean,
    likedIds: Set<String>,
    onPlay: (Track) -> Unit,
    onToggleLike: (Track) -> Unit,
) {
    val columns = remember(songs) { songs.take(12).chunked(3) }
    Column(modifier = Modifier.padding(vertical = 8.dp)) {
        Column(modifier = Modifier.padding(horizontal = 16.dp)) {
            if (!section.strapline.isNullOrBlank()) {
                Text(
                    text = section.strapline,
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
            Text(
                text = section.title,
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
            )
        }
        Spacer(Modifier.height(10.dp))
        LazyRow(
            contentPadding = PaddingValues(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            itemsIndexed(columns, key = { idx, col -> "qp_col_${col.firstOrNull()?.id ?: ""}_$idx" }) { _, col ->
                Column(
                    modifier = Modifier.width(292.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    col.forEach { tr ->
                        val isActive = tr.id == activeTrackId
                        val isLiked = likedIds.contains(tr.id)
                        val thumb = remember(tr.thumbnailUrl) { upgradeThumbUrl(tr.thumbnailUrl, maxSize = 200) }
                        val interaction = remember { MutableInteractionSource() }
                        FlopySurfaceCard(
                            modifier = Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(16.dp),
                            onClick = { onPlay(tr) },
                        ) {
                            Row(
                                modifier = Modifier
                                    .bouncePress(0.985f, interaction)
                                    .padding(8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(46.dp)
                                        .clip(RoundedCornerShape(11.dp))
                                        .background(MaterialTheme.colorScheme.surfaceContainerHigh),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    if (thumb != null) {
                                        AsyncImage(
                                            model = thumb,
                                            contentDescription = tr.title,
                                            contentScale = ContentScale.Crop,
                                            modifier = Modifier.fillMaxSize(),
                                        )
                                    } else {
                                        Icon(Icons.Rounded.MusicNote, null)
                                    }
                                    if (isActive) {
                                        Box(
                                            modifier = Modifier
                                                .fillMaxSize()
                                                .background(Color.Black.copy(alpha = 0.48f)),
                                            contentAlignment = Alignment.Center,
                                        ) {
                                            if (isPlaying) {
                                                EqualizerBars(color = MaterialTheme.colorScheme.primary)
                                            } else {
                                                Icon(
                                                    Icons.Rounded.Pause,
                                                    contentDescription = null,
                                                    tint = MaterialTheme.colorScheme.primary,
                                                )
                                            }
                                        }
                                    }
                                }
                                Spacer(Modifier.width(10.dp))
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        text = tr.title,
                                        style = MaterialTheme.typography.bodyMedium,
                                        fontWeight = FontWeight.SemiBold,
                                        color = if (isActive) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Text(
                                        text = tr.artistDisplay(),
                                        style = MaterialTheme.typography.labelMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                IconButton(
                                    onClick = { onToggleLike(tr) },
                                    modifier = Modifier.size(34.dp),
                                ) {
                                    Icon(
                                        imageVector = if (isLiked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                                        contentDescription = null,
                                        tint = if (isLiked) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                                        modifier = Modifier.size(18.dp),
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun ExploreScreen(
    ui: FlopyUiState,
    strings: AppStrings,
    vm: FlopyViewModel,
) {
    val refreshing = ui.exploreLoading && ui.explorePage != null
    PullToRefreshBox(
        isRefreshing = refreshing,
        onRefresh = { vm.loadExplore() },
        modifier = Modifier.fillMaxSize(),
    ) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = 150.dp),
        ) {
            item(key = "explore_header") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 14.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(strings.explore, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.ExtraBold)
                    FilledTonalIconButton(onClick = { vm.loadExplore() }) {
                        Icon(Icons.Rounded.Refresh, contentDescription = strings.retry)
                    }
                }
            }
            val page = ui.explorePage
            when {
                ui.exploreLoading && page == null -> {
                    item(key = "explore_loading") {
                        Box(Modifier.fillMaxWidth().padding(48.dp), contentAlignment = Alignment.Center) {
                            CircularProgressIndicator()
                        }
                    }
                }
                ui.exploreError != null && page == null -> {
                    item(key = "explore_error") {
                        Column(
                            Modifier.fillMaxWidth().padding(32.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            Text(ui.exploreError, color = MaterialTheme.colorScheme.error)
                            Spacer(Modifier.height(12.dp))
                            Button(onClick = { vm.loadExplore() }) { Text(strings.retry) }
                        }
                    }
                }
                page != null -> {
                    itemsIndexed(
                        page.sections,
                        key = { idx, sec -> "exp_${sec.title}_${sec.browseId ?: ""}_$idx" },
                    ) { _, section ->
                        BrowseSectionBlock(
                            section = section,
                            onItemClick = { item -> vm.playItem(item, section.items) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun SearchScreen(
    ui: FlopyUiState,
    playback: PlaybackUiState,
    strings: AppStrings,
    vm: FlopyViewModel,
) {
    val downloadedSet = remember(ui.downloadedTracks) { ui.downloadedTracks.map { it.track.id }.toSet() }
    val keyboard = LocalSoftwareKeyboardController.current
    val focusManager = LocalFocusManager.current

    val filters = remember(strings) {
        listOf(
            SearchFilter.ALL to strings.filterAll,
            SearchFilter.SONGS to strings.filterSongs,
            SearchFilter.VIDEOS to strings.filterVideos,
            SearchFilter.ALBUMS to strings.filterAlbums,
            SearchFilter.ARTISTS to strings.filterArtists,
            SearchFilter.PLAYLISTS to strings.filterPlaylists,
        )
    }

    fun submitSearch(q: String = ui.searchQuery, filter: SearchFilter = ui.searchFilter) {
        keyboard?.hide()
        focusManager.clearFocus()
        vm.runSearch(q, filter, append = false)
    }

    val style = FlopyThemeExtras.style
    Column(modifier = Modifier.fillMaxSize()) {
        OutlinedTextField(
            value = ui.searchQuery,
            onValueChange = { vm.onSearchQueryChange(it) },
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 10.dp),
            placeholder = { Text(strings.searchPlaceholder, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            leadingIcon = { Icon(Icons.Rounded.Search, contentDescription = null) },
            trailingIcon = {
                if (ui.searchQuery.isNotEmpty()) {
                    IconButton(onClick = { vm.onSearchQueryChange("") }) {
                        Icon(Icons.Rounded.Close, contentDescription = null)
                    }
                }
            },
            singleLine = true,
            shape = RoundedCornerShape(28.dp),
            colors = OutlinedTextFieldDefaults.colors(
                unfocusedContainerColor = if (style.isGlass) {
                    Color.White.copy(alpha = if (style.isDark) 0.08f else 0.55f)
                } else {
                    MaterialTheme.colorScheme.surfaceContainer
                },
                focusedContainerColor = if (style.isGlass) {
                    Color.White.copy(alpha = if (style.isDark) 0.13f else 0.74f)
                } else {
                    MaterialTheme.colorScheme.surfaceContainerHigh
                },
                unfocusedBorderColor = if (style.isGlass) {
                    Color.White.copy(alpha = if (style.isDark) 0.14f else 0.6f)
                } else {
                    Color.Transparent
                },
                focusedBorderColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.65f),
            ),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { submitSearch() }),
        )

        LazyRow(
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 2.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            items(filters, key = { it.first.name }) { (filter, label) ->
                FlopyPillChip(
                    label = label,
                    selected = ui.searchFilter == filter,
                    onClick = {
                        if (ui.searchQuery.isNotBlank()) {
                            submitSearch(ui.searchQuery, filter)
                        } else {
                            vm.runSearch(ui.searchQuery, filter, append = false)
                        }
                    },
                )
            }
        }

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(top = 8.dp, bottom = 150.dp),
        ) {
            if (ui.searchSuggestions.isNotEmpty()) {
                itemsIndexed(ui.searchSuggestions, key = { i, s -> "sug_${s}_$i" }) { _, sug ->
                    ListItem(
                        headlineContent = { Text(sug) },
                        leadingContent = { Icon(Icons.Rounded.Search, null) },
                        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                        modifier = Modifier.animateItem().clickable { submitSearch(sug, ui.searchFilter) },
                    )
                }
            } else if (ui.searchPage == null && !ui.searchLoading && ui.searchHistory.isNotEmpty()) {
                item(key = "hist_header") {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp, vertical = 6.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(strings.recentSearches, style = MaterialTheme.typography.titleMedium)
                        TextButton(onClick = { vm.clearSearchHistory() }) {
                            Text(strings.clearHistory)
                        }
                    }
                }
                itemsIndexed(ui.searchHistory, key = { i, q -> "hist_${q}_$i" }) { _, q ->
                    ListItem(
                        headlineContent = { Text(q) },
                        leadingContent = { Icon(Icons.Rounded.History, null) },
                        trailingContent = {
                            IconButton(onClick = { vm.deleteSearchHistoryItem(q) }) {
                                Icon(Icons.Rounded.Close, null)
                            }
                        },
                        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                        modifier = Modifier.animateItem().clickable { submitSearch(q, ui.searchFilter) },
                    )
                }
            }

            if (ui.searchLoading && ui.searchPage == null) {
                item(key = "search_loading") {
                    Box(Modifier.fillMaxWidth().padding(48.dp), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator()
                    }
                }
            } else if (ui.searchError != null && ui.searchPage == null) {
                item(key = "search_error") {
                    Text(
                        text = ui.searchError,
                        color = MaterialTheme.colorScheme.error,
                        modifier = Modifier.padding(16.dp),
                    )
                }
            } else if (ui.searchPage != null) {
                itemsIndexed(ui.searchPage.sections, key = { i, sec -> "sec_${sec.title}_$i" }) { _, sec ->
                    BrowseSectionBlock(
                        section = sec,
                        onItemClick = { item -> vm.playItem(item, sec.items) },
                    )
                }
                itemsIndexed(
                    ui.searchPage.items,
                    key = { idx, item ->
                        when (item) {
                            is MediaItem.Song -> "s_${item.track.id}_$idx"
                            is MediaItem.Album -> "a_${item.browseId}_$idx"
                            is MediaItem.Playlist -> "p_${item.browseId}_$idx"
                            is MediaItem.Artist -> "r_${item.browseId}_$idx"
                        }
                    },
                ) { _, item ->
                    when (item) {
                        is MediaItem.Song -> {
                            val tr = item.track
                            TrackRowItem(
                                track = tr,
                                isActive = playback.currentTrack?.id == tr.id,
                                isPlaying = playback.status == PlaybackStatus.PLAYING,
                                isLiked = ui.likedIds.contains(tr.id),
                                isDownloaded = downloadedSet.contains(tr.id),
                                isDownloading = ui.downloadingIds.contains(tr.id),
                                strings = strings,
                                onPlay = { vm.playItem(item, ui.searchPage.items) },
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
                                onStartRadio = { vm.playbackController.startRadio(tr) },
                            )
                        }
                        else -> {
                            MediaListRow(
                                item = item,
                                onClick = { vm.playItem(item, ui.searchPage.items) },
                                modifier = Modifier.animateItem(),
                            )
                        }
                    }
                }
                if (ui.searchPage.continuation != null) {
                    item(key = "search_more") {
                        Box(Modifier.fillMaxWidth().padding(16.dp), contentAlignment = Alignment.Center) {
                            FilledTonalButton(
                                enabled = !ui.searchLoading,
                                onClick = { vm.runSearch(ui.searchQuery, ui.searchFilter, append = true) },
                            ) {
                                if (ui.searchLoading) {
                                    CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                                } else {
                                    Text(strings.loadMore)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun BrowseSectionBlock(
    section: BrowseSection,
    onItemClick: (MediaItem) -> Unit,
) {
    Column(modifier = Modifier.padding(vertical = 8.dp)) {
        Column(modifier = Modifier.padding(horizontal = 16.dp)) {
            if (!section.strapline.isNullOrBlank()) {
                Text(
                    text = section.strapline,
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
            Text(
                text = section.title,
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
            )
        }
        Spacer(Modifier.height(10.dp))
        LazyRow(
            contentPadding = PaddingValues(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            itemsIndexed(
                section.items,
                key = { idx, item ->
                    when (item) {
                        is MediaItem.Song -> "sec_s_${item.track.id}_$idx"
                        is MediaItem.Album -> "sec_a_${item.browseId}_$idx"
                        is MediaItem.Playlist -> "sec_p_${item.browseId}_$idx"
                        is MediaItem.Artist -> "sec_r_${item.browseId}_$idx"
                    }
                },
            ) { _, item ->
                MediaItemCard(item = item, onClick = { onItemClick(item) })
            }
        }
    }
}
