@file:OptIn(ExperimentalSharedTransitionApi::class)

package com.flopercin.flopytubem.ui.screens

import android.net.Uri
import android.os.Build
import android.os.SystemClock
import android.view.TextureView
import android.view.ViewGroup
import androidx.annotation.OptIn
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.AnimatedVisibilityScope
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.SharedTransitionScope
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode as AnimRepeatMode
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.ui.AspectRatioFrameLayout
import coil3.compose.AsyncImage
import com.flopercin.flopytubem.core.*
import com.flopercin.flopytubem.ui.FlopyUiState
import com.flopercin.flopytubem.ui.FlopyViewModel
import com.flopercin.flopytubem.ui.components.EqualizerBars
import com.flopercin.flopytubem.ui.components.FlopySegmentedPill
import com.flopercin.flopytubem.ui.components.FlopySeekSection
import com.flopercin.flopytubem.ui.components.TrackOptionsBottomSheet
import com.flopercin.flopytubem.ui.components.bouncePress
import com.flopercin.flopytubem.ui.components.rememberSmoothPositionMs
import com.flopercin.flopytubem.ui.theme.FlopyThemeExtras
import com.flopercin.flopytubem.ui.theme.extractBlurredBackdrop
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.StateFlow
import kotlin.math.abs

@Composable
fun NowPlayingSheet(
    ui: FlopyUiState,
    playback: PlaybackUiState,
    progressFlow: StateFlow<PlaybackProgress>,
    strings: AppStrings,
    vm: FlopyViewModel,
    sharedTransitionScope: SharedTransitionScope? = null,
    animatedVisibilityScope: AnimatedVisibilityScope? = null,
) {
    val track = playback.currentTrack ?: return
    val context = LocalContext.current
    val style = FlopyThemeExtras.style
    val scheme = MaterialTheme.colorScheme
    val artUrl = remember(track.thumbnailUrl) { upgradeThumbUrl(track.thumbnailUrl, maxSize = 900) }
    var blurredBackdrop by remember(artUrl) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(artUrl) {
        blurredBackdrop = extractBlurredBackdrop(context, artUrl)
    }

    val isPlaying = playback.status == PlaybackStatus.PLAYING
    val isBusy = playback.status == PlaybackStatus.RESOLVING || playback.status == PlaybackStatus.BUFFERING
    var activeTab by remember { mutableIntStateOf(0) } // 0 = Player, 1 = Lyrics, 2 = Queue
    var isFullscreen by remember { mutableStateOf(false) }
    var moreSheetOpen by remember { mutableStateOf(false) }
    var eqSheetOpen by remember { mutableStateOf(false) }
    var sleepSheetOpen by remember { mutableStateOf(false) }
    var handoffSheetOpen by remember { mutableStateOf(false) }
    var seekBadgeText by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(seekBadgeText) {
        if (seekBadgeText != null) {
            delay(750L)
            seekBadgeText = null
        }
    }

    val bgVideoActive = ui.clipMode == ClipDisplayMode.BACKGROUND && ui.clipInfo != null && !isFullscreen

    val fallbackDurMs = (playback.durationMs.takeIf { it > 0L }
        ?: (track.durationSeconds?.times(1000L) ?: 1L)).coerceAtLeast(1L)

    val downloaded = remember(ui.downloadedTracks, track.id) { ui.downloadedTracks.any { it.track.id == track.id } }
    val downloading = ui.downloadingIds.contains(track.id)
    val liked = ui.likedIds.contains(track.id)

    LaunchedEffect(ui.clipMode) {
        if (ui.clipMode == ClipDisplayMode.ARTWORK) {
            isFullscreen = false
        }
    }

    // Vertical swipe-down to dismiss gesture
    var dragOffsetY by remember { mutableFloatStateOf(0f) }
    val animatedOffsetY by animateFloatAsState(
        targetValue = dragOffsetY,
        animationSpec = spring(dampingRatio = 0.82f, stiffness = 420f),
        label = "sheet_drag_y",
    )

    val playShapeRadius by animateDpAsState(
        targetValue = if (isPlaying) 22.dp else 36.dp,
        animationSpec = spring(dampingRatio = 0.65f, stiffness = 420f),
        label = "np_play_radius",
    )
    val likeScale by animateFloatAsState(
        targetValue = if (liked) 1.18f else 1f,
        animationSpec = spring(dampingRatio = 0.45f, stiffness = 480f),
        label = "np_like_scale",
    )

    val sharedSurfaceMod = if (sharedTransitionScope != null && animatedVisibilityScope != null) {
        with(sharedTransitionScope) {
            Modifier.sharedBounds(
                sharedContentState = rememberSharedContentState("np_container"),
                animatedVisibilityScope = animatedVisibilityScope,
                boundsTransform = { _, _ -> spring(dampingRatio = 0.84f, stiffness = 360f) },
            )
        }
    } else Modifier

    val sharedArtMod = if (sharedTransitionScope != null && animatedVisibilityScope != null) {
        with(sharedTransitionScope) {
            Modifier.sharedElement(
                sharedContentState = rememberSharedContentState("np_art"),
                animatedVisibilityScope = animatedVisibilityScope,
                boundsTransform = { _, _ -> spring(dampingRatio = 0.82f, stiffness = 360f) },
            )
        }
    } else Modifier

    val sharedPlayMod = if (sharedTransitionScope != null && animatedVisibilityScope != null) {
        with(sharedTransitionScope) {
            Modifier.sharedBounds(
                sharedContentState = rememberSharedContentState("np_play"),
                animatedVisibilityScope = animatedVisibilityScope,
                boundsTransform = { _, _ -> spring(dampingRatio = 0.82f, stiffness = 360f) },
            )
        }
    } else Modifier

    Surface(
        modifier = Modifier
            .fillMaxSize()
            .then(sharedSurfaceMod)
            .graphicsLayer {
                translationY = animatedOffsetY
                val frac = (1f - (animatedOffsetY / 1800f)).coerceIn(0.88f, 1f)
                scaleX = frac
                scaleY = frac
            },
        color = if (bgVideoActive) Color.Transparent else scheme.background,
    ) {
        Box(modifier = Modifier.fillMaxSize()) {
            // When background video is rendered persistently in MainActivity, keep NowPlayingSheet transparent over it
            if (blurredBackdrop != null && !bgVideoActive) {
                Image(
                    bitmap = blurredBackdrop!!,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    filterQuality = FilterQuality.Medium,
                    modifier = Modifier
                        .fillMaxSize()
                        .alpha(if (style.isAmoled) 0.25f else 0.44f),
                )
            }

            // Ambient tint + scrim
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            colors = if (bgVideoActive) {
                                listOf(
                                    Color.Black.copy(alpha = 0.44f),
                                    scheme.background.copy(alpha = if (style.isDark) 0.66f else 0.78f),
                                    scheme.background.copy(alpha = 0.92f),
                                )
                            } else {
                                listOf(
                                    style.primaryGlow.copy(alpha = if (style.isAmoled) 0.08f else 0.24f),
                                    scheme.background.copy(alpha = if (style.isAmoled) 0.88f else 0.72f),
                                    scheme.background.copy(alpha = if (style.isAmoled) 0.98f else 0.95f),
                                )
                            },
                        ),
                    ),
            )

            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .statusBarsPadding()
                    .navigationBarsPadding()
                    .padding(horizontal = 16.dp),
            ) {
                // Swipe handle + Header
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .pointerInput(Unit) {
                            detectVerticalDragGestures(
                                onVerticalDrag = { change, dragAmount ->
                                    change.consume()
                                    dragOffsetY = (dragOffsetY + dragAmount).coerceAtLeast(0f)
                                },
                                onDragEnd = {
                                    if (dragOffsetY > 240f) {
                                        vm.setNowPlayingOpen(false)
                                    }
                                    dragOffsetY = 0f
                                },
                                onDragCancel = {
                                    dragOffsetY = 0f
                                },
                            )
                        },
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Spacer(Modifier.height(6.dp))
                    Box(
                        modifier = Modifier
                            .width(38.dp)
                            .height(4.dp)
                            .clip(CircleShape)
                            .background(scheme.onSurfaceVariant.copy(alpha = 0.42f)),
                    )
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        IconButton(onClick = { vm.setNowPlayingOpen(false) }) {
                            Icon(Icons.Rounded.KeyboardArrowDown, contentDescription = strings.back)
                        }

                        FlopySegmentedPill(
                            options = listOf(
                                ClipDisplayMode.ARTWORK to strings.artworkMode,
                                ClipDisplayMode.VIDEO to strings.videoClip,
                                ClipDisplayMode.BACKGROUND to strings.backgroundClipMode,
                            ),
                            selected = ui.clipMode,
                            onSelect = { vm.setClipMode(it) },
                            compact = true,
                            modifier = Modifier
                                .weight(1f)
                                .padding(horizontal = 6.dp),
                        )

                        if (ui.clipMode != ClipDisplayMode.ARTWORK) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && ui.clipInfo != null) {
                                    IconButton(
                                        onClick = {
                                            (context as? com.flopercin.flopytubem.MainActivity)?.enterVideoPip()
                                        },
                                    ) {
                                        Icon(
                                            Icons.Rounded.PictureInPictureAlt,
                                            contentDescription = strings.pipMode,
                                        )
                                    }
                                }
                                IconButton(onClick = { isFullscreen = true }) {
                                    Icon(Icons.Rounded.Fullscreen, contentDescription = strings.fullscreen)
                                }
                            }
                        } else {
                            IconButton(onClick = { moreSheetOpen = true }) {
                                Icon(Icons.Rounded.MoreVert, contentDescription = null)
                            }
                        }
                    }
                }

                // Sliding Pill Tab Bar
                FlopySegmentedPill(
                    options = listOf(
                        0 to strings.appName,
                        1 to strings.lyrics,
                        2 to "${strings.queue} · ${playback.queue.size}",
                    ),
                    selected = activeTab,
                    onSelect = { activeTab = it },
                    compact = true,
                )

                Spacer(Modifier.height(10.dp))

                AnimatedContent(
                    targetState = activeTab,
                    modifier = Modifier.fillMaxWidth().weight(1f),
                    transitionSpec = {
                        val dir = if (targetState > initialState) 1 else -1
                        (slideInHorizontally(tween(240, easing = FastOutSlowInEasing)) { dir * (it / 6) } + fadeIn(tween(200)))
                            .togetherWith(slideOutHorizontally(tween(180)) { -dir * (it / 8) } + fadeOut(tween(140)))
                    },
                    label = "np_tab",
                ) { tab ->
                    when (tab) {
                        0 -> {
                            Column(
                                modifier = Modifier
                                    .fillMaxSize()
                                    .pointerInput(Unit) {
                                        detectVerticalDragGestures(
                                            onVerticalDrag = { change, dragAmount ->
                                                if (dragAmount > 0 || dragOffsetY > 0f) {
                                                    change.consume()
                                                    dragOffsetY = (dragOffsetY + dragAmount).coerceAtLeast(0f)
                                                }
                                            },
                                            onDragEnd = {
                                                if (dragOffsetY > 240f) {
                                                    vm.setNowPlayingOpen(false)
                                                }
                                                dragOffsetY = 0f
                                            },
                                            onDragCancel = { dragOffsetY = 0f },
                                        )
                                    },
                            ) {
                                val hasInlineVideo = ui.clipMode == ClipDisplayMode.VIDEO && ui.clipInfo != null
                                val targetAspect = if (hasInlineVideo) 16f / 9f else 1f
                                val animatedAspect by animateFloatAsState(
                                    targetValue = targetAspect,
                                    animationSpec = spring(dampingRatio = 0.8f, stiffness = 360f),
                                    label = "art_aspect",
                                )
                                val artCorner by animateDpAsState(
                                    targetValue = if (hasInlineVideo) 20.dp else 28.dp,
                                    animationSpec = spring(dampingRatio = 0.8f, stiffness = 360f),
                                    label = "art_corner",
                                )

                                // Artwork / Inline Video Clip
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .weight(1f),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .fillMaxWidth(0.92f)
                                            .aspectRatio(animatedAspect)
                                            .then(sharedArtMod)
                                            .shadow(20.dp, RoundedCornerShape(artCorner))
                                            .clip(RoundedCornerShape(artCorner))
                                            .background(scheme.surfaceContainerHigh)
                                            .pointerInput(track.id, fallbackDurMs) {
                                                detectTapGestures(
                                                    onDoubleTap = { offset ->
                                                        val cur = progressFlow.value.positionMs
                                                        if (offset.x < size.width / 2f) {
                                                            vm.playbackController.seekTo((cur - 10_000L).coerceAtLeast(0L))
                                                            seekBadgeText = "-10s"
                                                        } else {
                                                            vm.playbackController.seekTo((cur + 10_000L).coerceAtMost(fallbackDurMs))
                                                            seekBadgeText = "+10s"
                                                        }
                                                    },
                                                )
                                            },
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        AnimatedContent(
                                            targetState = track.id to artUrl,
                                            transitionSpec = {
                                                (fadeIn(tween(260)) + scaleIn(initialScale = 0.93f, animationSpec = spring(dampingRatio = 0.8f, stiffness = 380f)))
                                                    .togetherWith(fadeOut(tween(180)) + scaleOut(targetScale = 0.96f, animationSpec = tween(180)))
                                            },
                                            label = "np_art_swap",
                                        ) { (_, url) ->
                                            if (url != null) {
                                                AsyncImage(
                                                    model = url,
                                                    contentDescription = track.title,
                                                    contentScale = ContentScale.Crop,
                                                    modifier = Modifier.fillMaxSize(),
                                                )
                                            } else {
                                                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                                                    Icon(Icons.Rounded.MusicNote, null, modifier = Modifier.size(64.dp))
                                                }
                                            }
                                        }

                                        if (ui.clipMode == ClipDisplayMode.VIDEO && !isFullscreen) {
                                            if (ui.clipInfo != null) {
                                                VideoClipSurface(
                                                    clipInfo = ui.clipInfo,
                                                    isPlaying = isPlaying,
                                                    progressFlow = progressFlow,
                                                    zoomCrop = false,
                                                    onError = { vm.retryClip() },
                                                    modifier = Modifier.fillMaxSize(),
                                                )
                                                FilledTonalIconButton(
                                                    onClick = { isFullscreen = true },
                                                    colors = IconButtonDefaults.filledTonalIconButtonColors(
                                                        containerColor = Color.Black.copy(alpha = 0.62f),
                                                        contentColor = Color.White,
                                                    ),
                                                    modifier = Modifier
                                                        .align(Alignment.BottomEnd)
                                                        .padding(8.dp)
                                                        .size(34.dp),
                                                ) {
                                                    Icon(Icons.Rounded.Fullscreen, contentDescription = strings.fullscreen, modifier = Modifier.size(20.dp))
                                                }
                                            } else if (ui.clipLoading) {
                                                Surface(
                                                    shape = CircleShape,
                                                    color = Color.Black.copy(alpha = 0.72f),
                                                    modifier = Modifier
                                                        .align(Alignment.BottomCenter)
                                                        .padding(bottom = 12.dp),
                                                ) {
                                                    Row(
                                                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                                                        verticalAlignment = Alignment.CenterVertically,
                                                    ) {
                                                        CircularProgressIndicator(
                                                            color = Color.White,
                                                            strokeWidth = 2.dp,
                                                            modifier = Modifier.size(14.dp),
                                                        )
                                                        Spacer(Modifier.width(8.dp))
                                                        Text(strings.videoLoading, color = Color.White, style = MaterialTheme.typography.labelMedium)
                                                    }
                                                }
                                            } else if (ui.clipError != null) {
                                                Surface(
                                                    shape = CircleShape,
                                                    color = Color.Black.copy(alpha = 0.74f),
                                                    modifier = Modifier
                                                        .align(Alignment.BottomCenter)
                                                        .padding(bottom = 12.dp),
                                                ) {
                                                    Row(
                                                        modifier = Modifier.padding(start = 14.dp, end = 6.dp, top = 4.dp, bottom = 4.dp),
                                                        verticalAlignment = Alignment.CenterVertically,
                                                    ) {
                                                        Icon(Icons.Rounded.VideocamOff, null, tint = Color.White, modifier = Modifier.size(16.dp))
                                                        Spacer(Modifier.width(6.dp))
                                                        Text(
                                                            text = ui.clipError ?: strings.noClipHint,
                                                            color = Color.White,
                                                            style = MaterialTheme.typography.labelMedium,
                                                            maxLines = 1,
                                                        )
                                                        IconButton(
                                                            onClick = { vm.retryClip() },
                                                            modifier = Modifier.size(28.dp),
                                                        ) {
                                                            Icon(Icons.Rounded.Refresh, contentDescription = strings.retry, tint = Color.White, modifier = Modifier.size(16.dp))
                                                        }
                                                    }
                                                }
                                            }
                                        }

                                        androidx.compose.animation.AnimatedVisibility(
                                            visible = seekBadgeText != null,
                                            enter = fadeIn(tween(120)) + scaleIn(initialScale = 0.85f),
                                            exit = fadeOut(tween(180)),
                                        ) {
                                            Surface(
                                                shape = CircleShape,
                                                color = Color.Black.copy(alpha = 0.72f),
                                            ) {
                                                Text(
                                                    text = seekBadgeText.orEmpty(),
                                                    color = Color.White,
                                                    fontWeight = FontWeight.Bold,
                                                    style = MaterialTheme.typography.titleMedium,
                                                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 10.dp),
                                                )
                                            }
                                        }
                                    }
                                }

                                // Metadata + Actions
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(
                                            text = track.title,
                                            style = MaterialTheme.typography.headlineSmall,
                                            fontWeight = FontWeight.ExtraBold,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        Text(
                                            text = track.artistDisplay(),
                                            style = MaterialTheme.typography.bodyLarge,
                                            color = scheme.primary,
                                            fontWeight = FontWeight.Medium,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                            modifier = Modifier.clickable {
                                                val first = track.artists.firstOrNull()
                                                vm.openArtist(first?.id, first?.name.orEmpty(), track.id, track.title)
                                            },
                                        )
                                        track.album?.name?.takeIf { it.isNotBlank() }?.let { albName ->
                                            Spacer(Modifier.height(3.dp))
                                            Row(
                                                verticalAlignment = Alignment.CenterVertically,
                                                modifier = Modifier.then(
                                                    if (!track.album?.id.isNullOrBlank()) {
                                                        Modifier.clickable {
                                                            vm.openPlaylistOrAlbum(track.album!!.id!!, albName)
                                                            vm.setNowPlayingOpen(false)
                                                        }
                                                    } else Modifier,
                                                ),
                                            ) {
                                                Icon(
                                                    imageVector = Icons.Rounded.Album,
                                                    contentDescription = null,
                                                    tint = scheme.onSurfaceVariant,
                                                    modifier = Modifier.size(14.dp),
                                                )
                                                Spacer(Modifier.width(5.dp))
                                                Text(
                                                    text = albName,
                                                    style = MaterialTheme.typography.bodySmall,
                                                    color = scheme.onSurfaceVariant,
                                                    maxLines = 1,
                                                    overflow = TextOverflow.Ellipsis,
                                                )
                                            }
                                        }
                                        playback.activeStream?.let { st ->
                                            Spacer(Modifier.height(4.dp))
                                            Surface(
                                                shape = CircleShape,
                                                color = scheme.secondaryContainer.copy(alpha = 0.72f),
                                            ) {
                                                Text(
                                                    text = "${st.codec.uppercase()} ${st.bitrateBps / 1000} kbps · ${st.clientUsed}",
                                                    style = MaterialTheme.typography.labelSmall,
                                                    fontWeight = FontWeight.SemiBold,
                                                    color = scheme.onSecondaryContainer,
                                                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
                                                )
                                            }
                                        }

                                        androidx.compose.animation.AnimatedVisibility(
                                            visible = seekBadgeText != null,
                                            enter = fadeIn(tween(120)) + scaleIn(initialScale = 0.85f),
                                            exit = fadeOut(tween(180)),
                                        ) {
                                            Surface(
                                                shape = CircleShape,
                                                color = Color.Black.copy(alpha = 0.72f),
                                            ) {
                                                Text(
                                                    text = seekBadgeText.orEmpty(),
                                                    color = Color.White,
                                                    fontWeight = FontWeight.Bold,
                                                    style = MaterialTheme.typography.titleMedium,
                                                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 10.dp),
                                                )
                                            }
                                        }
                                    }
                                    IconButton(onClick = {
                                        if (downloaded) vm.deleteDownloadedTrack(track.id) else vm.downloadTrack(track)
                                    }) {
                                        if (downloading) {
                                            CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                                        } else {
                                            Icon(
                                                imageVector = if (downloaded) Icons.Rounded.DownloadDone else Icons.Rounded.Download,
                                                contentDescription = null,
                                                tint = if (downloaded) scheme.primary else scheme.onSurfaceVariant,
                                            )
                                        }
                                    }
                                    IconButton(onClick = { vm.toggleLikeTrack(track) }) {
                                        Icon(
                                            imageVector = if (liked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                                            contentDescription = null,
                                            tint = if (liked) scheme.primary else scheme.onSurfaceVariant,
                                            modifier = Modifier.graphicsLayer {
                                                scaleX = likeScale
                                                scaleY = likeScale
                                            },
                                        )
                                    }
                                }

                                Spacer(Modifier.height(10.dp))

                                FlopySeekSection(
                                    progressFlow = progressFlow,
                                    fallbackDurationMs = fallbackDurMs,
                                    isPlaying = isPlaying,
                                    onSeek = { vm.playbackController.seekTo(it) },
                                    timeColor = scheme.onSurfaceVariant,
                                )

                                Spacer(Modifier.height(10.dp))

                                // Transport controls
                                Row(
                                    modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp),
                                    horizontalArrangement = Arrangement.SpaceEvenly,
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    FilledTonalIconButton(
                                        onClick = { vm.playbackController.toggleShuffle() },
                                        colors = IconButtonDefaults.filledTonalIconButtonColors(
                                            containerColor = if (playback.isShuffleEnabled) scheme.primaryContainer else Color.Transparent,
                                            contentColor = if (playback.isShuffleEnabled) scheme.onPrimaryContainer else scheme.onSurfaceVariant,
                                        ),
                                    ) {
                                        Icon(Icons.Rounded.Shuffle, contentDescription = strings.shuffle)
                                    }
                                    IconButton(
                                        onClick = { vm.playbackController.skipPrevious() },
                                        modifier = Modifier.size(52.dp).bouncePress(0.9f),
                                    ) {
                                        Icon(Icons.Rounded.SkipPrevious, null, modifier = Modifier.size(34.dp))
                                    }
                                    Surface(
                                        onClick = { vm.playbackController.togglePlayPause() },
                                        shape = RoundedCornerShape(playShapeRadius),
                                        color = scheme.primary,
                                        contentColor = scheme.onPrimary,
                                        shadowElevation = 6.dp,
                                        modifier = Modifier.size(72.dp).then(sharedPlayMod).bouncePress(0.93f),
                                    ) {
                                        Box(contentAlignment = Alignment.Center) {
                                            if (isBusy) {
                                                CircularProgressIndicator(
                                                    color = scheme.onPrimary,
                                                    modifier = Modifier.size(28.dp),
                                                )
                                            } else {
                                                AnimatedContent(
                                                    targetState = isPlaying,
                                                    transitionSpec = {
                                                        (fadeIn(tween(180)) + scaleIn(initialScale = 0.65f, animationSpec = tween(240, easing = FastOutSlowInEasing)))
                                                            .togetherWith(fadeOut(tween(140)) + scaleOut(targetScale = 0.65f, animationSpec = tween(140)))
                                                    },
                                                    label = "np_play_icon",
                                                ) { playing ->
                                                    Icon(
                                                        imageVector = if (playing) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                                                        contentDescription = null,
                                                        modifier = Modifier.size(36.dp),
                                                    )
                                                }
                                            }
                                        }

                                        androidx.compose.animation.AnimatedVisibility(
                                            visible = seekBadgeText != null,
                                            enter = fadeIn(tween(120)) + scaleIn(initialScale = 0.85f),
                                            exit = fadeOut(tween(180)),
                                        ) {
                                            Surface(
                                                shape = CircleShape,
                                                color = Color.Black.copy(alpha = 0.72f),
                                            ) {
                                                Text(
                                                    text = seekBadgeText.orEmpty(),
                                                    color = Color.White,
                                                    fontWeight = FontWeight.Bold,
                                                    style = MaterialTheme.typography.titleMedium,
                                                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 10.dp),
                                                )
                                            }
                                        }
                                    }
                                    IconButton(
                                        onClick = { vm.playbackController.skipNext() },
                                        modifier = Modifier.size(52.dp).bouncePress(0.9f),
                                    ) {
                                        Icon(Icons.Rounded.SkipNext, null, modifier = Modifier.size(34.dp))
                                    }
                                    FilledTonalIconButton(
                                        onClick = { vm.playbackController.cycleRepeatMode() },
                                        colors = IconButtonDefaults.filledTonalIconButtonColors(
                                            containerColor = if (playback.repeatMode != RepeatMode.OFF) scheme.primaryContainer else Color.Transparent,
                                            contentColor = if (playback.repeatMode != RepeatMode.OFF) scheme.onPrimaryContainer else scheme.onSurfaceVariant,
                                        ),
                                    ) {
                                        Icon(
                                            imageVector = when (playback.repeatMode) {
                                                RepeatMode.ONE -> Icons.Rounded.RepeatOne
                                                else -> Icons.Rounded.Repeat
                                            },
                                            contentDescription = strings.repeat,
                                        )
                                    }
                                }

                                // Quick Tools: Sleep Timer & Equalizer
                                val sleepActive = playback.sleepAfterTrack || playback.sleepTimerEndEpochMs != null
                                val sleepLabel = when {
                                    playback.sleepAfterTrack -> strings.sleepAfterTrack
                                    playback.sleepTimerEndEpochMs != null -> {
                                        val minsLeft = (((playback.sleepTimerEndEpochMs - System.currentTimeMillis()) / 60_000L) + 1L).coerceAtLeast(1L)
                                        "${minsLeft} ${strings.sleepMinutesUnit}"
                                    }
                                    else -> strings.sleepTimer
                                }
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .horizontalScroll(rememberScrollState())
                                        .padding(bottom = 10.dp),
                                    horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    FilterChip(
                                        selected = sleepActive,
                                        onClick = { sleepSheetOpen = true },
                                        leadingIcon = { Icon(Icons.Rounded.Bedtime, null, modifier = Modifier.size(16.dp)) },
                                        label = { Text(sleepLabel, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                    )
                                    FilterChip(
                                        selected = ui.prefs.eq.enabled || kotlin.math.abs(ui.prefs.eq.speed - 1f) > 0.02f,
                                        onClick = { eqSheetOpen = true },
                                        leadingIcon = { Icon(Icons.Rounded.Tune, null, modifier = Modifier.size(16.dp)) },
                                        label = { Text(strings.equalizer, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                    )
                                    FilterChip(
                                        selected = handoffSheetOpen,
                                        onClick = {
                                            vm.refreshLanSync()
                                            handoffSheetOpen = true
                                        },
                                        leadingIcon = { Icon(Icons.Rounded.Devices, null, modifier = Modifier.size(16.dp)) },
                                        label = { Text(strings.handoffTitle, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                    )
                                }
                            }
                        }

                        1 -> {
                            LyricsTabBody(
                                lyrics = ui.lyrics,
                                loading = ui.lyricsLoading,
                                selectedProvider = ui.selectedLyricsProvider,
                                cachedSources = ui.lyricsSources,
                                progressFlow = progressFlow,
                                fallbackDurationMs = fallbackDurMs,
                                isPlaying = isPlaying,
                                offsetMs = ui.prefs.lyricsOffsetMs,
                                bgVideoActive = bgVideoActive,
                                strings = strings,
                                onSeek = { vm.playbackController.seekTo(it) },
                                onSelectProvider = { prov, force ->
                                    vm.loadLyricsForTrack(track, forceRefresh = force, provider = prov)
                                },
                                onOffsetChange = { next -> vm.updatePreferences(ui.prefs.copy(lyricsOffsetMs = next)) },
                            )
                        }

                        else -> {
                            QueueTabBody(
                                playback = playback,
                                strings = strings,
                                vm = vm,
                            )
                        }
                    }
                }
            }

            // Fullscreen Video Cinema Mode
            AnimatedVisibility(
                visible = isFullscreen && ui.clipMode != ClipDisplayMode.ARTWORK,
                enter = fadeIn(tween(220)),
                exit = fadeOut(tween(180)),
            ) {
                FullscreenClipOverlay(
                    track = track,
                    blurredBackdrop = blurredBackdrop,
                    clipInfo = ui.clipInfo,
                    clipLoading = ui.clipLoading,
                    clipError = ui.clipError,
                    isPlaying = isPlaying,
                    isBusy = isBusy,
                    progressFlow = progressFlow,
                    fallbackDurationMs = fallbackDurMs,
                    strings = strings,
                    onTogglePlayPause = { vm.playbackController.togglePlayPause() },
                    onPrev = { vm.playbackController.skipPrevious() },
                    onNext = { vm.playbackController.skipNext() },
                    onSeek = { vm.playbackController.seekTo(it) },
                    onRetry = { vm.retryClip() },
                    onExit = { isFullscreen = false },
                )
            }
        }
    }

    if (moreSheetOpen) {
        TrackOptionsBottomSheet(
            track = track,
            isLiked = liked,
            isDownloaded = downloaded,
            isDownloading = downloading,
            strings = strings,
            onDismiss = { moreSheetOpen = false },
            onPlayNext = { vm.playbackController.playNextInQueue(track) },
            onAddToQueue = { vm.playbackController.addToQueueEnd(track) },
            onToggleLike = { vm.toggleLikeTrack(track) },
            onDownload = { vm.downloadTrack(track) },
            onDeleteDownload = { vm.deleteDownloadedTrack(track.id) },
            onAddToPlaylist = { vm.openPlaylistPicker(track) },
            onOpenArtist = {
                val first = track.artists.firstOrNull()
                vm.openArtist(first?.id, first?.name.orEmpty(), track.id, track.title)
            },
            onStartRadio = { vm.playbackController.startRadio(track) },
        )
    }

    if (sleepSheetOpen) {
        SleepTimerBottomSheet(
            playback = playback,
            strings = strings,
            onDismiss = { sleepSheetOpen = false },
            onSetSleepTimer = { mins, afterTrack ->
                vm.playbackController.setSleepTimer(mins, afterTrack)
                sleepSheetOpen = false
            },
        )
    }

    if (eqSheetOpen) {
        EqualizerBottomSheet(
            eq = ui.prefs.eq,
            customPresets = ui.prefs.customEqPresets,
            strings = strings,
            onDismiss = { eqSheetOpen = false },
            onUpdateEq = { nextEq -> vm.updatePreferences(ui.prefs.copy(eq = nextEq)) },
            onSaveCustomPreset = { name -> vm.saveCustomEqPreset(name) },
            onDeleteCustomPreset = { id -> vm.deleteCustomEqPreset(id) },
        )
    }

    if (handoffSheetOpen) {
        HandoffBottomSheet(
            peers = ui.syncPeers,
            busy = ui.syncBusy,
            strings = strings,
            onDismiss = { handoffSheetOpen = false },
            onSendHandoff = { peerId ->
                vm.sendPlaybackHandoff(peerId)
                handoffSheetOpen = false
            },
            onPullHandoff = { peerId ->
                vm.pullPlaybackHandoff(peerId)
                handoffSheetOpen = false
            },
        )
    }
}

