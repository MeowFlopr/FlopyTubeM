@file:OptIn(ExperimentalSharedTransitionApi::class)

package com.flopercin.flopytubem

import android.Manifest
import android.app.PendingIntent
import android.app.PictureInPictureParams
import android.app.RemoteAction
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color as AndroidColor
import android.graphics.drawable.Icon as AndroidIcon
import android.os.Build
import android.os.Bundle
import android.util.Rational
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.SharedTransitionLayout
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import androidx.core.content.ContextCompat
import com.flopercin.flopytubem.core.ClipDisplayMode
import com.flopercin.flopytubem.core.PlaybackStatus
import com.flopercin.flopytubem.core.stringsFor
import com.flopercin.flopytubem.ui.FlopyViewModel
import com.flopercin.flopytubem.ui.MainTab
import com.flopercin.flopytubem.ui.components.FlopyFloatingNavBar
import com.flopercin.flopytubem.ui.components.MiniPlayerBar
import com.flopercin.flopytubem.ui.components.WinterSnowOverlay
import com.flopercin.flopytubem.ui.screens.*
import com.flopercin.flopytubem.ui.theme.FlopyTheme
import com.flopercin.flopytubem.ui.theme.FlopyThemeExtras
import dev.chrisbanes.haze.hazeSource
import dev.chrisbanes.haze.rememberHazeState

class MainActivity : ComponentActivity() {
    private val viewModel by viewModels<FlopyViewModel>()

    private val pipReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent?.action != PIP_ACTION) return
            when (intent.getStringExtra(EXTRA_PIP_CONTROL)) {
                CONTROL_PREV -> viewModel.playbackController.skipPrevious()
                CONTROL_TOGGLE -> viewModel.playbackController.togglePlayPause()
                CONTROL_NEXT -> viewModel.playbackController.skipNext()
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        ContextCompat.registerReceiver(
            this,
            pipReceiver,
            IntentFilter(PIP_ACTION),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        handleIncomingIntent(intent)
        setContent {
            FlopyRootApp(vm = viewModel)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIncomingIntent(intent)
    }

    private fun handleIncomingIntent(intent: Intent?) {
        val data = intent?.data ?: return
        if (data.scheme.equals("flopytubem", ignoreCase = true) &&
            data.host.equals("pair", ignoreCase = true)
        ) {
            viewModel.handlePairingInput(data.toString())
        }
    }

    override fun onDestroy() {
        runCatching { unregisterReceiver(pipReceiver) }
        super.onDestroy()
    }

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        val ui = viewModel.ui.value
        val playback = viewModel.playback.value
        if (ui.clipMode != ClipDisplayMode.ARTWORK &&
            ui.clipInfo != null &&
            playback.currentTrack != null &&
            playback.status == PlaybackStatus.PLAYING
        ) {
            enterVideoPip()
        }
    }

    override fun onPictureInPictureModeChanged(
        isInPictureInPictureMode: Boolean,
        newConfig: Configuration,
    ) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        viewModel.setInPipMode(isInPictureInPictureMode)
    }

    fun enterVideoPip(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return false
        if (!packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)) return false
        val isPlaying = viewModel.playback.value.status == PlaybackStatus.PLAYING
        return runCatching {
            enterPictureInPictureMode(buildPipParams(isPlaying))
        }.getOrDefault(false)
    }

    fun updatePipActions(isPlaying: Boolean) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        if (!isInPictureInPictureMode) return
        runCatching {
            setPictureInPictureParams(buildPipParams(isPlaying))
        }
    }

    private fun buildPipParams(isPlaying: Boolean): PictureInPictureParams {
        val prevPi = pipPendingIntent(1, CONTROL_PREV)
        val togglePi = pipPendingIntent(2, CONTROL_TOGGLE)
        val nextPi = pipPendingIntent(3, CONTROL_NEXT)
        val actions = listOf(
            RemoteAction(
                AndroidIcon.createWithResource(this, R.drawable.ic_widget_prev),
                "Previous",
                "Previous track",
                prevPi,
            ),
            RemoteAction(
                AndroidIcon.createWithResource(
                    this,
                    if (isPlaying) R.drawable.ic_widget_pause else R.drawable.ic_widget_play,
                ),
                if (isPlaying) "Pause" else "Play",
                if (isPlaying) "Pause" else "Play",
                togglePi,
            ),
            RemoteAction(
                AndroidIcon.createWithResource(this, R.drawable.ic_widget_next),
                "Next",
                "Next track",
                nextPi,
            ),
        )
        return PictureInPictureParams.Builder()
            .setAspectRatio(Rational(16, 9))
            .setActions(actions)
            .build()
    }

    private fun pipPendingIntent(requestCode: Int, control: String): PendingIntent {
        val intent = Intent(PIP_ACTION)
            .setPackage(packageName)
            .putExtra(EXTRA_PIP_CONTROL, control)
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        return PendingIntent.getBroadcast(this, requestCode, intent, flags)
    }

    companion object {
        private const val PIP_ACTION = "com.flopercin.flopytubem.PIP_ACTION"
        private const val EXTRA_PIP_CONTROL = "control"
        private const val CONTROL_PREV = "prev"
        private const val CONTROL_TOGGLE = "toggle"
        private const val CONTROL_NEXT = "next"
    }
}

