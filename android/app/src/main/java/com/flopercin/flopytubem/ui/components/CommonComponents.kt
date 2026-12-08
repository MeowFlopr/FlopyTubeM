@file:OptIn(ExperimentalMaterial3Api::class, ExperimentalSharedTransitionApi::class)

package com.flopercin.flopytubem.ui.components

import android.os.SystemClock
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.AnimatedVisibilityScope
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.SharedTransitionScope
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.rounded.PlaylistAdd
import androidx.compose.material.icons.automirrored.rounded.PlaylistPlay
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import com.flopercin.flopytubem.core.*
import com.flopercin.flopytubem.ui.theme.FlopyThemeExtras
import dev.chrisbanes.haze.HazeInput
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.glass.GlassStyle
import dev.chrisbanes.haze.glass.hazeGlass
import dev.chrisbanes.haze.glass.material3.material3
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.StateFlow
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.random.Random

@Composable
fun rememberSmoothPositionMs(
    progressState: State<PlaybackProgress>,
    isPlaying: Boolean,
    fallbackDurationMs: Long = 0L,
): State<Long> {
    val smooth = remember { mutableLongStateOf(progressState.value.positionMs) }
    LaunchedEffect(isPlaying, progressState.value.anchorWallMs, progressState.value.positionMs, fallbackDurationMs) {
        val snap = progressState.value
        val snapDur = (snap.durationMs.takeIf { it > 0L } ?: fallbackDurationMs).let { if (it > 0L) it else Long.MAX_VALUE }
        smooth.longValue = snap.positionMs.coerceIn(0L, snapDur)
        if (isPlaying && snap.anchorWallMs > 0L) {
            while (true) {
                withFrameMillis {
                    val cur = progressState.value
                    val elapsed = (SystemClock.elapsedRealtime() - cur.anchorWallMs).coerceAtLeast(0L)
                    val curDur = (cur.durationMs.takeIf { it > 0L } ?: fallbackDurationMs).let { if (it > 0L) it else Long.MAX_VALUE }
                    smooth.longValue = (cur.positionMs + elapsed).coerceIn(0L, curDur)
                }
            }
        }
    }
    return smooth
}

fun Modifier.bouncePress(
    pressedScale: Float = 0.965f,
    interactionSource: MutableInteractionSource? = null,
): Modifier = composed {
    val source = interactionSource ?: remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) pressedScale else 1f,
        animationSpec = spring(dampingRatio = 0.65f, stiffness = 550f),
        label = "bounce_press",
    )
    this.graphicsLayer {
        scaleX = scale
        scaleY = scale
    }
}