@kotlin.OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun HandoffBottomSheet(
    peers: List<SyncPeer>,
    busy: Boolean,
    strings: AppStrings,
    onDismiss: () -> Unit,
    onSendHandoff: (String) -> Unit,
    onPullHandoff: (String) -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp)
                .padding(bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(
                text = strings.handoffTitle,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
            )
            if (peers.isEmpty()) {
                Text(
                    text = strings.syncNoPeers,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            } else {
                peers.forEach { peer ->
                    Surface(
                        shape = RoundedCornerShape(14.dp),
                        color = MaterialTheme.colorScheme.surfaceContainerHighest.copy(alpha = 0.6f),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Column(modifier = Modifier.padding(12.dp)) {
                            Text(
                                text = peer.deviceName,
                                style = MaterialTheme.typography.titleSmall,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Text(
                                text = "${peer.ip}:${peer.port}",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Spacer(Modifier.height(8.dp))
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                FilledTonalButton(
                                    enabled = !busy,
                                    onClick = { onSendHandoff(peer.deviceId) },
                                    modifier = Modifier.weight(1f),
                                ) {
                                    Text(strings.syncSendHandoff, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                }
                                OutlinedButton(
                                    enabled = !busy,
                                    onClick = { onPullHandoff(peer.deviceId) },
                                    modifier = Modifier.weight(1f),
                                ) {
                                    Text(strings.syncPullHandoff, maxLines = 1, overflow = TextOverflow.Ellipsis)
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
private fun FullscreenClipOverlay(
    track: Track,
    blurredBackdrop: ImageBitmap?,
    clipInfo: ResolvedVideoStream?,
    clipLoading: Boolean,
    clipError: String?,
    isPlaying: Boolean,
    isBusy: Boolean,
    progressFlow: StateFlow<PlaybackProgress>,
    fallbackDurationMs: Long,
    strings: AppStrings,
    onTogglePlayPause: () -> Unit,
    onPrev: () -> Unit,
    onNext: () -> Unit,
    onSeek: (Long) -> Unit,
    onRetry: () -> Unit,
    onExit: () -> Unit,
) {
    var hudVisible by remember { mutableStateOf(true) }
    LaunchedEffect(hudVisible, isPlaying) {
        if (hudVisible && isPlaying) {
            delay(2800L)
            hudVisible = false
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.Black)
            .pointerInput(Unit) {
                detectTapGestures(
                    onTap = { hudVisible = !hudVisible },
                    onDoubleTap = { onExit() },
                )
            },
        contentAlignment = Alignment.Center,
    ) {
        if (blurredBackdrop != null) {
            Image(
                bitmap = blurredBackdrop,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize().alpha(0.45f),
            )
        }
        if (clipInfo != null) {
            VideoClipSurface(
                clipInfo = clipInfo,
                isPlaying = isPlaying,
                progressFlow = progressFlow,
                zoomCrop = false,
                onError = onRetry,
                modifier = Modifier.fillMaxSize(),
            )
        } else if (clipLoading) {
            CircularProgressIndicator(color = Color.White)
        } else if (clipError != null) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(strings.videoUnavailable, color = Color.White)
                Spacer(Modifier.height(8.dp))
                FilledTonalButton(onClick = onRetry) { Text(strings.retry) }
            }
        }

        AnimatedVisibility(
            visible = hudVisible,
            enter = fadeIn(tween(200)),
            exit = fadeOut(tween(220)),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            colors = listOf(
                                Color.Black.copy(alpha = 0.72f),
                                Color.Transparent,
                                Color.Transparent,
                                Color.Black.copy(alpha = 0.84f),
                            ),
                        ),
                    )
                    .statusBarsPadding()
                    .navigationBarsPadding()
                    .padding(horizontal = 20.dp, vertical = 16.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth().align(Alignment.TopCenter),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = track.title,
                            style = MaterialTheme.typography.titleLarge,
                            fontWeight = FontWeight.Bold,
                            color = Color.White,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = track.artistDisplay(),
                            style = MaterialTheme.typography.bodyMedium,
                            color = Color.White.copy(alpha = 0.75f),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        val fsContext = LocalContext.current
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && clipInfo != null) {
                            FilledTonalIconButton(
                                onClick = {
                                    (fsContext as? com.flopercin.flopytubem.MainActivity)?.enterVideoPip()
                                },
                                colors = IconButtonDefaults.filledTonalIconButtonColors(
                                    containerColor = Color.White.copy(alpha = 0.16f),
                                    contentColor = Color.White,
                                ),
                            ) {
                                Icon(Icons.Rounded.PictureInPictureAlt, contentDescription = strings.pipMode)
                            }
                        }
                        FilledTonalButton(
                            onClick = onExit,
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = Color.White.copy(alpha = 0.16f),
                                contentColor = Color.White,
                            ),
                        ) {
                            Icon(Icons.Rounded.FullscreenExit, null)
                            Spacer(Modifier.width(6.dp))
                            Text(strings.exitFullscreen, maxLines = 1, softWrap = false)
                        }
                    }
                }

                Column(
                    modifier = Modifier.fillMaxWidth().align(Alignment.BottomCenter),
                ) {
                    FlopySeekSection(
                        progressFlow = progressFlow,
                        fallbackDurationMs = fallbackDurationMs,
                        isPlaying = isPlaying,
                        onSeek = onSeek,
                        timeColor = Color.White.copy(alpha = 0.8f),
                    )
                    Spacer(Modifier.height(8.dp))
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.Center,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        IconButton(onClick = onPrev) {
                            Icon(Icons.Rounded.SkipPrevious, null, tint = Color.White, modifier = Modifier.size(32.dp))
                        }
                        Spacer(Modifier.width(18.dp))
                        FilledIconButton(
                            onClick = onTogglePlayPause,
                            modifier = Modifier.size(58.dp),
                        ) {
                            if (isBusy) {
                                CircularProgressIndicator(color = MaterialTheme.colorScheme.onPrimary, modifier = Modifier.size(22.dp))
                            } else {
                                Icon(
                                    imageVector = if (isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                                    contentDescription = null,
                                    modifier = Modifier.size(30.dp),
                                )
                            }
                        }
                        Spacer(Modifier.width(18.dp))
                        IconButton(onClick = onNext) {
                            Icon(Icons.Rounded.SkipNext, null, tint = Color.White, modifier = Modifier.size(32.dp))
                        }
                    }
                }
            }
        }
    }
}

@OptIn(UnstableApi::class)
@Composable
fun VideoClipSurface(
    clipInfo: ResolvedVideoStream,
    isPlaying: Boolean,
    progressFlow: StateFlow<PlaybackProgress>,
    zoomCrop: Boolean = false,
    targetAlpha: Float = 1f,
    onError: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val resizeMode = if (zoomCrop) AspectRatioFrameLayout.RESIZE_MODE_ZOOM else AspectRatioFrameLayout.RESIZE_MODE_FIT
    val context = LocalContext.current
    val progressState = progressFlow.collectAsState()
    var firstFrameRendered by remember(clipInfo.url) { mutableStateOf(false) }
    var videoAspectRatio by remember(clipInfo.url) {
        mutableFloatStateOf(
            if (clipInfo.width > 0 && clipInfo.height > 0) {
                clipInfo.width.toFloat() / clipInfo.height.toFloat()
            } else {
                16f / 9f
            },
        )
    }
    val videoAlpha by animateFloatAsState(
        targetValue = if (firstFrameRendered) targetAlpha else 0f,
        animationSpec = tween(260, easing = FastOutSlowInEasing),
        label = "video_fade_in",
    )

    val player = remember(clipInfo.url) {
        val headers = buildMap {
            clipInfo.origin?.takeIf(String::isNotBlank)?.let { put("Origin", it) }
            clipInfo.referer?.takeIf(String::isNotBlank)?.let { put("Referer", it) }
        }
        val httpFactory = DefaultHttpDataSource.Factory()
            .setUserAgent(clipInfo.userAgent)
            .setDefaultRequestProperties(headers)
            .setAllowCrossProtocolRedirects(true)

        ExoPlayer.Builder(context)
            .setMediaSourceFactory(DefaultMediaSourceFactory(httpFactory))
            .build().apply {
                volume = 0f
                repeatMode = Player.REPEAT_MODE_ONE
                setMediaItem(MediaItem.fromUri(Uri.parse(clipInfo.url)))
                seekTo(progressState.value.positionMs.coerceAtLeast(0L))
                prepare()
                playWhenReady = isPlaying
            }
    }

    DisposableEffect(player) {
        val listener = object : Player.Listener {
            override fun onVideoSizeChanged(videoSize: VideoSize) {
                if (videoSize.width > 0 && videoSize.height > 0) {
                    videoAspectRatio = (videoSize.width.toFloat() * videoSize.pixelWidthHeightRatio) / videoSize.height.toFloat()
                }
            }

            override fun onRenderedFirstFrame() {
                firstFrameRendered = true
            }

            override fun onPlayerError(error: PlaybackException) {
                onError()
            }
        }
        player.addListener(listener)
        onDispose {
            player.removeListener(listener)
            player.release()
        }
    }

    LaunchedEffect(player, isPlaying) {
        player.playWhenReady = isPlaying
    }

    LaunchedEffect(player, progressState.value.positionMs) {
        val pos = progressState.value.positionMs
        if (player.playbackState == Player.STATE_READY && abs(player.currentPosition - pos) > 1500L) {
            player.seekTo(pos.coerceAtLeast(0L))
        }
    }

    AndroidView(
        modifier = modifier.graphicsLayer { alpha = videoAlpha },
        factory = { ctx ->
            val textureView = TextureView(ctx).apply {
                isOpaque = false
                layoutParams = ViewGroup.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT,
                )
            }
            AspectRatioFrameLayout(ctx).apply {
                this.resizeMode = resizeMode
                setAspectRatio(videoAspectRatio)
                addView(textureView)
                tag = textureView
                player.setVideoTextureView(textureView)
            }
        },
        update = { container ->
            container.resizeMode = resizeMode
            container.setAspectRatio(videoAspectRatio)
            val tv = container.tag as? TextureView
            if (tv != null) {
                player.setVideoTextureView(tv)
            }
        },
    )
}

private fun lyricsProviderLabel(provider: LyricsProvider, strings: AppStrings): String = when (provider) {
    LyricsProvider.AUTO -> strings.lyricsSourceAuto
    LyricsProvider.YTM -> "YouTube Music"
    LyricsProvider.LRCLIB -> "LRCLIB"
    LyricsProvider.NETEASE -> "NetEase"
    LyricsProvider.LYRICS_OVH -> "Lyrics.ovh"
    LyricsProvider.WHISPER_AI -> "AI (Whisper)"
}

private fun activeLyricsChipLabel(
    lyrics: LyricsData?,
    selectedProvider: LyricsProvider,
    strings: AppStrings,
): String {
    if (lyrics != null && lyrics.source != LyricsSource.NONE) {
        val attr = lyrics.attribution?.takeIf { it.isNotBlank() }
        if (attr != null) return attr
        lyrics.provider?.let { return lyricsProviderLabel(it, strings) }
        return if (lyrics.lines.isNotEmpty()) strings.syncedLyrics else strings.plainLyrics
    }
    return if (selectedProvider == LyricsProvider.AUTO) {
        strings.lyricsSourceTitle
    } else {
        lyricsProviderLabel(selectedProvider, strings)
    }
}

@Composable
private fun LyricsTabBody(
    lyrics: LyricsData?,
    loading: Boolean,
    selectedProvider: LyricsProvider,
    cachedSources: List<LyricsSourceOption>,
    progressFlow: StateFlow<PlaybackProgress>,
    fallbackDurationMs: Long,
    isPlaying: Boolean,
    offsetMs: Int,
    bgVideoActive: Boolean,
    strings: AppStrings,
    onSeek: (Long) -> Unit,
    onSelectProvider: (LyricsProvider, Boolean) -> Unit,
    onOffsetChange: (Int) -> Unit,
) {
    var sourceSheetOpen by remember { mutableStateOf(false) }
    val listState = rememberLazyListState()
    val scheme = MaterialTheme.colorScheme
    val style = FlopyThemeExtras.style
    val progressState = progressFlow.collectAsState()
    val durationMs = (progressState.value.durationMs.takeIf { it > 0L } ?: fallbackDurationMs).coerceAtLeast(1L)
    val smoothPosState = rememberSmoothPositionMs(
        progressState = progressState,
        isPlaying = isPlaying,
        fallbackDurationMs = durationMs,
    )
    var quantizedPosMs by remember { mutableLongStateOf(progressState.value.positionMs) }

    LaunchedEffect(isPlaying, progressState.value.anchorWallMs, progressState.value.positionMs, durationMs) {
        val snap = progressState.value
        quantizedPosMs = snap.positionMs.coerceIn(0L, durationMs)
        if (isPlaying && snap.anchorWallMs > 0L) {
            while (true) {
                delay(100L)
                val cur = progressState.value
                val elapsed = (SystemClock.elapsedRealtime() - cur.anchorWallMs).coerceAtLeast(0L)
                quantizedPosMs = (cur.positionMs + elapsed).coerceIn(0L, durationMs)
            }
        }
    }

    val syncedPos = quantizedPosMs + offsetMs
    var userScrollLockUntil by remember { mutableLongStateOf(0L) }

    LaunchedEffect(listState.isScrollInProgress) {
        if (listState.isScrollInProgress) {
            userScrollLockUntil = SystemClock.elapsedRealtime() + 3_200L
        }
    }

    val anchorIdx = remember(lyrics, syncedPos) {
        if (lyrics == null || lyrics.lines.isEmpty()) -1
        else lyrics.lines.indexOfLast { it.startTimeMs <= syncedPos }
    }

    val isIntroInterlude = remember(lyrics, syncedPos) {
        val lines = lyrics?.lines
        !lines.isNullOrEmpty() && lines.first().startTimeMs > 4_000L && syncedPos < lines.first().startTimeMs
    }

    fun lineEffectiveEnd(idx: Int): Long {
        if (lyrics == null || idx !in lyrics.lines.indices) return durationMs
        val line = lyrics.lines[idx]
        val start = line.startTimeMs
        val nextStart = lyrics.lines.getOrNull(idx + 1)?.startTimeMs ?: durationMs
        val explicitEnd = line.endTimeMs?.takeIf { it > start } ?: nextStart
        if (explicitEnd < nextStart - 400L) return explicitEnd
        val gap = (nextStart - start).coerceAtLeast(0L)
        if (gap > 5_000L) {
            val est = (line.text.length * 130L + 1_900L).coerceIn(3_200L, 6_500L)
            return minOf(nextStart, start + est)
        }
        return explicitEnd
    }

    val isInterlude = remember(lyrics, anchorIdx, syncedPos, durationMs) {
        anchorIdx >= 0 && syncedPos > lineEffectiveEnd(anchorIdx)
    }
    val activeIdx = if (isIntroInterlude || isInterlude) -1 else anchorIdx

    LaunchedEffect(anchorIdx) {
        if (anchorIdx >= 0 && SystemClock.elapsedRealtime() > userScrollLockUntil) {
            listState.animateScrollToItem((anchorIdx - 2).coerceAtLeast(0))
        }
    }

    val containerBg = when {
        bgVideoActive -> Color.Black.copy(alpha = if (style.isGlass) 0.44f else 0.56f)
        style.isGlass -> scheme.surfaceContainerHigh.copy(alpha = 0.42f)
        else -> Color.Transparent
    }
    val headerInk = if (bgVideoActive) Color.White else scheme.primary
    val pillBg = if (bgVideoActive) Color.White.copy(alpha = 0.14f) else scheme.onSurface.copy(alpha = 0.08f)
    val pillInk = if (bgVideoActive) Color.White else scheme.onSurface
    val textShadow = if (bgVideoActive) {
        androidx.compose.ui.graphics.Shadow(
            color = Color.Black.copy(alpha = 0.65f),
            offset = Offset(0f, 2f),
            blurRadius = 8f,
        )
    } else null

    Surface(
        modifier = Modifier.fillMaxSize(),
        shape = RoundedCornerShape(24.dp),
        color = containerBg,
        border = if (bgVideoActive || style.isGlass) {
            BorderStroke(
                1.dp,
                (if (bgVideoActive) Color.White else scheme.outline).copy(
                    alpha = if (bgVideoActive) 0.14f else if (style.isDark) 0.12f else 0.16f,
                ),
            )
        } else null,
    ) {
        Column(
            modifier = if (bgVideoActive || style.isGlass) {
                Modifier.fillMaxSize().padding(horizontal = 12.dp, vertical = 10.dp)
            } else {
                Modifier.fillMaxSize()
            },
        ) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    modifier = Modifier.weight(1f),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Surface(
                        onClick = { sourceSheetOpen = true },
                        shape = CircleShape,
                        color = pillBg,
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Text(
                                text = activeLyricsChipLabel(lyrics, selectedProvider, strings),
                                style = MaterialTheme.typography.labelMedium,
                                color = headerInk,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.widthIn(max = 132.dp),
                            )
                            Icon(
                                Icons.Rounded.ExpandMore,
                                contentDescription = strings.lyricsSourceTitle,
                                tint = headerInk,
                                modifier = Modifier.size(16.dp),
                            )
                        }
                    }
                    IconButton(
                        onClick = { onSelectProvider(selectedProvider, true) },
                        modifier = Modifier.size(34.dp),
                    ) {
                        Icon(
                            Icons.Rounded.Refresh,
                            contentDescription = strings.refreshLyrics,
                            tint = if (bgVideoActive) Color.White else scheme.onSurface,
                            modifier = Modifier.size(17.dp),
                        )
                    }
                }
                Surface(
                    shape = CircleShape,
                    color = pillBg,
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        TextButton(
                            onClick = { userScrollLockUntil = 0L; onOffsetChange((offsetMs - 200).coerceIn(-10000, 10000)) },
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                        ) { Text("-0.2s", color = pillInk, fontSize = 12.sp, maxLines = 1, softWrap = false) }
                        TextButton(
                            onClick = { userScrollLockUntil = 0L; onOffsetChange(0) },
                            contentPadding = PaddingValues(horizontal = 6.dp, vertical = 2.dp),
                        ) {
                            Text(
                                text = if (offsetMs >= 0) "+${offsetMs / 1000f}s" else "${offsetMs / 1000f}s",
                                color = pillInk,
                                fontSize = 12.sp,
                                fontWeight = if (offsetMs != 0) FontWeight.Bold else FontWeight.Normal,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                        TextButton(
                            onClick = { userScrollLockUntil = 0L; onOffsetChange((offsetMs + 200).coerceIn(-10000, 10000)) },
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                        ) { Text("+0.2s", color = pillInk, fontSize = 12.sp, maxLines = 1, softWrap = false) }
                    }
                }
            }

            when {
                loading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
                lyrics?.isInstrumental == true -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        InterludeDotsPill()
                        Spacer(Modifier.height(10.dp))
                        Text(
                            strings.instrumental,
                            color = if (bgVideoActive) Color.White.copy(alpha = 0.85f) else scheme.onSurfaceVariant,
                        )
                    }
                }
                lyrics != null && lyrics.lines.isNotEmpty() -> {
                    LazyColumn(
                        state = listState,
                        contentPadding = PaddingValues(top = 18.dp, bottom = 96.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                        modifier = Modifier
                            .fillMaxSize()
                            .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
                            .drawWithContent {
                                drawContent()
                                drawRect(
                                    brush = Brush.verticalGradient(
                                        0f to Color.Transparent,
                                        0.06f to Color.Black,
                                        0.88f to Color.Black,
                                        1f to Color.Transparent,
                                    ),
                                    blendMode = BlendMode.DstIn,
                                )
                            },
                    ) {
                        if (isIntroInterlude) {
                            item(key = "intro_interlude") {
                                InterludeDotsPill()
                            }
                        }
                        itemsIndexed(lyrics.lines, key = { i, l -> "ly_${l.startTimeMs}_$i" }) { idx, line ->
                            val isActive = idx == activeIdx
                            val dist = if (anchorIdx >= 0) abs(idx - anchorIdx) else 99
                            val targetAlpha = when {
                                isActive -> 1f
                                dist <= 1 -> if (bgVideoActive) 0.76f else if (!style.isDark) 0.64f else 0.58f
                                else -> if (bgVideoActive) 0.46f else if (!style.isDark) 0.40f else 0.34f
                            }
                            val animAlpha by animateFloatAsState(targetValue = targetAlpha, animationSpec = tween(280), label = "ly_a")
                            val animScale by animateFloatAsState(
                                targetValue = if (isActive) 1.02f else 0.985f,
                                animationSpec = spring(dampingRatio = 0.78f, stiffness = 360f),
                                label = "ly_s",
                            )
                            val activeBgTarget = when {
                                bgVideoActive -> scheme.primary.copy(alpha = 0.30f)
                                !style.isDark -> scheme.primaryContainer.copy(alpha = 0.56f)
                                style.isAmoled -> scheme.primary.copy(alpha = 0.22f)
                                else -> scheme.primary.copy(alpha = 0.18f)
                            }
                            val bgColor by animateColorAsState(
                                targetValue = if (isActive) activeBgTarget else Color.Transparent,
                                animationSpec = tween(260),
                                label = "ly_bg",
                            )
                            val activeTextTarget = when {
                                bgVideoActive -> Color.White
                                !style.isDark -> scheme.onPrimaryContainer
                                style.isAmoled -> Color.White
                                else -> scheme.onSurface
                            }
                            val inactiveTextTarget = if (bgVideoActive) Color.White.copy(alpha = 0.88f) else scheme.onSurfaceVariant
                            val textColor by animateColorAsState(
                                targetValue = if (isActive) activeTextTarget else inactiveTextTarget,
                                animationSpec = tween(260),
                                label = "ly_txt",
                            )

                            Column {
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .graphicsLayer {
                                            scaleX = animScale
                                            scaleY = animScale
                                            transformOrigin = TransformOrigin(0f, 0.5f)
                                            alpha = animAlpha
                                        }
                                        .clip(RoundedCornerShape(16.dp))
                                        .background(bgColor)
                                        .clickable {
                                            userScrollLockUntil = 0L
                                            onSeek(line.startTimeMs)
                                        }
                                        .drawWithContent {
                                            drawContent()
                                            if (isActive) {
                                                drawLine(
                                                    color = scheme.primary,
                                                    start = Offset(0f, 10.dp.toPx()),
                                                    end = Offset(0f, size.height - 10.dp.toPx()),
                                                    strokeWidth = 3.5.dp.toPx(),
                                                )
                                                val endMs = lineEffectiveEnd(idx).coerceAtLeast(line.startTimeMs + 400L)
                                                val livePos = smoothPosState.value + offsetMs
                                                val prog = ((livePos - line.startTimeMs).toFloat() / (endMs - line.startTimeMs).toFloat()).coerceIn(0f, 1f)
                                                val pad = 14.dp.toPx()
                                                val maxW = (size.width - pad * 2).coerceAtLeast(0f)
                                                drawLine(
                                                    brush = Brush.horizontalGradient(listOf(scheme.primary, scheme.tertiary)),
                                                    start = Offset(pad, size.height - 4.dp.toPx()),
                                                    end = Offset(pad + maxW * prog, size.height - 4.dp.toPx()),
                                                    strokeWidth = 2.5.dp.toPx(),
                                                )
                                            }
                                        }
                                        .padding(horizontal = 14.dp, vertical = 12.dp),
                                ) {
                                    Text(
                                        text = line.text,
                                        style = MaterialTheme.typography.titleMedium.copy(
                                            fontSize = if (isActive) 20.sp else 18.5.sp,
                                            lineHeight = 27.sp,
                                            letterSpacing = (-0.25).sp,
                                            fontWeight = if (isActive) FontWeight.ExtraBold else FontWeight.SemiBold,
                                            shadow = textShadow,
                                        ),
                                        color = textColor,
                                    )
                                }

                                if (isInterlude && idx == anchorIdx) {
                                    Spacer(Modifier.height(6.dp))
                                    InterludeDotsPill()
                                }
                            }
                        }
                    }
                }
                !lyrics?.plainText.isNullOrBlank() -> {
                    LazyColumn(
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(bottom = 80.dp),
                    ) {
                        item {
                            val plain = lyrics.plainText.orEmpty()
                            Text(
                                text = plain,
                                style = MaterialTheme.typography.bodyLarge.copy(
                                    lineHeight = 28.sp,
                                    shadow = textShadow,
                                ),
                                color = if (bgVideoActive) Color.White else scheme.onSurface,
                                modifier = Modifier.padding(12.dp),
                            )
                        }
                    }
                }
                else -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Text(
                        strings.noLyrics,
                        color = if (bgVideoActive) Color.White.copy(alpha = 0.78f) else scheme.onSurfaceVariant,
                    )
                }
            }
        }
    }

    if (sourceSheetOpen) {
        LyricsSourcePickerSheet(
            selectedProvider = selectedProvider,
            activeLyrics = lyrics,
            cachedSources = cachedSources,
            strings = strings,
            onDismiss = { sourceSheetOpen = false },
            onSelectProvider = { prov ->
                sourceSheetOpen = false
                onSelectProvider(prov, false)
            },
        )
    }
}