@Composable
private fun FlopyRootApp(vm: FlopyViewModel) {
    val ui by vm.ui.collectAsState()
    val playback by vm.playback.collectAsState()
    val strings = remember(ui.prefs.language) { stringsFor(ui.prefs.language) }
    val snackbarHostState = remember { SnackbarHostState() }
    val context = LocalContext.current
    val visitedTabs = remember { mutableStateListOf(MainTab.HOME) }
    LaunchedEffect(ui.activeTab) {
        if (ui.activeTab !in visitedTabs) {
            visitedTabs.add(ui.activeTab)
        }
    }

    val notifLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { }

    LaunchedEffect(Unit) {
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            notifLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    LaunchedEffect(ui.snackbarMessage) {
        val msg = ui.snackbarMessage ?: return@LaunchedEffect
        snackbarHostState.showSnackbar(msg)
        vm.clearSnackbar()
    }

    LaunchedEffect(ui.inPipMode, playback.status) {
        if (ui.inPipMode) {
            (context as? MainActivity)?.updatePipActions(playback.status == PlaybackStatus.PLAYING)
        }
    }

    BackHandler(enabled = ui.nowPlayingOpen || ui.detailStack.isNotEmpty()) {
        if (ui.nowPlayingOpen) {
            vm.setNowPlayingOpen(false)
        } else if (ui.detailStack.isNotEmpty()) {
            vm.popDetail()
        }
    }

    FlopyTheme(
        prefs = ui.prefs,
        dynamicArtworkSeed = ui.dynamicSeed,
    ) {
        val style = FlopyThemeExtras.style
        val scheme = MaterialTheme.colorScheme
        val activity = context as? ComponentActivity
        LaunchedEffect(style.isDark) {
            activity?.enableEdgeToEdge(
                statusBarStyle = if (style.isDark) {
                    SystemBarStyle.dark(AndroidColor.TRANSPARENT)
                } else {
                    SystemBarStyle.light(AndroidColor.TRANSPARENT, AndroidColor.TRANSPARENT)
                },
                navigationBarStyle = if (style.isDark) {
                    SystemBarStyle.dark(AndroidColor.TRANSPARENT)
                } else {
                    SystemBarStyle.light(AndroidColor.TRANSPARENT, AndroidColor.TRANSPARENT)
                },
            )
        }

        // Smooth ambient glow colors read only in drawBehind (zero recomposition on color animation)
        val primaryGlowAnim = animateColorAsState(
            targetValue = style.primaryGlow,
            animationSpec = tween(550, easing = FastOutSlowInEasing),
            label = "bg_primary_glow",
        )
        val tertiaryGlowAnim = animateColorAsState(
            targetValue = style.tertiaryGlow,
            animationSpec = tween(650, easing = FastOutSlowInEasing),
            label = "bg_tertiary_glow",
        )

        val hazeState = rememberHazeState()
        val navItems = remember(strings) {
            listOf(
                Triple(MainTab.HOME, strings.home, Icons.Rounded.Home),
                Triple(MainTab.EXPLORE, strings.explore, Icons.Rounded.Explore),
                Triple(MainTab.SEARCH, strings.search, Icons.Rounded.Search),
                Triple(MainTab.LIBRARY, strings.library, Icons.Rounded.LibraryMusic),
                Triple(MainTab.SETTINGS, strings.settings, Icons.Rounded.Settings),
            )
        }

        SharedTransitionLayout {
            if (ui.inPipMode) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black),
                    contentAlignment = Alignment.Center,
                ) {
                    val clip = ui.clipInfo
                    val track = playback.currentTrack
                    if (clip != null && track != null) {
                        VideoClipSurface(
                            clipInfo = clip,
                            isPlaying = playback.status == PlaybackStatus.PLAYING,
                            progressFlow = vm.progress,
                            zoomCrop = false,
                            onError = { vm.retryClip() },
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else if (ui.clipLoading) {
                        CircularProgressIndicator(color = Color.White)
                    } else if (track != null) {
                        Column(
                            modifier = Modifier.padding(12.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            Text(
                                text = track.title,
                                style = MaterialTheme.typography.titleSmall,
                                color = Color.White,
                                maxLines = 1,
                            )
                            Text(
                                text = track.artistDisplay(),
                                style = MaterialTheme.typography.bodySmall,
                                color = Color.White.copy(alpha = 0.72f),
                                maxLines = 1,
                            )
                        }
                    }
                }
                return@SharedTransitionLayout
            }

            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(scheme.background)
                    .drawBehind {
                        val pGlow = primaryGlowAnim.value
                        val tGlow = tertiaryGlowAnim.value
                        if (pGlow.alpha > 0f) {
                            drawRect(
                                brush = Brush.radialGradient(
                                    colors = listOf(pGlow, Color.Transparent),
                                    center = Offset(size.width * 0.22f, size.height * 0.08f),
                                    radius = size.maxDimension * 0.62f,
                                ),
                            )
                        }
                        if (tGlow.alpha > 0f) {
                            drawRect(
                                brush = Brush.radialGradient(
                                    colors = listOf(tGlow, Color.Transparent),
                                    center = Offset(size.width * 0.88f, size.height * 0.86f),
                                    radius = size.maxDimension * 0.56f,
                                ),
                            )
                        }
                    },
            ) {
                // Full-screen content (plus persistent Background Video when selected) marked as Haze backdrop source
                val hasBgVideo = ui.clipMode == ClipDisplayMode.BACKGROUND && ui.clipInfo != null && playback.currentTrack != null
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .hazeSource(state = hazeState),
                ) {
                    if (hasBgVideo) {
                        val isPlaying = playback.status == PlaybackStatus.PLAYING
                        val bgAlpha by animateFloatAsState(
                            targetValue = if (ui.nowPlayingOpen) 0.60f else if (style.isAmoled) 0.28f else 0.42f,
                            animationSpec = tween(320, easing = FastOutSlowInEasing),
                            label = "bg_vid_alpha",
                        )
                        val blurMod = if (!ui.nowPlayingOpen && Build.VERSION.SDK_INT >= 31) {
                            Modifier.blur(18.dp)
                        } else Modifier
                        VideoClipSurface(
                            clipInfo = ui.clipInfo!!,
                            isPlaying = isPlaying,
                            progressFlow = vm.progress,
                            zoomCrop = true,
                            targetAlpha = bgAlpha,
                            onError = { vm.retryClip() },
                            modifier = Modifier
                                .fillMaxSize()
                                .then(blurMod),
                        )
                        if (!ui.nowPlayingOpen) {
                            Box(
                                modifier = Modifier
                                    .fillMaxSize()
                                    .background(
                                        scheme.background.copy(
                                            alpha = when {
                                                style.isAmoled -> 0.64f
                                                style.isDark -> 0.56f
                                                else -> 0.72f
                                            },
                                        ),
                                    ),
                            )
                        }
                    }

                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .statusBarsPadding(),
                    ) {
                        val topDetail = ui.detailStack.lastOrNull()

                        visitedTabs.forEach { tab ->
                            key(tab) {
                                val isTabVisible = topDetail == null && ui.activeTab == tab
                                val tabAlpha by animateFloatAsState(
                                    targetValue = if (isTabVisible) 1f else 0f,
                                    animationSpec = tween(140, easing = FastOutSlowInEasing),
                                    label = "tab_alpha_${tab.name}",
                                )
                                Box(
                                    modifier = Modifier
                                        .fillMaxSize()
                                        .zIndex(if (isTabVisible) 1f else 0f)
                                        .layout { measurable, constraints ->
                                            val p = measurable.measure(constraints)
                                            layout(p.width, p.height) {
                                                if (isTabVisible || tabAlpha > 0.01f) {
                                                    p.placeRelative(0, 0)
                                                }
                                            }
                                        }
                                        .graphicsLayer { alpha = tabAlpha },
                                ) {
                                    when (tab) {
                                        MainTab.HOME -> HomeScreen(ui, playback, strings, vm)
                                        MainTab.EXPLORE -> ExploreScreen(ui, strings, vm)
                                        MainTab.SEARCH -> SearchScreen(ui, playback, strings, vm)
                                        MainTab.LIBRARY -> LibraryScreen(ui, strings, vm)
                                        MainTab.SETTINGS -> SettingsScreen(ui, strings, vm)
                                    }
                                }
                            }
                        }

                        AnimatedVisibility(
                            visible = topDetail != null,
                            enter = slideInHorizontally(tween(240, easing = FastOutSlowInEasing)) { it / 4 } + fadeIn(tween(180)),
                            exit = slideOutHorizontally(tween(200, easing = FastOutSlowInEasing)) { it / 4 } + fadeOut(tween(150)),
                            modifier = Modifier.fillMaxSize().zIndex(2f),
                        ) {
                            val activeDetail = topDetail
                            if (activeDetail != null) {
                                Box(
                                    modifier = Modifier
                                        .fillMaxSize()
                                        .background(
                                            if (style.isGlass || hasBgVideo) Color.Transparent else scheme.background,
                                        ),
                                ) {
                                    DetailOverlayScreen(
                                        detail = activeDetail,
                                        ui = ui,
                                        playback = playback,
                                        strings = strings,
                                        vm = vm,
                                    )
                                }
                            }
                        }
                    }
                }

                // Floating Liquid Glass MiniPlayer + Sliding Pill Dock
                Column(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .navigationBarsPadding()
                        .padding(bottom = 4.dp),
                ) {
                    AnimatedVisibility(
                        visible = playback.currentTrack != null && !ui.nowPlayingOpen,
                        enter = fadeIn(tween(220)) + slideInVertically(spring(dampingRatio = 0.8f, stiffness = 360f)) { it / 2 },
                        exit = fadeOut(tween(180)) + slideOutVertically(tween(200)) { it / 2 },
                    ) {
                        MiniPlayerBar(
                            playback = playback,
                            progressFlow = vm.progress,
                            strings = strings,
                            hazeState = hazeState,
                            sharedTransitionScope = this@SharedTransitionLayout,
                            animatedVisibilityScope = this@AnimatedVisibility,
                            onTogglePlayPause = { vm.playbackController.togglePlayPause() },
                            onNext = { vm.playbackController.skipNext() },
                            onPrevious = { vm.playbackController.skipPrevious() },
                            onOpenNowPlaying = { vm.setNowPlayingOpen(true) },
                        )
                    }

                    AnimatedVisibility(
                        visible = !ui.nowPlayingOpen,
                        enter = fadeIn(tween(200)) + slideInVertically(tween(240, easing = FastOutSlowInEasing)) { it },
                        exit = fadeOut(tween(160)) + slideOutVertically(tween(200)) { it },
                    ) {
                        FlopyFloatingNavBar(
                            items = navItems,
                            selectedItem = if (ui.detailStack.isEmpty()) ui.activeTab else null,
                            hazeState = hazeState,
                            onSelect = { tab -> vm.selectTab(tab) },
                        )
                    }
                }

                SnackbarHost(
                    hostState = snackbarHostState,
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .navigationBarsPadding()
                        .padding(bottom = 152.dp),
                )

                AnimatedVisibility(
                    visible = ui.nowPlayingOpen && playback.currentTrack != null,
                    enter = fadeIn(tween(220)) + slideInVertically(spring(dampingRatio = 0.86f, stiffness = 360f)) { it / 3 },
                    exit = fadeOut(tween(180)) + slideOutVertically(tween(240, easing = FastOutSlowInEasing)) { it / 2 },
                ) {
                    NowPlayingSheet(
                        ui = ui,
                        playback = playback,
                        progressFlow = vm.progress,
                        strings = strings,
                        vm = vm,
                        sharedTransitionScope = this@SharedTransitionLayout,
                        animatedVisibilityScope = this@AnimatedVisibility,
                    )
                }

                WinterSnowOverlay(enabled = ui.prefs.winterTheme)

                if (ui.authOpen) {
                    AuthDialog(ui = ui, strings = strings, vm = vm)
                }

                if (ui.webLoginOpen) {
                    GoogleAuthWebViewDialog(
                        onDismiss = { vm.setWebLoginOpen(false) },
                        onCaptured = { cookie -> vm.completeWebAuth(cookie) },
                    )
                }

                ui.playlistPickerTrack?.let { pickTrack ->
                    AlertDialog(
                        onDismissRequest = { vm.openPlaylistPicker(null) },
                        title = { Text(strings.addToPlaylist) },
                        text = {
                            Column {
                                if (ui.localPlaylists.isEmpty()) {
                                    Text(strings.localPlaylists)
                                } else {
                                    ui.localPlaylists.forEach { pl ->
                                        ListItem(
                                            headlineContent = { Text(pl.title) },
                                            supportingContent = { Text("${pl.trackCount} ${strings.tracksCount}") },
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .clickable { vm.addTrackToLocalPlaylist(pl.id, pickTrack) },
                                        )
                                    }
                                }
                            }
                        },
                        confirmButton = {
                            TextButton(onClick = { vm.openPlaylistPicker(null) }) { Text(strings.cancel) }
                        },
                        shape = RoundedCornerShape(24.dp),
                    )
                }
            }
        }
    }
}