@Composable
fun FlopySurfaceCard(
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(20.dp),
    onClick: (() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val style = FlopyThemeExtras.style
    val scheme = MaterialTheme.colorScheme
    val interactionSource = remember { MutableInteractionSource() }

    val containerColor = when {
        style.isAmoled && style.isGlass -> Color(0xCC06060A)
        style.isAmoled -> Color(0xFF060608)
        style.isGlass -> lerp(scheme.surfaceContainer, scheme.primary, 0.11f)
            .copy(alpha = if (style.isDark) 0.46f else 0.68f)
        else -> scheme.surfaceContainer
    }

    val border = when {
        style.isGlass -> BorderStroke(
            width = 0.75.dp,
            brush = Brush.linearGradient(
                colors = listOf(
                    Color.White.copy(alpha = if (style.isDark) 0.22f else 0.72f),
                    Color.White.copy(alpha = 0.03f),
                    scheme.primary.copy(alpha = if (style.isDark) 0.16f else 0.22f),
                ),
            ),
        )
        style.isAmoled -> BorderStroke(0.75.dp, style.cardBorder)
        else -> null
    }

    val clickableMod = if (onClick != null) {
        Modifier
            .bouncePress(0.97f, interactionSource)
            .clip(shape)
            .clickable(
                interactionSource = interactionSource,
                indication = ripple(),
                onClick = onClick,
            )
    } else {
        Modifier
    }

    Surface(
        modifier = modifier.then(clickableMod),
        shape = shape,
        color = containerColor,
        border = border,
        shadowElevation = if (style.isGlass && style.isDark && !style.isAmoled) 4.dp else 0.dp,
        content = { Column(content = content) },
    )
}

@Composable
fun <T> FlopySegmentedPill(
    options: List<Pair<T, String>>,
    selected: T,
    onSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
    compact: Boolean = false,
) {
    val style = FlopyThemeExtras.style
    val scheme = MaterialTheme.colorScheme
    val density = LocalDensity.current
    val pillShape = CircleShape

    val selectedIndex = options.indexOfFirst { it.first == selected }.coerceAtLeast(0)
    val itemOffsets = remember(options.size) { mutableStateListOf(*Array(options.size) { 0f }) }
    val itemWidths = remember(options.size) { mutableStateListOf(*Array(options.size) { 0f }) }

    val targetX = itemOffsets.getOrElse(selectedIndex) { 0f }
    val targetW = itemWidths.getOrElse(selectedIndex) { 0f }

    val indicatorX by animateFloatAsState(
        targetValue = targetX,
        animationSpec = spring(dampingRatio = 0.74f, stiffness = 400f),
        label = "seg_pill_x",
    )
    val indicatorW by animateFloatAsState(
        targetValue = targetW,
        animationSpec = spring(dampingRatio = 0.76f, stiffness = 380f),
        label = "seg_pill_w",
    )
    val isSliding = kotlin.math.abs(indicatorX - targetX) > 3f
    val indicatorScale by animateFloatAsState(
        targetValue = if (isSliding) 1.04f else 1f,
        animationSpec = spring(dampingRatio = 0.65f, stiffness = 420f),
        label = "seg_pill_scale",
    )

    val trackBg = when {
        style.isAmoled -> Color(0xFF0E0E14)
        style.isGlass -> Color.White.copy(alpha = if (style.isDark) 0.08f else 0.45f)
        else -> scheme.surfaceContainerHighest
    }
    val trackBorder = if (style.isGlass) {
        BorderStroke(
            width = 0.75.dp,
            color = Color.White.copy(alpha = if (style.isDark) 0.14f else 0.65f),
        )
    } else null

    Surface(
        modifier = modifier
            .fillMaxWidth()
            .height(if (compact) 38.dp else 44.dp),
        shape = pillShape,
        color = trackBg,
        border = trackBorder,
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(4.dp),
        ) {
            if (indicatorW > 1f) {
                val activeBg = if (style.isGlass) {
                    lerp(scheme.primaryContainer, Color.White, if (style.isDark) 0.14f else 0.35f)
                        .copy(alpha = if (style.isDark) 0.56f else 0.82f)
                } else {
                    scheme.primaryContainer
                }
                val activeBorder = if (style.isGlass) {
                    Brush.linearGradient(
                        listOf(
                            Color.White.copy(alpha = if (style.isDark) 0.42f else 0.9f),
                            Color.White.copy(alpha = 0.06f),
                            scheme.primary.copy(alpha = 0.28f),
                        ),
                    )
                } else {
                    Brush.linearGradient(listOf(Color.Transparent, Color.Transparent))
                }
                Box(
                    modifier = Modifier
                        .offset { IntOffset(indicatorX.roundToInt(), 0) }
                        .width(with(density) { indicatorW.toDp() })
                        .fillMaxHeight()
                        .graphicsLayer {
                            scaleX = indicatorScale
                            scaleY = indicatorScale
                        }
                        .clip(pillShape)
                        .background(activeBg)
                        .border(0.75.dp, activeBorder, pillShape),
                )
            }

            Row(
                modifier = Modifier.fillMaxSize(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                options.forEachIndexed { idx, (value, label) ->
                    val isSelected = value == selected
                    val txtColor by animateColorAsState(
                        targetValue = if (isSelected) {
                            if (style.isGlass && style.isDark) Color.White else scheme.onPrimaryContainer
                        } else {
                            scheme.onSurfaceVariant
                        },
                        animationSpec = tween(180),
                        label = "seg_txt_$idx",
                    )
                    val interaction = remember { MutableInteractionSource() }
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .onGloballyPositioned { coords ->
                                itemOffsets[idx] = coords.positionInParent().x
                                itemWidths[idx] = coords.size.width.toFloat()
                            }
                            .bouncePress(0.95f, interaction)
                            .clip(pillShape)
                            .clickable(
                                interactionSource = interaction,
                                indication = null,
                                onClick = { onSelect(value) },
                            )
                            .padding(horizontal = 4.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = label,
                            color = txtColor,
                            fontSize = if (options.size >= 4) 11.sp else 12.sp,
                            fontWeight = if (isSelected) FontWeight.Bold else FontWeight.SemiBold,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun FlopyPillChip(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val style = FlopyThemeExtras.style
    val scheme = MaterialTheme.colorScheme
    val interaction = remember { MutableInteractionSource() }
    val bg by animateColorAsState(
        targetValue = when {
            selected && style.isGlass -> lerp(scheme.primaryContainer, Color.White, if (style.isDark) 0.12f else 0.3f)
                .copy(alpha = if (style.isDark) 0.56f else 0.8f)
            selected -> scheme.primaryContainer
            style.isGlass -> Color.White.copy(alpha = if (style.isDark) 0.08f else 0.48f)
            else -> scheme.surfaceContainerHigh
        },
        animationSpec = tween(180),
        label = "chip_bg",
    )
    val fg by animateColorAsState(
        targetValue = if (selected) {
            if (style.isGlass && style.isDark) Color.White else scheme.onPrimaryContainer
        } else {
            scheme.onSurfaceVariant
        },
        animationSpec = tween(180),
        label = "chip_fg",
    )
    val border = if (style.isGlass) {
        BorderStroke(
            width = 0.75.dp,
            color = Color.White.copy(alpha = if (selected) 0.34f else if (style.isDark) 0.12f else 0.55f),
        )
    } else null

    Surface(
        modifier = modifier
            .bouncePress(0.95f, interaction)
            .clip(CircleShape)
            .clickable(interactionSource = interaction, indication = ripple(), onClick = onClick),
        shape = CircleShape,
        color = bg,
        border = border,
    ) {
        Text(
            text = label,
            color = fg,
            style = MaterialTheme.typography.labelLarge,
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
            maxLines = 1,
            softWrap = false,
            modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
        )
    }
}

@Composable
fun WinterSnowOverlay(enabled: Boolean, modifier: Modifier = Modifier) {
    if (!enabled) return
    val flakes = remember {
        List(24) {
            Triple(Random.nextFloat(), Random.nextFloat(), 0.35f + Random.nextFloat() * 0.85f)
        }
    }
    val style = FlopyThemeExtras.style
    val tickState = remember { mutableFloatStateOf(0f) }

    // 30fps gentle snow avoids pinning 120Hz OLED displays at max refresh rate.
    LaunchedEffect(Unit) {
        var last = SystemClock.elapsedRealtime()
        while (true) {
            delay(33L)
            val now = SystemClock.elapsedRealtime()
            val dt = (now - last).coerceIn(0L, 100L)
            last = now
            tickState.floatValue = (tickState.floatValue + dt / 15_000f) % 1f
        }
    }

    Box(modifier = modifier.fillMaxSize()) {
        val frostColor = if (style.isDark) Color(0xFFBAE6FD) else Color(0xFF78ACEB)
        Spacer(
            modifier = Modifier
                .fillMaxSize()
                .drawWithCache {
                    val b1 = Brush.radialGradient(
                        colors = listOf(frostColor.copy(alpha = 0.10f), Color.Transparent),
                        center = Offset(0f, 0f),
                        radius = size.minDimension * 0.55f,
                    )
                    val b2 = Brush.radialGradient(
                        colors = listOf(frostColor.copy(alpha = 0.08f), Color.Transparent),
                        center = Offset(size.width, 0f),
                        radius = size.minDimension * 0.5f,
                    )
                    onDrawBehind {
                        drawRect(brush = b1)
                        drawRect(brush = b2)
                    }
                },
        )
        Canvas(modifier = Modifier.fillMaxSize()) {
            val tick = tickState.floatValue
            val flakeColor = if (style.isDark) Color(0xFFE0F2FF) else Color(0xFF6BA6E8)
            flakes.forEachIndexed { i, (xNorm, yOffset, speed) ->
                val y = ((yOffset + tick * speed) % 1f) * size.height
                val x = (xNorm * size.width) + sin((tick * 6.283f * 2f) + i) * 18f
                drawCircle(
                    color = flakeColor.copy(alpha = 0.16f + (i % 4) * 0.06f),
                    radius = 2.2f + (i % 3) * 1.4f,
                    center = Offset(x, y),
                )
            }
        }
    }
}

@Composable
fun EqualizerBars(
    color: Color = MaterialTheme.colorScheme.primary,
    modifier: Modifier = Modifier,
) {
    val inf = rememberInfiniteTransition(label = "eq_bars")
    val phase = inf.animateFloat(
        initialValue = 0f,
        targetValue = (2f * PI).toFloat(),
        animationSpec = infiniteRepeatable(tween(950, easing = LinearEasing), RepeatMode.Restart),
        label = "eq_phase",
    )
    Canvas(modifier = modifier.size(width = 18.dp, height = 14.dp)) {
        val p = phase.value
        val barWidth = size.width / 5f
        val offsets = floatArrayOf(0f, 1.8f, 3.4f)
        for (i in 0..2) {
            val norm = 0.30f + 0.70f * ((sin(p + offsets[i]) + 1f) * 0.5f)
            val barH = size.height * norm
            val left = i * (barWidth * 1.8f)
            drawRoundRect(
                color = color,
                topLeft = Offset(left, size.height - barH),
                size = Size(barWidth, barH),
                cornerRadius = CornerRadius(barWidth / 2f, barWidth / 2f),
            )
        }
    }
}

@Composable
fun MediaItemCard(
    item: MediaItem,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val isArtist = item is MediaItem.Artist
    val title = when (item) {
        is MediaItem.Song -> item.track.title
        is MediaItem.Album -> item.title
        is MediaItem.Playlist -> item.title
        is MediaItem.Artist -> item.title
    }
    val subtitle = when (item) {
        is MediaItem.Song -> item.track.artistDisplay()
        is MediaItem.Album -> item.subtitle
        is MediaItem.Playlist -> item.subtitle
        is MediaItem.Artist -> item.subtitle
    }
    val thumb = remember(item) {
        upgradeThumbUrl(
            when (item) {
                is MediaItem.Song -> item.track.thumbnailUrl
                is MediaItem.Album -> item.thumbnailUrl
                is MediaItem.Playlist -> item.thumbnailUrl
                is MediaItem.Artist -> item.thumbnailUrl
            },
            maxSize = 480,
        )
    }

    FlopySurfaceCard(
        modifier = modifier.width(156.dp),
        shape = RoundedCornerShape(20.dp),
        onClick = onClick,
    ) {
        Column(modifier = Modifier.padding(10.dp)) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .aspectRatio(1f)
                    .clip(if (isArtist) CircleShape else RoundedCornerShape(14.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh),
                contentAlignment = Alignment.Center,
            ) {
                if (thumb != null) {
                    AsyncImage(
                        model = thumb,
                        contentDescription = title,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    Icon(
                        imageVector = if (isArtist) Icons.Rounded.Person else Icons.Rounded.MusicNote,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.size(36.dp),
                    )
                }
                if (!isArtist) {
                    Box(
                        modifier = Modifier
                            .align(Alignment.BottomEnd)
                            .padding(6.dp)
                            .size(30.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(Color.Black.copy(alpha = 0.56f)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.PlayArrow,
                            contentDescription = null,
                            tint = Color.White,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }
            Spacer(Modifier.height(8.dp))
            Text(
                text = title,
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = if (isArtist) TextAlign.Center else TextAlign.Start,
                modifier = Modifier.fillMaxWidth(),
            )
            if (subtitle.isNotBlank()) {
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textAlign = if (isArtist) TextAlign.Center else TextAlign.Start,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
}

@Composable
fun MediaListRow(
    item: MediaItem,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val isArtist = item is MediaItem.Artist
    val title = when (item) {
        is MediaItem.Song -> item.track.title
        is MediaItem.Album -> item.title
        is MediaItem.Playlist -> item.title
        is MediaItem.Artist -> item.title
    }
    val subtitle = when (item) {
        is MediaItem.Song -> item.track.artistDisplay()
        is MediaItem.Album -> item.subtitle
        is MediaItem.Playlist -> item.subtitle
        is MediaItem.Artist -> item.subtitle
    }
    val thumb = remember(item) {
        upgradeThumbUrl(
            when (item) {
                is MediaItem.Song -> item.track.thumbnailUrl
                is MediaItem.Album -> item.thumbnailUrl
                is MediaItem.Playlist -> item.thumbnailUrl
                is MediaItem.Artist -> item.thumbnailUrl
            },
            maxSize = 240,
        )
    }

    val interaction = remember { MutableInteractionSource() }
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp, vertical = 3.dp)
            .bouncePress(0.98f, interaction)
            .clip(RoundedCornerShape(16.dp))
            .clickable(interactionSource = interaction, indication = ripple(), onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(54.dp)
                .clip(if (isArtist) CircleShape else RoundedCornerShape(14.dp))
                .background(MaterialTheme.colorScheme.surfaceContainerHigh),
            contentAlignment = Alignment.Center,
        ) {
            if (thumb != null) {
                AsyncImage(
                    model = thumb,
                    contentDescription = title,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            } else {
                Icon(
                    imageVector = if (isArtist) Icons.Rounded.Person else Icons.Rounded.Album,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = title,
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (subtitle.isNotBlank()) {
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Icon(
            imageVector = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
fun TrackRowItem(
    track: Track,
    isActive: Boolean,
    isPlaying: Boolean,
    isLiked: Boolean,
    isDownloaded: Boolean,
    isDownloading: Boolean,
    strings: AppStrings,
    onPlay: () -> Unit,
    onPlayNext: () -> Unit,
    onAddToQueue: () -> Unit,
    onToggleLike: () -> Unit,
    onDownload: () -> Unit,
    onDeleteDownload: () -> Unit,
    onAddToPlaylist: () -> Unit,
    onOpenArtist: () -> Unit,
    extraMenuAction: Pair<String, () -> Unit>? = null,
    onStartRadio: (() -> Unit)? = null,
) {
    var sheetOpen by remember { mutableStateOf(false) }
    val thumb = remember(track.thumbnailUrl) { upgradeThumbUrl(track.thumbnailUrl, maxSize = 240) }
    val rowInteraction = remember { MutableInteractionSource() }

    val likeScale by animateFloatAsState(
        targetValue = if (isLiked) 1.15f else 1f,
        animationSpec = spring(dampingRatio = 0.45f, stiffness = 500f),
        label = "like_pop",
    )

    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp, vertical = 2.dp)
            .bouncePress(0.985f, rowInteraction)
            .clip(RoundedCornerShape(16.dp))
            .clickable(
                interactionSource = rowInteraction,
                indication = ripple(),
                onClick = onPlay,
            ),
        color = if (isActive) {
            MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.52f)
        } else {
            Color.Transparent
        },
        shape = RoundedCornerShape(16.dp),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(50.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh),
                contentAlignment = Alignment.Center,
            ) {
                if (thumb != null) {
                    AsyncImage(
                        model = thumb,
                        contentDescription = track.title,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    Icon(Icons.Rounded.MusicNote, contentDescription = null)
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
                                imageVector = Icons.Rounded.Pause,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                            )
                        }
                    }
                }
            }

            Spacer(Modifier.width(12.dp))

            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = track.title,
                    style = MaterialTheme.typography.bodyLarge,
                    fontWeight = if (isActive) FontWeight.Bold else FontWeight.SemiBold,
                    color = if (isActive) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (track.isExplicit) {
                        Surface(
                            color = MaterialTheme.colorScheme.surfaceContainerHighest,
                            shape = RoundedCornerShape(4.dp),
                            modifier = Modifier.padding(end = 6.dp),
                        ) {
                            Text(
                                "E",
                                style = MaterialTheme.typography.labelSmall,
                                modifier = Modifier.padding(horizontal = 4.dp, vertical = 1.dp),
                            )
                        }
                    }
                    Text(
                        text = buildString {
                            append(track.artistDisplay())
                            track.album?.name?.takeIf { it.isNotBlank() }?.let { alb ->
                                append(" · ")
                                append(alb)
                            }
                            track.durationSeconds?.takeIf { it > 0 }?.let { sec ->
                                append(" · ")
                                append(formatMs(sec * 1000L))
                            }
                        },
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            if (isDownloaded) {
                Icon(
                    imageVector = Icons.Rounded.DownloadDone,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(18.dp).padding(end = 2.dp),
                )
            } else if (isDownloading) {
                CircularProgressIndicator(
                    modifier = Modifier.size(16.dp),
                    strokeWidth = 2.dp,
                )
            }

            IconButton(onClick = onToggleLike) {
                Icon(
                    imageVector = if (isLiked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                    contentDescription = if (isLiked) strings.unlike else strings.like,
                    tint = if (isLiked) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier
                        .size(20.dp)
                        .graphicsLayer {
                            scaleX = likeScale
                            scaleY = likeScale
                        },
                )
            }

            IconButton(onClick = { sheetOpen = true }) {
                Icon(
                    imageVector = Icons.Rounded.MoreVert,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }

    if (sheetOpen) {
        TrackOptionsBottomSheet(
            track = track,
            isLiked = isLiked,
            isDownloaded = isDownloaded,
            isDownloading = isDownloading,
            strings = strings,
            onDismiss = { sheetOpen = false },
            onPlayNext = onPlayNext,
            onAddToQueue = onAddToQueue,
            onToggleLike = onToggleLike,
            onDownload = onDownload,
            onDeleteDownload = onDeleteDownload,
            onAddToPlaylist = onAddToPlaylist,
            onOpenArtist = onOpenArtist,
            extraMenuAction = extraMenuAction,
            onStartRadio = onStartRadio,
        )
    }
}

@Composable
fun TrackOptionsBottomSheet(
    track: Track,
    isLiked: Boolean,
    isDownloaded: Boolean,
    isDownloading: Boolean,
    strings: AppStrings,
    onDismiss: () -> Unit,
    onPlayNext: () -> Unit,
    onAddToQueue: () -> Unit,
    onToggleLike: () -> Unit,
    onDownload: () -> Unit,
    onDeleteDownload: () -> Unit,
    onAddToPlaylist: () -> Unit,
    onOpenArtist: () -> Unit,
    extraMenuAction: Pair<String, () -> Unit>? = null,
    onStartRadio: (() -> Unit)? = null,
) {
    val style = FlopyThemeExtras.style
    val thumb = remember(track.thumbnailUrl) { upgradeThumbUrl(track.thumbnailUrl, maxSize = 240) }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        containerColor = if (style.isGlass && !style.isAmoled) {
            lerp(MaterialTheme.colorScheme.surfaceContainerHigh, MaterialTheme.colorScheme.primary, 0.08f)
                .copy(alpha = if (style.isDark) 0.92f else 0.96f)
        } else {
            MaterialTheme.colorScheme.surfaceContainerHigh
        },
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(bottom = 16.dp),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier
                        .size(52.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(MaterialTheme.colorScheme.surfaceContainerHighest),
                    contentAlignment = Alignment.Center,
                ) {
                    if (thumb != null) {
                        AsyncImage(
                            model = thumb,
                            contentDescription = track.title,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else {
                        Icon(Icons.Rounded.MusicNote, null)
                    }
                }
                Spacer(Modifier.width(14.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = track.title,
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = track.artistDisplay(),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            HorizontalDivider(modifier = Modifier.padding(vertical = 6.dp))

            if (onStartRadio != null) {
                SheetActionRow(
                    icon = Icons.Rounded.AutoAwesome,
                    label = strings.startRadio,
                    tint = MaterialTheme.colorScheme.primary,
                    onClick = { onDismiss(); onStartRadio() },
                )
            }
            SheetActionRow(
                icon = Icons.AutoMirrored.Rounded.PlaylistPlay,
                label = strings.playNext,
                onClick = { onDismiss(); onPlayNext() },
            )
            SheetActionRow(
                icon = Icons.Rounded.AddToQueue,
                label = strings.addToQueue,
                onClick = { onDismiss(); onAddToQueue() },
            )
            SheetActionRow(
                icon = Icons.AutoMirrored.Rounded.PlaylistAdd,
                label = strings.addToPlaylist,
                onClick = { onDismiss(); onAddToPlaylist() },
            )
            SheetActionRow(
                icon = if (isLiked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                label = if (isLiked) strings.unlike else strings.like,
                tint = if (isLiked) MaterialTheme.colorScheme.primary else null,
                onClick = { onDismiss(); onToggleLike() },
            )
            SheetActionRow(
                icon = if (isDownloaded) Icons.Rounded.DeleteOutline else Icons.Rounded.Download,
                label = when {
                    isDownloading -> strings.downloadingTrack
                    isDownloaded -> strings.deleteDownload
                    else -> strings.downloadTrack
                },
                enabled = !isDownloading,
                onClick = {
                    onDismiss()
                    if (isDownloaded) onDeleteDownload() else onDownload()
                },
            )
            SheetActionRow(
                icon = Icons.Rounded.Person,
                label = track.artists.firstOrNull()?.name?.takeIf { it.isNotBlank() } ?: strings.filterArtists,
                onClick = { onDismiss(); onOpenArtist() },
            )
            if (extraMenuAction != null) {
                SheetActionRow(
                    icon = Icons.Rounded.RemoveCircleOutline,
                    label = extraMenuAction.first,
                    tint = MaterialTheme.colorScheme.error,
                    onClick = { onDismiss(); extraMenuAction.second() },
                )
            }
        }
    }
}

@Composable
private fun SheetActionRow(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    label: String,
    tint: Color? = null,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    val contentColor = tint ?: MaterialTheme.colorScheme.onSurface
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = if (enabled) contentColor else contentColor.copy(alpha = 0.4f),
        )
        Spacer(Modifier.width(16.dp))
        Text(
            text = label,
            style = MaterialTheme.typography.bodyLarge,
            color = if (enabled) contentColor else contentColor.copy(alpha = 0.4f),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun FlopySeekSection(
    progressFlow: StateFlow<PlaybackProgress>,
    fallbackDurationMs: Long,
    isPlaying: Boolean,
    onSeek: (Long) -> Unit,
    timeColor: Color = MaterialTheme.colorScheme.onSurfaceVariant,
) {
    val progressState = progressFlow.collectAsState()
    var dragging by remember { mutableStateOf(false) }
    var dragPosMs by remember { mutableLongStateOf(0L) }

    val durMs = (progressState.value.durationMs.takeIf { it > 0L }
        ?: fallbackDurationMs.takeIf { it > 0L }
        ?: 1L).coerceAtLeast(1L)
    val displayPos = if (dragging) dragPosMs else progressState.value.positionMs

    Column(modifier = Modifier.fillMaxWidth()) {
        FlopySeekBar(
            progressState = progressState,
            durationMs = durMs,
            isPlaying = isPlaying,
            dragging = dragging,
            dragPosMs = dragPosMs,
            onSeekStart = { v ->
                dragging = true
                dragPosMs = v
            },
            onSeekDrag = { v ->
                dragPosMs = v
            },
            onSeekEnd = { v ->
                dragging = false
                onSeek(v)
            },
            onSeekCancel = {
                dragging = false
            },
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = formatMs(displayPos),
                style = MaterialTheme.typography.labelMedium,
                color = timeColor,
            )
            Text(
                text = formatMs(durMs),
                style = MaterialTheme.typography.labelMedium,
                color = timeColor,
            )
        }
    }
}

@Composable
fun FlopySeekBar(
    progressState: State<PlaybackProgress>,
    durationMs: Long,
    isPlaying: Boolean,
    dragging: Boolean,
    dragPosMs: Long,
    onSeekStart: (Long) -> Unit,
    onSeekDrag: (Long) -> Unit,
    onSeekEnd: (Long) -> Unit,
    onSeekCancel: () -> Unit = {},
    modifier: Modifier = Modifier,
) {
    val style = FlopyThemeExtras.style
    val scheme = MaterialTheme.colorScheme
    val safeDur = durationMs.coerceAtLeast(1L)
    var dragFrac by remember { mutableFloatStateOf(0f) }
    var barWidthPx by remember { mutableFloatStateOf(1f) }

    // 60/120fps smooth frame clock interpolation read ONLY inside Canvas draw lambda (0 recompositions)
    val smoothPosState = rememberSmoothPositionMs(
        progressState = progressState,
        isPlaying = isPlaying && !dragging,
        fallbackDurationMs = safeDur,
    )

    val showWave = isPlaying && !dragging && !style.isGlass
    val showSheen = isPlaying && style.isGlass

    val thumbHeight by animateDpAsState(
        targetValue = if (dragging) 24.dp else 18.dp,
        animationSpec = spring(dampingRatio = 0.65f, stiffness = 500f),
        label = "seek_thumb_h",
    )
    val trackHeight by animateDpAsState(
        targetValue = if (dragging) 8.dp else 5.5.dp,
        animationSpec = spring(dampingRatio = 0.7f, stiffness = 500f),
        label = "seek_track_h",
    )

    val wavePhase = if (showWave) {
        val inf = rememberInfiniteTransition(label = "seek_wave")
        inf.animateFloat(
            initialValue = 0f,
            targetValue = (2f * PI).toFloat(),
            animationSpec = infiniteRepeatable(tween(1050, easing = LinearEasing), RepeatMode.Restart),
            label = "wave_phase",
        )
    } else null

    val sheenOffset = if (showSheen) {
        val inf = rememberInfiniteTransition(label = "seek_sheen")
        inf.animateFloat(
            initialValue = 0f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(tween(2400, easing = LinearEasing), RepeatMode.Restart),
            label = "glass_sheen",
        )
    } else null

    val currentOnSeekStart by rememberUpdatedState(onSeekStart)
    val currentOnSeekDrag by rememberUpdatedState(onSeekDrag)
    val currentOnSeekEnd by rememberUpdatedState(onSeekEnd)
    val currentOnSeekCancel by rememberUpdatedState(onSeekCancel)
    val currentSafeDur by rememberUpdatedState(safeDur)

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(34.dp)
            .onSizeChanged { barWidthPx = it.width.toFloat().coerceAtLeast(1f) }
            .pointerInput(Unit) {
                detectTapGestures { offset ->
                    val frac = (offset.x / barWidthPx).coerceIn(0f, 1f)
                    val target = (frac * currentSafeDur).roundToInt().toLong()
                    currentOnSeekEnd(target)
                }
            }
            .pointerInput(Unit) {
                detectHorizontalDragGestures(
                    onDragStart = { offset ->
                        dragFrac = (offset.x / barWidthPx).coerceIn(0f, 1f)
                        currentOnSeekStart((dragFrac * currentSafeDur).toLong())
                    },
                    onHorizontalDrag = { change, _ ->
                        change.consume()
                        dragFrac = (change.position.x / barWidthPx).coerceIn(0f, 1f)
                        currentOnSeekDrag((dragFrac * currentSafeDur).toLong())
                    },
                    onDragEnd = {
                        val target = (dragFrac * currentSafeDur).toLong()
                        currentOnSeekEnd(target)
                    },
                    onDragCancel = {
                        currentOnSeekCancel()
                    },
                )
            },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(modifier = Modifier.fillMaxSize()) {
            val w = size.width
            val cy = size.height / 2f
            val effPosMs = if (dragging) {
                dragPosMs
            } else {
                smoothPosState.value.coerceIn(0L, safeDur)
            }
            val fraction = (effPosMs.toFloat() / safeDur.toFloat()).coerceIn(0f, 1f)
            val thumbX = (w * fraction).coerceIn(0f, w)
            val trH = trackHeight.toPx()
            val gap = if (style.isGlass) 0f else 6.dp.toPx()
            val activeEnd = (thumbX - gap).coerceAtLeast(0f)
            val inactiveStart = (thumbX + gap).coerceAtMost(w)

            if (inactiveStart < w) {
                val inactiveColor = if (style.isGlass) {
                    Color.White.copy(alpha = if (style.isDark) 0.16f else 0.35f)
                } else {
                    scheme.surfaceContainerHighest
                }
                drawLine(
                    color = inactiveColor,
                    start = Offset(inactiveStart, cy),
                    end = Offset(w, cy),
                    strokeWidth = trH,
                    cap = StrokeCap.Round,
                )
                if (!style.isGlass) {
                    drawCircle(
                        color = scheme.onSurfaceVariant.copy(alpha = 0.65f),
                        radius = 1.6.dp.toPx(),
                        center = Offset(w - 2.dp.toPx(), cy),
                    )
                }
            }

            if (activeEnd > 1f) {
                if (style.isGlass) {
                    val shift = (sheenOffset?.value ?: 0f) * w
                    drawLine(
                        brush = Brush.horizontalGradient(
                            colors = listOf(
                                scheme.primary.copy(alpha = 0.88f),
                                Color.White.copy(alpha = 0.9f),
                                scheme.tertiary.copy(alpha = 0.92f),
                                scheme.primary.copy(alpha = 0.88f),
                            ),
                            startX = shift - w,
                            endX = shift + w,
                        ),
                        start = Offset(0f, cy),
                        end = Offset(activeEnd, cy),
                        strokeWidth = trH,
                        cap = StrokeCap.Round,
                    )
                } else if (wavePhase != null && fraction > 0.01f) {
                    val waveLen = 20.dp.toPx()
                    val amp = 2.6.dp.toPx()
                    val phase = wavePhase.value
                    val path = Path()
                    val step = 4f
                    var x = 0f
                    while (x <= activeEnd) {
                        val y = cy + sin((x / waveLen) * (2f * PI.toFloat()) - phase) * amp
                        if (x == 0f) path.moveTo(x, y) else path.lineTo(x, y)
                        x += step
                    }
                    clipRect(left = 0f, top = 0f, right = activeEnd, bottom = size.height) {
                        drawPath(
                            path = path,
                            color = scheme.primary,
                            style = Stroke(width = 3.2.dp.toPx(), cap = StrokeCap.Round),
                        )
                    }
                } else {
                    drawLine(
                        color = scheme.primary,
                        start = Offset(0f, cy),
                        end = Offset(activeEnd, cy),
                        strokeWidth = trH,
                        cap = StrokeCap.Round,
                    )
                }
            }

            if (style.isGlass) {
                val r = if (dragging) 9.dp.toPx() else 6.5.dp.toPx()
                drawCircle(
                    color = scheme.primary.copy(alpha = 0.35f),
                    radius = r + 3.dp.toPx(),
                    center = Offset(thumbX, cy),
                )
                drawCircle(
                    color = Color.White,
                    radius = r,
                    center = Offset(thumbX, cy),
                )
            } else {
                val pillW = if (dragging) 3.5.dp.toPx() else 4.dp.toPx()
                val pillH = thumbHeight.toPx()
                drawRoundRect(
                    color = scheme.primary,
                    topLeft = Offset((thumbX - pillW / 2f).coerceIn(0f, w - pillW), cy - pillH / 2f),
                    size = Size(pillW, pillH),
                    cornerRadius = CornerRadius(pillW / 2f, pillW / 2f),
                )
            }
        }

        if (dragging) {
            Box(
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .offset {
                        IntOffset(
                            x = (barWidthPx * dragFrac - 34f).roundToInt().coerceIn(0, (barWidthPx - 68f).roundToInt().coerceAtLeast(0)),
                            y = -58,
                        )
                    }
                    .clip(CircleShape)
                    .background(scheme.inverseSurface)
                    .padding(horizontal = 10.dp, vertical = 3.dp),
            ) {
                Text(
                    text = formatMs(dragPosMs),
                    color = scheme.inverseOnSurface,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.Bold,
                )
            }
        }
    }
}

@Composable
fun <T> FlopyFloatingNavBar(
    items: List<Triple<T, String, ImageVector>>,
    selectedItem: T?,
    hazeState: HazeState?,
    onSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
) {
    val style = FlopyThemeExtras.style
    val scheme = MaterialTheme.colorScheme
    val density = LocalDensity.current
    val dockShape = RoundedCornerShape(34.dp)

    val selectedIndex = items.indexOfFirst { it.first == selectedItem }.coerceAtLeast(0)
    val tabOffsets = remember(items.size) { mutableStateListOf(*Array(items.size) { 0f }) }
    val tabWidths = remember(items.size) { mutableStateListOf(*Array(items.size) { 0f }) }

    val targetX = tabOffsets.getOrElse(selectedIndex) { 0f }
    val targetW = tabWidths.getOrElse(selectedIndex) { 0f }

    val indicatorX by animateFloatAsState(
        targetValue = targetX,
        animationSpec = spring(dampingRatio = 0.72f, stiffness = 380f),
        label = "nav_pill_x",
    )
    val indicatorW by animateFloatAsState(
        targetValue = targetW,
        animationSpec = spring(dampingRatio = 0.74f, stiffness = 360f),
        label = "nav_pill_w",
    )
    val isSliding = kotlin.math.abs(indicatorX - targetX) > 4f
    val pillScale by animateFloatAsState(
        targetValue = if (isSliding) 1.05f else 1f,
        animationSpec = spring(dampingRatio = 0.65f, stiffness = 420f),
        label = "nav_pill_scale",
    )

    val glassStyle = if (style.isGlass && hazeState != null) {
        GlassStyle.regular.material3(
            containerColor = if (style.isAmoled) {
                Color(0xB808080C)
            } else {
                scheme.surfaceContainer.copy(alpha = if (style.isDark) 0.62f else 0.74f)
            },
        )
    } else null

    val dockMod = Modifier
        .fillMaxWidth()
        .height(64.dp)
        .clip(dockShape)
        .then(
            if (glassStyle != null && hazeState != null) {
                Modifier.hazeGlass(
                    input = HazeInput.Sources(hazeState),
                    style = glassStyle,
                )
            } else {
                Modifier
                    .background(
                        color = if (style.isAmoled) Color(0xF008080C) else scheme.surfaceContainerHigh,
                        shape = dockShape,
                    )
                    .border(
                        width = 1.dp,
                        color = if (style.isAmoled) style.cardBorder else scheme.outlineVariant.copy(alpha = 0.28f),
                        shape = dockShape,
                    )
            },
        )

    Box(modifier = modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 6.dp)) {
        Surface(
            modifier = dockMod,
            shape = dockShape,
            color = Color.Transparent,
            shadowElevation = if (glassStyle != null || !style.isDark) 0.dp else 4.dp,
        ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = 6.dp, vertical = 6.dp)
                .pointerInput(items) {
                    detectHorizontalDragGestures { change, _ ->
                        change.consume()
                        val x = change.position.x
                        for (i in items.indices) {
                            val left = tabOffsets[i]
                            val right = left + tabWidths[i]
                            if (x in left..right) {
                                if (items[i].first != selectedItem) {
                                    onSelect(items[i].first)
                                }
                                break
                            }
                        }
                    }
                },
        ) {
            // Sliding liquid-glass / tonal capsule indicator
            if (indicatorW > 1f) {
                val pillColor = when {
                    style.isGlass -> lerp(scheme.primaryContainer, Color.White, if (style.isDark) 0.14f else 0.35f)
                        .copy(alpha = if (style.isDark) 0.42f else 0.58f)
                    else -> scheme.primaryContainer
                }
                val pillBorder = if (style.isGlass) {
                    Brush.linearGradient(
                        listOf(
                            Color.White.copy(alpha = if (style.isDark) 0.44f else 0.90f),
                            Color.White.copy(alpha = 0.08f),
                            scheme.primary.copy(alpha = 0.35f),
                        ),
                    )
                } else {
                    Brush.linearGradient(listOf(Color.Transparent, Color.Transparent))
                }
                Box(
                    modifier = Modifier
                        .offset { IntOffset(indicatorX.roundToInt(), 0) }
                        .width(with(density) { indicatorW.toDp() })
                        .fillMaxHeight()
                        .graphicsLayer {
                            scaleX = pillScale
                            scaleY = pillScale
                        }
                        .clip(CircleShape)
                        .background(pillColor)
                        .border(1.dp, pillBorder, CircleShape),
                )
            }

            Row(
                modifier = Modifier.fillMaxSize(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                items.forEachIndexed { idx, (item, label, icon) ->
                    val isSelected = item == selectedItem
                    val tabWeight by animateFloatAsState(
                        targetValue = if (isSelected) 2.25f else 1f,
                        animationSpec = spring(dampingRatio = 0.75f, stiffness = 360f),
                        label = "tab_w_$idx",
                    )
                    val iconTint by animateColorAsState(
                        targetValue = if (isSelected) {
                            if (style.isGlass && style.isDark) Color.White else scheme.onPrimaryContainer
                        } else {
                            scheme.onSurfaceVariant
                        },
                        animationSpec = tween(180),
                        label = "tab_tint_$idx",
                    )
                    val iconScale by animateFloatAsState(
                        targetValue = if (isSelected) 1.06f else 0.96f,
                        animationSpec = spring(dampingRatio = 0.65f, stiffness = 420f),
                        label = "tab_iscale_$idx",
                    )
                    val interaction = remember { MutableInteractionSource() }

                    Row(
                        modifier = Modifier
                            .weight(tabWeight)
                            .fillMaxHeight()
                            .onGloballyPositioned { coords ->
                                tabOffsets[idx] = coords.positionInParent().x
                                tabWidths[idx] = coords.size.width.toFloat()
                            }
                            .clip(CircleShape)
                            .clickable(
                                interactionSource = interaction,
                                indication = null,
                                onClick = { onSelect(item) },
                            )
                            .padding(horizontal = 8.dp),
                        horizontalArrangement = Arrangement.Center,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(
                            imageVector = icon,
                            contentDescription = label,
                            tint = iconTint,
                            modifier = Modifier
                                .size(22.dp)
                                .graphicsLayer {
                                    scaleX = iconScale
                                    scaleY = iconScale
                                },
                        )
                        AnimatedVisibility(
                            visible = isSelected,
                            enter = fadeIn(tween(180)) + expandHorizontally(spring(dampingRatio = 0.8f, stiffness = 400f)),
                            exit = fadeOut(tween(110)) + shrinkHorizontally(tween(150)),
                        ) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Spacer(Modifier.width(6.dp))
                                Text(
                                    text = label,
                                    color = iconTint,
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.Bold,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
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
fun MiniPlayerBar(
    playback: PlaybackUiState,
    progressFlow: StateFlow<PlaybackProgress>,
    strings: AppStrings,
    hazeState: HazeState? = null,
    sharedTransitionScope: SharedTransitionScope? = null,
    animatedVisibilityScope: AnimatedVisibilityScope? = null,
    onTogglePlayPause: () -> Unit,
    onNext: () -> Unit,
    onPrevious: () -> Unit,
    onOpenNowPlaying: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val track = playback.currentTrack ?: return
    val style = FlopyThemeExtras.style
    val scheme = MaterialTheme.colorScheme
    val isPlaying = playback.status == PlaybackStatus.PLAYING
    val isBusy = playback.status == PlaybackStatus.RESOLVING || playback.status == PlaybackStatus.BUFFERING

    // Read only inside Canvas draw scope so MiniPlayerBar never recomposes or re-layouts on ticks.
    val progressState = progressFlow.collectAsState()
    val fallbackDurMs = playback.durationMs.takeIf { it > 0L }
        ?: (track.durationSeconds?.times(1000L) ?: 0L)

    val thumb = remember(track.thumbnailUrl) { upgradeThumbUrl(track.thumbnailUrl, maxSize = 240) }
    val smoothPosState = rememberSmoothPositionMs(
        progressState = progressState,
        isPlaying = isPlaying,
        fallbackDurationMs = fallbackDurMs,
    )
    var swipeOffsetX by remember { mutableFloatStateOf(0f) }
    var swipeOffsetY by remember { mutableFloatStateOf(0f) }
    val animatedOffsetX by animateFloatAsState(
        targetValue = swipeOffsetX,
        animationSpec = spring(dampingRatio = 0.72f, stiffness = 480f),
        label = "mini_swipe",
    )
    val animatedOffsetY by animateFloatAsState(
        targetValue = swipeOffsetY,
        animationSpec = spring(dampingRatio = 0.75f, stiffness = 480f),
        label = "mini_swipe_y",
    )
    val playBtnRadius by animateDpAsState(
        targetValue = if (isPlaying) 14.dp else 22.dp,
        animationSpec = spring(dampingRatio = 0.7f, stiffness = 450f),
        label = "mini_play_radius",
    )

    val barShape = RoundedCornerShape(26.dp)
    val glassStyle = if (style.isGlass && hazeState != null) {
        GlassStyle.regular.material3(
            containerColor = if (style.isAmoled) {
                Color(0xBD08080C)
            } else {
                lerp(scheme.surfaceContainerHigh, scheme.primary, 0.12f)
                    .copy(alpha = if (style.isDark) 0.64f else 0.78f)
            },
        )
    } else null

    val containerColor = when {
        glassStyle != null -> Color.Transparent
        style.isAmoled -> Color(0xF00A0A0E)
        else -> lerp(scheme.surfaceContainerHigh, scheme.primaryContainer, 0.16f)
    }

    val border = when {
        glassStyle != null -> null
        style.isAmoled -> BorderStroke(1.dp, style.cardBorder)
        else -> BorderStroke(1.dp, scheme.outlineVariant.copy(alpha = 0.22f))
    }

    val sharedSurfaceMod = if (sharedTransitionScope != null && animatedVisibilityScope != null) {
        with(sharedTransitionScope) {
            Modifier.sharedBounds(
                sharedContentState = rememberSharedContentState("np_container"),
                animatedVisibilityScope = animatedVisibilityScope,
                boundsTransform = { _, _ -> spring(dampingRatio = 0.84f, stiffness = 360f) },
                clipInOverlayDuringTransition = OverlayClip(barShape),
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

    Box(modifier = modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 4.dp)) {
    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .then(sharedSurfaceMod)
            .graphicsLayer {
                translationX = animatedOffsetX
                translationY = animatedOffsetY
            }
            .pointerInput(track.id) {
                var dragAxis = 0
                detectDragGestures(
                    onDragStart = {
                        dragAxis = 0
                        swipeOffsetX = 0f
                        swipeOffsetY = 0f
                    },
                    onDrag = { change, dragAmount ->
                        change.consume()
                        if (dragAxis == 0) {
                            dragAxis = if (abs(dragAmount.x) >= abs(dragAmount.y)) 1 else 2
                        }
                        if (dragAxis == 1) {
                            swipeOffsetX = (swipeOffsetX + dragAmount.x).coerceIn(-160f, 160f)
                        } else {
                            swipeOffsetY = (swipeOffsetY + dragAmount.y).coerceIn(-140f, 0f)
                        }
                    },
                    onDragEnd = {
                        when (dragAxis) {
                            1 -> {
                                if (swipeOffsetX < -90f) onNext()
                                else if (swipeOffsetX > 90f) onPrevious()
                            }
                            2 -> {
                                if (swipeOffsetY < -50f) onOpenNowPlaying()
                            }
                        }
                        dragAxis = 0
                        swipeOffsetX = 0f
                        swipeOffsetY = 0f
                    },
                    onDragCancel = {
                        dragAxis = 0
                        swipeOffsetX = 0f
                        swipeOffsetY = 0f
                    },
                )
            }
            .clip(barShape)
            .then(
                if (glassStyle != null && hazeState != null) {
                    Modifier.hazeGlass(
                        input = HazeInput.Sources(hazeState),
                        style = glassStyle,
                    )
                } else Modifier,
            )
            .clickable(onClick = onOpenNowPlaying),
        shape = barShape,
        color = containerColor,
        shadowElevation = if (glassStyle != null || !style.isDark) 0.dp else 6.dp,
        border = border,
    ) {
        Column {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier
                        .size(46.dp)
                        .then(sharedArtMod)
                        .clip(RoundedCornerShape(13.dp))
                        .background(scheme.surfaceContainerHighest),
                    contentAlignment = Alignment.Center,
                ) {
                    if (thumb != null) {
                        AsyncImage(
                            model = thumb,
                            contentDescription = track.title,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else {
                        Icon(Icons.Rounded.MusicNote, contentDescription = null)
                    }
                }
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = track.title,
                        style = MaterialTheme.typography.bodyLarge,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = buildString {
                            append(track.artistDisplay())
                            track.album?.name?.takeIf { it.isNotBlank() }?.let { alb ->
                                append(" · ")
                                append(alb)
                            }
                        },
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Spacer(Modifier.width(6.dp))
                Surface(
                    onClick = onTogglePlayPause,
                    shape = RoundedCornerShape(playBtnRadius),
                    color = scheme.primary,
                    contentColor = scheme.onPrimary,
                    modifier = Modifier.size(40.dp).then(sharedPlayMod),
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        if (isBusy) {
                            CircularProgressIndicator(
                                color = scheme.onPrimary,
                                modifier = Modifier.size(18.dp),
                                strokeWidth = 2.2.dp,
                            )
                        } else {
                            AnimatedContent(
                                targetState = isPlaying,
                                transitionSpec = {
                                    (fadeIn(tween(180)) + scaleIn(initialScale = 0.72f, animationSpec = tween(220, easing = FastOutSlowInEasing)))
                                        .togetherWith(fadeOut(tween(140)) + scaleOut(targetScale = 0.72f, animationSpec = tween(140)))
                                },
                                label = "mini_play_icon",
                            ) { playing ->
                                Icon(
                                    imageVector = if (playing) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                                    contentDescription = null,
                                    modifier = Modifier.size(22.dp),
                                )
                            }
                        }
                    }
                }
                IconButton(onClick = onNext) {
                    Icon(Icons.Rounded.SkipNext, contentDescription = null)
                }
            }
            Canvas(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(2.5.dp),
            ) {
                val snap = progressState.value
                val dur = (snap.durationMs.takeIf { it > 0L } ?: fallbackDurMs).coerceAtLeast(1L)
                val pos = smoothPosState.value.coerceIn(0L, dur)
                val frac = (pos.toFloat() / dur.toFloat()).coerceIn(0f, 1f)
                drawRect(color = scheme.onSurface.copy(alpha = 0.08f))
                if (frac > 0f) {
                    drawRect(
                        brush = Brush.horizontalGradient(listOf(scheme.primary, scheme.tertiary)),
                        size = Size(size.width * frac, size.height),
                    )
                }
            }
        }
    }
    }
}