@kotlin.OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LyricsSourcePickerSheet(
    selectedProvider: LyricsProvider,
    activeLyrics: LyricsData?,
    cachedSources: List<LyricsSourceOption>,
    strings: AppStrings,
    onDismiss: () -> Unit,
    onSelectProvider: (LyricsProvider) -> Unit,
) {
    val scheme = MaterialTheme.colorScheme

    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp)
                .padding(bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(
                text = strings.lyricsSourceTitle,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
            )

            val onlineList = listOf(
                LyricsProvider.AUTO,
                LyricsProvider.YTM,
                LyricsProvider.LRCLIB,
                LyricsProvider.NETEASE,
                LyricsProvider.LYRICS_OVH,
            )
            onlineList.forEach { prov ->
                val cachedOpt = cachedSources.find { it.provider == prov }
                val isSelected = selectedProvider == prov ||
                    (selectedProvider == LyricsProvider.AUTO && activeLyrics?.provider == prov)
                Surface(
                    onClick = { onSelectProvider(prov) },
                    shape = RoundedCornerShape(14.dp),
                    color = if (isSelected) scheme.primaryContainer.copy(alpha = 0.65f) else scheme.surfaceContainerHigh,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = lyricsProviderLabel(prov, strings),
                                style = MaterialTheme.typography.bodyMedium,
                                fontWeight = if (isSelected) FontWeight.Bold else FontWeight.Medium,
                            )
                            cachedOpt?.attribution?.takeIf { it.isNotBlank() }?.let { attr ->
                                Text(
                                    text = attr,
                                    style = MaterialTheme.typography.labelSmall,
                                    color = scheme.onSurfaceVariant,
                                )
                            }
                        }
                        if (cachedOpt?.cached == true) {
                            Surface(
                                shape = CircleShape,
                                color = scheme.secondaryContainer,
                            ) {
                                Text(
                                    text = if (cachedOpt.synced) strings.lyricsSourceSyncedTag else strings.lyricsSourceCached,
                                    style = MaterialTheme.typography.labelSmall,
                                    color = scheme.onSecondaryContainer,
                                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
                                )
                            }
                        }
                        if (selectedProvider == prov) {
                            Icon(Icons.Rounded.Check, contentDescription = null, tint = scheme.primary, modifier = Modifier.size(18.dp))
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun InterludeDotsPill() {
    val scheme = MaterialTheme.colorScheme
    val inf = rememberInfiniteTransition(label = "interlude")
    val t = inf.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(1200, easing = LinearEasing), AnimRepeatMode.Restart),
        label = "dots_t",
    )
    Surface(
        shape = CircleShape,
        color = scheme.primary.copy(alpha = 0.14f),
        modifier = Modifier.padding(start = 12.dp, top = 2.dp, bottom = 4.dp),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            repeat(3) { i ->
                val phase = ((t.value - i * 0.18f + 1f) % 1f)
                val bump = if (phase < 0.5f) (phase * 2f) else (1f - (phase - 0.5f) * 2f)
                Box(
                    modifier = Modifier
                        .size(7.dp)
                        .graphicsLayer {
                            val s = 0.78f + bump * 0.42f
                            scaleX = s
                            scaleY = s
                            alpha = 0.35f + bump * 0.65f
                        }
                        .clip(CircleShape)
                        .background(scheme.primary),
                )
            }
        }
    }
}

@Composable
private fun QueueTabBody(
    playback: PlaybackUiState,
    strings: AppStrings,
    vm: FlopyViewModel,
) {
    val isPlaying = playback.status == PlaybackStatus.PLAYING
    val scheme = MaterialTheme.colorScheme
    Column(modifier = Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                val src = playback.queueSource
                if (!src.isNullOrBlank()) {
                    Text(
                        text = "${strings.queueSourceLabel}: $src",
                        style = MaterialTheme.typography.labelLarge,
                        color = scheme.primary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                playback.currentTrack?.let { cur ->
                    TextButton(onClick = { vm.playbackController.startRadio(cur) }) {
                        Text(strings.startRadio)
                    }
                }
                TextButton(onClick = { vm.playbackController.clearInactiveQueue() }) {
                    Text(strings.clearQueue)
                }
            }
        }
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = 32.dp),
        ) {
            itemsIndexed(playback.queue, key = { i, t -> "q_${t.id}_$i" }) { idx, qTrack ->
                val isCurrent = idx == playback.currentIndex
                val thumb = remember(qTrack.thumbnailUrl) { upgradeThumbUrl(qTrack.thumbnailUrl, maxSize = 200) }
                var swipeX by remember(idx, qTrack.id) { mutableFloatStateOf(0f) }
                val animSwipeX by animateFloatAsState(
                    targetValue = swipeX,
                    animationSpec = spring(dampingRatio = 0.78f, stiffness = 460f),
                    label = "q_swipe",
                )
                ListItem(
                    leadingContent = {
                        Box(
                            modifier = Modifier
                                .size(44.dp)
                                .clip(RoundedCornerShape(10.dp))
                                .background(scheme.surfaceContainerHigh),
                            contentAlignment = Alignment.Center,
                        ) {
                            if (thumb != null) {
                                AsyncImage(
                                    model = thumb,
                                    contentDescription = qTrack.title,
                                    contentScale = ContentScale.Crop,
                                    modifier = Modifier.fillMaxSize(),
                                )
                            } else {
                                Icon(Icons.Rounded.MusicNote, null)
                            }
                            if (isCurrent) {
                                Box(
                                    modifier = Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.5f)),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    if (isPlaying) {
                                        EqualizerBars(color = scheme.primary)
                                    } else {
                                        Icon(Icons.Rounded.Pause, null, tint = scheme.primary)
                                    }
                                }
                            }
                        }
                    },
                    headlineContent = {
                        Text(
                            qTrack.title,
                            fontWeight = if (isCurrent) FontWeight.Bold else FontWeight.Medium,
                            color = if (isCurrent) scheme.primary else scheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    },
                    supportingContent = {
                        Text(qTrack.artistDisplay(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    },
                    trailingContent = {
                        Row {
                            IconButton(
                                enabled = idx > 0,
                                onClick = { vm.playbackController.moveQueueItem(idx, idx - 1) },
                                modifier = Modifier.size(36.dp),
                            ) { Icon(Icons.Rounded.KeyboardArrowUp, null) }
                            IconButton(
                                enabled = idx < playback.queue.lastIndex,
                                onClick = { vm.playbackController.moveQueueItem(idx, idx + 1) },
                                modifier = Modifier.size(36.dp),
                            ) { Icon(Icons.Rounded.KeyboardArrowDown, null) }
                            IconButton(
                                onClick = { vm.playbackController.removeFromQueue(idx) },
                                modifier = Modifier.size(36.dp),
                            ) {
                                Icon(Icons.Rounded.Close, null)
                            }
                        }
                    },
                    colors = ListItemDefaults.colors(
                        containerColor = if (isCurrent) scheme.primaryContainer.copy(alpha = 0.35f) else Color.Transparent,
                    ),
                    modifier = Modifier
                        .animateItem()
                        .graphicsLayer {
                            translationX = animSwipeX
                            alpha = (1f - (abs(animSwipeX) / 420f)).coerceIn(0.3f, 1f)
                        }
                        .then(
                            if (!isCurrent) {
                                Modifier.pointerInput(idx, qTrack.id) {
                                    detectHorizontalDragGestures(
                                        onHorizontalDrag = { change, dragAmount ->
                                            change.consume()
                                            swipeX += dragAmount
                                        },
                                        onDragEnd = {
                                            if (abs(swipeX) > 150f) {
                                                vm.playbackController.removeFromQueue(idx)
                                            }
                                            swipeX = 0f
                                        },
                                        onDragCancel = { swipeX = 0f },
                                    )
                                }
                            } else Modifier,
                        )
                        .clip(RoundedCornerShape(14.dp))
                        .clickable { vm.playbackController.playQueueItem(idx) },
                )
            }
        }
    }
}

@kotlin.OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SleepTimerBottomSheet(
    playback: PlaybackUiState,
    strings: AppStrings,
    onDismiss: () -> Unit,
    onSetSleepTimer: (Int?, Boolean) -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp)
                .padding(bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(strings.sleepTimer, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
            Spacer(Modifier.height(4.dp))
            listOf(10, 15, 30, 45, 60).forEach { mins ->
                ListItem(
                    headlineContent = { Text("$mins ${strings.sleepMinutesUnit}") },
                    leadingContent = { Icon(Icons.Rounded.Timer, null) },
                    modifier = Modifier.clip(RoundedCornerShape(14.dp)).clickable { onSetSleepTimer(mins, false) },
                )
            }
            ListItem(
                headlineContent = { Text(strings.sleepAfterTrack) },
                leadingContent = { Icon(Icons.Rounded.MusicNote, null) },
                trailingContent = {
                    if (playback.sleepAfterTrack) Icon(Icons.Rounded.Check, null, tint = MaterialTheme.colorScheme.primary)
                },
                modifier = Modifier.clip(RoundedCornerShape(14.dp)).clickable { onSetSleepTimer(null, true) },
            )
            if (playback.sleepAfterTrack || playback.sleepTimerEndEpochMs != null) {
                TextButton(
                    onClick = { onSetSleepTimer(null, false) },
                    modifier = Modifier.align(Alignment.End),
                ) {
                    Text(strings.sleepOff)
                }
            }
        }
    }
}

@kotlin.OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EqualizerBottomSheet(
    eq: EqSettings,
    customPresets: List<CustomEqPreset>,
    strings: AppStrings,
    onDismiss: () -> Unit,
    onUpdateEq: (EqSettings) -> Unit,
    onSaveCustomPreset: (String) -> Unit,
    onDeleteCustomPreset: (String) -> Unit,
) {
    val bandLabels = listOf("60Hz", "230Hz", "910Hz", "3.6kHz", "14kHz")
    val presets = listOf(
        "FLAT" to ("Flat" to listOf(0f, 0f, 0f, 0f, 0f)),
        "BASS" to ("Bass+" to listOf(5.5f, 3.5f, 0f, -0.5f, -1f)),
        "VOCAL" to ("Vocal" to listOf(-1.5f, 1f, 3.5f, 3f, 1f)),
        "ROCK" to ("Rock" to listOf(4f, 1.5f, -1f, 2.5f, 3.5f)),
        "CLUB" to ("Club" to listOf(4.5f, 2.5f, 0f, 2f, 4f)),
        "ACOUSTIC" to ("Acoustic" to listOf(2f, 1f, 1.5f, 2.5f, 2f)),
    )
    var newPresetName by remember { mutableStateOf("") }
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp)
                .padding(bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(strings.equalizer, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                Switch(
                    checked = eq.enabled,
                    onCheckedChange = { onUpdateEq(eq.copy(enabled = it)) },
                )
            }
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                presets.forEach { (id, info) ->
                    val (label, gains) = info
                    FilterChip(
                        selected = eq.preset.equals(id, ignoreCase = true),
                        onClick = { onUpdateEq(eq.copy(enabled = true, preset = id, bandsDb = gains)) },
                        label = { Text(label, maxLines = 1) },
                    )
                }
                customPresets.forEach { cp ->
                    val selected = eq.preset == cp.id
                    InputChip(
                        selected = selected,
                        onClick = {
                            onUpdateEq(
                                eq.copy(
                                    enabled = true,
                                    preset = cp.id,
                                    bandsDb = cp.bandsDb,
                                    bassBoost = cp.bassBoost,
                                    reverbAmount = cp.reverbAmount,
                                    spatialWidth = cp.spatialWidth,
                                    speed = cp.speed,
                                ),
                            )
                        },
                        label = { Text(cp.name, maxLines = 1) },
                        trailingIcon = {
                            Icon(
                                Icons.Rounded.Close,
                                contentDescription = null,
                                modifier = Modifier
                                    .size(16.dp)
                                    .clickable { onDeleteCustomPreset(cp.id) },
                            )
                        },
                    )
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                OutlinedTextField(
                    value = newPresetName,
                    onValueChange = { newPresetName = it },
                    placeholder = { Text(strings.eqPresetName) },
                    singleLine = true,
                    modifier = Modifier.weight(1f),
                )
                FilledTonalButton(
                    enabled = newPresetName.isNotBlank(),
                    onClick = {
                        onSaveCustomPreset(newPresetName)
                        newPresetName = ""
                    },
                ) {
                    Text(strings.eqSavePreset, maxLines = 1)
                }
            }
            bandLabels.forEachIndexed { idx, lbl ->
                val cur = eq.bandsDb.getOrElse(idx) { 0f }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(lbl, modifier = Modifier.width(56.dp), style = MaterialTheme.typography.labelMedium)
                    Slider(
                        value = cur,
                        onValueChange = { v ->
                            val next = List(5) { i -> if (i == idx) v else eq.bandsDb.getOrElse(i) { 0f } }
                            onUpdateEq(eq.copy(enabled = true, preset = "CUSTOM", bandsDb = next))
                        },
                        valueRange = -12f..12f,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        text = if (cur >= 0f) "+${"%.1f".format(cur)}" else "%.1f".format(cur),
                        modifier = Modifier.width(42.dp),
                        style = MaterialTheme.typography.labelSmall,
                    )
                }
            }
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(strings.eqBassBoost, modifier = Modifier.weight(1f), style = MaterialTheme.typography.labelLarge)
                Text("${(eq.bassBoost * 100).toInt()}%", style = MaterialTheme.typography.labelMedium)
            }
            Slider(
                value = eq.bassBoost,
                onValueChange = { onUpdateEq(eq.copy(enabled = true, preset = "CUSTOM", bassBoost = it)) },
                valueRange = 0f..1f,
            )
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(strings.eqSpatial, modifier = Modifier.weight(1f), style = MaterialTheme.typography.labelLarge)
                Text("${(eq.spatialWidth * 100).toInt()}%", style = MaterialTheme.typography.labelMedium)
            }
            Slider(
                value = eq.spatialWidth,
                onValueChange = { onUpdateEq(eq.copy(enabled = true, preset = "CUSTOM", spatialWidth = it)) },
                valueRange = 0f..1f,
            )
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(strings.eqReverb, modifier = Modifier.weight(1f), style = MaterialTheme.typography.labelLarge)
                Text("${(eq.reverbAmount * 100).toInt()}%", style = MaterialTheme.typography.labelMedium)
            }
            Slider(
                value = eq.reverbAmount,
                onValueChange = { onUpdateEq(eq.copy(enabled = true, preset = "CUSTOM", reverbAmount = it)) },
                valueRange = 0f..1f,
            )
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(strings.eqSpeed, modifier = Modifier.weight(1f), style = MaterialTheme.typography.labelLarge)
                Text("${"%.2f".format(eq.speed)}x", style = MaterialTheme.typography.labelMedium)
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                listOf(0.75f, 1.0f, 1.25f, 1.5f).forEach { sp ->
                    FilterChip(
                        selected = abs(eq.speed - sp) < 0.02f,
                        onClick = { onUpdateEq(eq.copy(speed = sp)) },
                        label = { Text("${sp}x") },
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }
    }
}
