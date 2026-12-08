package com.flopercin.flopytubem.ui.screens

import android.annotation.SuppressLint
import android.graphics.Color as AndroidColor
import android.webkit.CookieManager
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Login
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.flopercin.flopytubem.R
import com.flopercin.flopytubem.core.*
import com.flopercin.flopytubem.ui.FlopyUiState
import com.flopercin.flopytubem.ui.FlopyViewModel
import com.flopercin.flopytubem.ui.components.FlopyPillChip
import com.flopercin.flopytubem.ui.components.FlopySegmentedPill
import com.flopercin.flopytubem.ui.components.FlopySurfaceCard
import com.flopercin.flopytubem.ui.components.QrCodeImage
import com.flopercin.flopytubem.ui.components.QrScannerDialog
import com.flopercin.flopytubem.ui.components.bouncePress
import com.flopercin.flopytubem.ui.theme.FlopyThemeExtras
import com.flopercin.flopytubem.ui.theme.colorToHex
import com.flopercin.flopytubem.ui.theme.parseHexColorOrFallback
import kotlinx.coroutines.delay
import kotlin.math.roundToInt

@Composable
fun SettingsScreen(
    ui: FlopyUiState,
    strings: AppStrings,
    vm: FlopyViewModel,
) {
    val prefs = ui.prefs
    var proxyHost by remember(prefs.proxy.host) { mutableStateOf(prefs.proxy.host) }
    var proxyPort by remember(prefs.proxy.port) { mutableStateOf(prefs.proxy.port.toString()) }
    var proxyUser by remember(prefs.proxy.username) { mutableStateOf(prefs.proxy.username.orEmpty()) }
    var proxyPass by remember(prefs.proxy.password) { mutableStateOf(prefs.proxy.password.orEmpty()) }
    var proxyMode by remember(prefs.proxy.mode) { mutableStateOf(prefs.proxy.mode) }
    var colorPickerOpen by remember { mutableStateOf(false) }
    var eqSheetOpen by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        vm.refreshCacheSize()
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 150.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        item(key = "set_header") {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(strings.settings, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.ExtraBold)
                FilledTonalButton(onClick = { vm.setAuthOpen(true) }) {
                    Icon(Icons.Rounded.AccountCircle, null)
                    Spacer(Modifier.width(6.dp))
                    Text(
                        text = if (ui.session.isAuthenticated) (ui.session.accountName ?: strings.authConnected) else strings.account,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        // General
        item(key = "set_general") {
            SettingsCard(strings.sectionGeneral, Icons.Rounded.Translate) {
                Text(strings.interfaceLang, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                SegmentedRow(
                    options = listOf(AppLanguage.RU to "Русский", AppLanguage.EN to "English"),
                    selected = prefs.language,
                    onSelect = { vm.updatePreferences(prefs.copy(language = it)) },
                )
                Spacer(Modifier.height(12.dp))
                Text(strings.contentLang, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(listOf("ru", "en", "uk", "ja", "de")) { hl ->
                        FlopyPillChip(
                            label = hl.uppercase(),
                            selected = prefs.contentLanguage == hl,
                            onClick = { vm.updatePreferences(prefs.copy(contentLanguage = hl)) },
                        )
                    }
                }
                Spacer(Modifier.height(10.dp))
                Text(strings.contentCountry, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(listOf("RU", "US", "GB", "DE", "JP", "KR", "KZ", "UA")) { gl ->
                        FlopyPillChip(
                            label = gl,
                            selected = prefs.contentCountry == gl,
                            onClick = { vm.updatePreferences(prefs.copy(contentCountry = gl)) },
                        )
                    }
                }
            }
        }

        // Appearance
        item(key = "set_appearance") {
            SettingsCard(strings.sectionAppearance, Icons.Rounded.Palette) {
                Text(strings.themeMode, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                SegmentedRow(
                    options = listOf(
                        ThemeMode.SYSTEM to strings.themeSystem,
                        ThemeMode.LIGHT to strings.themeLight,
                        ThemeMode.DARK to strings.themeDark,
                        ThemeMode.AMOLED to strings.themeAmoled,
                    ),
                    selected = prefs.themeMode,
                    onSelect = { vm.updatePreferences(prefs.copy(themeMode = it)) },
                )
                Spacer(Modifier.height(12.dp))
                Text(strings.paletteSource, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                SegmentedRow(
                    options = listOf(
                        PaletteSource.DYNAMIC_ALBUM_ART to strings.paletteDynamic,
                        PaletteSource.DEFAULT_SEED to strings.paletteDefault,
                        PaletteSource.CUSTOM_SEED to strings.paletteCustom,
                    ),
                    selected = prefs.paletteSource,
                    onSelect = { vm.updatePreferences(prefs.copy(paletteSource = it)) },
                )
                AnimatedVisibility(visible = prefs.paletteSource == PaletteSource.CUSTOM_SEED) {
                    Column {
                        Spacer(Modifier.height(10.dp))
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            listOf("#7C5CFF", "#3B82F6", "#EC4899", "#10B981", "#F59E0B", "#EF4444").forEach { hex ->
                                val c = parseHexColorOrFallback(hex, Color(0xFF7C5CFF))
                                Box(
                                    modifier = Modifier
                                        .size(32.dp)
                                        .clip(CircleShape)
                                        .background(c)
                                        .border(
                                            width = if (prefs.customSeedHex.equals(hex, true)) 3.dp else 0.dp,
                                            color = MaterialTheme.colorScheme.onSurface,
                                            shape = CircleShape,
                                        )
                                        .clickable { vm.updatePreferences(prefs.copy(customSeedHex = hex)) },
                                )
                            }
                            Spacer(Modifier.weight(1f))
                            val currentCustom = parseHexColorOrFallback(prefs.customSeedHex, Color(0xFF7C5CFF))
                            FilledTonalButton(
                                onClick = { colorPickerOpen = true },
                                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(16.dp)
                                        .clip(CircleShape)
                                        .background(currentCustom),
                                )
                                Spacer(Modifier.width(6.dp))
                                Text(prefs.customSeedHex.uppercase(), fontSize = 11.sp, maxLines = 1)
                            }
                        }
                    }
                }
                Spacer(Modifier.height(12.dp))
                Text(strings.surfaceStyle, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                SegmentedRow(
                    options = listOf(
                        SurfaceStyle.MATERIAL3_EXPRESSIVE to strings.surfaceMd3,
                        SurfaceStyle.LIQUID_GLASS to strings.surfaceGlass,
                    ),
                    selected = prefs.surfaceStyle,
                    onSelect = { vm.updatePreferences(prefs.copy(surfaceStyle = it)) },
                )
                Spacer(Modifier.height(12.dp))
                Text(strings.appIcon, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(8.dp))
                val iconOptions = listOf(
                    Triple(AppIconStyle.AUTO_THEME, strings.iconAuto, null),
                    Triple(AppIconStyle.M3_EXPRESSIVE, strings.iconExpressive, R.drawable.ic_launcher_expressive),
                    Triple(AppIconStyle.AURORA_GLASS, strings.iconAurora, R.drawable.ic_launcher_aurora),
                    Triple(AppIconStyle.VINYL_STUDIO, strings.iconVinyl, R.drawable.ic_launcher_vinyl),
                    Triple(AppIconStyle.ARCTIC_FROST, strings.iconFrost, R.drawable.ic_launcher_frost),
                )
                val styleExtras = FlopyThemeExtras.style
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    iconOptions.forEach { (iconStyle, label, resId) ->
                        val picked = prefs.appIcon == iconStyle
                        val bgColor = when {
                            picked && styleExtras.isGlass -> MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.65f)
                            picked -> MaterialTheme.colorScheme.primaryContainer
                            styleExtras.isGlass -> Color.White.copy(alpha = if (styleExtras.isDark) 0.06f else 0.45f)
                            else -> MaterialTheme.colorScheme.surfaceContainerHigh
                        }
                        Column(
                            modifier = Modifier
                                .weight(1f)
                                .bouncePress(0.94f)
                                .clip(RoundedCornerShape(16.dp))
                                .background(bgColor)
                                .then(
                                    if (picked) {
                                        Modifier.border(
                                            1.5.dp,
                                            MaterialTheme.colorScheme.primary,
                                            RoundedCornerShape(16.dp),
                                        )
                                    } else {
                                        Modifier
                                    },
                                )
                                .clickable { vm.updatePreferences(prefs.copy(appIcon = iconStyle)) }
                                .padding(vertical = 8.dp, horizontal = 4.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            if (resId != null) {
                                Image(
                                    painter = painterResource(resId),
                                    contentDescription = label,
                                    contentScale = ContentScale.Crop,
                                    modifier = Modifier
                                        .size(34.dp)
                                        .clip(RoundedCornerShape(10.dp)),
                                )
                            } else {
                                Box(
                                    modifier = Modifier
                                        .size(34.dp)
                                        .clip(RoundedCornerShape(10.dp))
                                        .background(
                                            Brush.linearGradient(
                                                listOf(
                                                    MaterialTheme.colorScheme.primary,
                                                    MaterialTheme.colorScheme.tertiary,
                                                ),
                                            ),
                                        ),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Icon(
                                        Icons.Rounded.AutoAwesome,
                                        contentDescription = label,
                                        tint = Color.White,
                                        modifier = Modifier.size(18.dp),
                                    )
                                }
                            }
                            Spacer(Modifier.height(5.dp))
                            Text(
                                text = label,
                                fontSize = 10.5.sp,
                                fontWeight = if (picked) FontWeight.Bold else FontWeight.Medium,
                                color = if (picked) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
                Spacer(Modifier.height(10.dp))
                SwitchRow(
                    label = strings.winterTheme,
                    checked = prefs.winterTheme,
                    onCheckedChange = { vm.updatePreferences(prefs.copy(winterTheme = it)) },
                )
            }
        }

        // Audio
        item(key = "set_audio") {
            SettingsCard(strings.sectionAudio, Icons.Rounded.GraphicEq) {
                Text(strings.audioQuality, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                SegmentedRow(
                    options = listOf(
                        AudioQuality.AUTO to strings.qualityAuto,
                        AudioQuality.HIGH to strings.qualityHigh,
                        AudioQuality.MEDIUM to strings.qualityMedium,
                        AudioQuality.LOW to strings.qualityLow,
                    ),
                    selected = prefs.audioQuality,
                    onSelect = { vm.updatePreferences(prefs.copy(audioQuality = it)) },
                )
                Spacer(Modifier.height(10.dp))
                SwitchRow(
                    label = strings.normalization,
                    checked = prefs.volumeNormalization,
                    onCheckedChange = { vm.updatePreferences(prefs.copy(volumeNormalization = it)) },
                )
                SwitchRow(
                    label = strings.autoplayRadio,
                    checked = prefs.autoplayRadio,
                    onCheckedChange = { vm.updatePreferences(prefs.copy(autoplayRadio = it)) },
                )
                SwitchRow(
                    label = strings.gaplessPlayback,
                    checked = prefs.gaplessEnabled,
                    onCheckedChange = { vm.updatePreferences(prefs.copy(gaplessEnabled = it)) },
                )
                Spacer(Modifier.height(6.dp))
                Text(strings.crossfadeDuration, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                SegmentedRow(
                    options = listOf(
                        0 to strings.crossfadeOff,
                        2 to "2s",
                        4 to "4s",
                        6 to "6s",
                        8 to "8s",
                    ),
                    selected = prefs.crossfadeSeconds,
                    onSelect = { vm.updatePreferences(prefs.copy(crossfadeSeconds = it)) },
                )
                Spacer(Modifier.height(10.dp))
                FilledTonalButton(
                    onClick = { eqSheetOpen = true },
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Icon(Icons.Rounded.Tune, null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text(
                        text = "${strings.equalizer} · ${if (prefs.eq.enabled) prefs.eq.preset else strings.sleepOff}",
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        // Network & Proxy
        item(key = "set_network") {
            SettingsCard(strings.sectionNetwork, Icons.Rounded.Wifi) {
                Text(strings.proxyMode, style = MaterialTheme.typography.labelLarge)
                Spacer(Modifier.height(6.dp))
                SegmentedRow(
                    options = listOf(
                        ProxyMode.SYSTEM to strings.proxySystem,
                        ProxyMode.DIRECT to strings.proxyDirect,
                        ProxyMode.HTTP to strings.proxyHttp,
                        ProxyMode.SOCKS5 to strings.proxySocks5,
                    ),
                    selected = proxyMode,
                    onSelect = { proxyMode = it },
                )
                AnimatedVisibility(visible = proxyMode == ProxyMode.HTTP || proxyMode == ProxyMode.SOCKS5) {
                    Column {
                        Spacer(Modifier.height(8.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            OutlinedTextField(
                                value = proxyHost,
                                onValueChange = { proxyHost = it },
                                label = { Text(strings.proxyHost) },
                                modifier = Modifier.weight(2f),
                                singleLine = true,
                            )
                            OutlinedTextField(
                                value = proxyPort,
                                onValueChange = { proxyPort = it },
                                label = { Text(strings.proxyPort) },
                                modifier = Modifier.weight(1f),
                                singleLine = true,
                            )
                        }
                        Spacer(Modifier.height(8.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            OutlinedTextField(
                                value = proxyUser,
                                onValueChange = { proxyUser = it },
                                label = { Text(strings.proxyUser) },
                                modifier = Modifier.weight(1f),
                                singleLine = true,
                            )
                            OutlinedTextField(
                                value = proxyPass,
                                onValueChange = { proxyPass = it },
                                label = { Text(strings.proxyPass) },
                                modifier = Modifier.weight(1f),
                                singleLine = true,
                            )
                        }
                    }
                }
                Spacer(Modifier.height(10.dp))
                val buildProxy = {
                    ProxyConfig(
                        mode = proxyMode,
                        host = proxyHost.trim(),
                        port = proxyPort.toIntOrNull() ?: 8080,
                        username = proxyUser.takeIf { it.isNotBlank() },
                        password = proxyPass.takeIf { it.isNotBlank() },
                    )
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilledTonalButton(
                        enabled = !ui.proxyTesting,
                        onClick = { vm.testProxy(buildProxy()) },
                        modifier = Modifier.weight(1f),
                    ) { Text(strings.testConnection, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                    Button(
                        enabled = !ui.proxyTesting,
                        onClick = { vm.applyProxy(buildProxy()) },
                        modifier = Modifier.weight(1f),
                    ) { Text(strings.applyProxy, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                }
                ui.proxyStatusText?.let { status ->
                    Spacer(Modifier.height(6.dp))
                    Text(
                        text = status,
                        color = if (ui.proxyStatusIsError) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
        }

        // Cache & Storage
        item(key = "set_storage") {
            SettingsCard(strings.sectionStorage, Icons.Rounded.Storage) {
                val cacheMb = "%.1f MB".format(ui.cacheSizeBytes / (1024.0 * 1024.0))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(strings.cacheAudioMode, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    Text(
                        text = cacheMb,
                        style = MaterialTheme.typography.labelLarge,
                        fontWeight = FontWeight.Bold,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
                Spacer(Modifier.height(6.dp))
                SegmentedRow(
                    options = listOf(
                        CacheAudioMode.OFF to strings.cacheAudioOff,
                        CacheAudioMode.LIKED_ONLY to strings.cacheAudioLiked,
                        CacheAudioMode.ALL to strings.cacheAudioAll,
                    ),
                    selected = prefs.cacheAudioMode,
                    onSelect = { vm.updatePreferences(prefs.copy(cacheAudioMode = it)) },
                )
                Spacer(Modifier.height(12.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(strings.cacheLimitMb, style = MaterialTheme.typography.labelLarge)
                    Text(
                        text = "${prefs.cacheMaxMb} MB",
                        style = MaterialTheme.typography.labelLarge,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
                var sliderMb by remember(prefs.cacheMaxMb) { mutableFloatStateOf(prefs.cacheMaxMb.toFloat()) }
                Slider(
                    value = sliderMb,
                    onValueChange = { sliderMb = (it / 64f).roundToInt() * 64f },
                    onValueChangeFinished = {
                        vm.updatePreferences(prefs.copy(cacheMaxMb = sliderMb.roundToInt().coerceIn(128, 2048)))
                    },
                    valueRange = 128f..2048f,
                )
                SwitchRow(
                    label = strings.cacheLyrics,
                    checked = prefs.cacheLyrics,
                    onCheckedChange = { vm.updatePreferences(prefs.copy(cacheLyrics = it)) },
                )
                SwitchRow(
                    label = strings.prefetchClips,
                    checked = prefs.prefetchClips,
                    onCheckedChange = { vm.updatePreferences(prefs.copy(prefetchClips = it)) },
                )
                Spacer(Modifier.height(8.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilledTonalButton(
                        onClick = { vm.clearLyricsCache("${strings.clearLyricsCache}: OK") },
                        modifier = Modifier.weight(1f),
                    ) {
                        Text(strings.clearLyricsCache, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    FilledTonalButton(
                        onClick = { vm.clearAllCache(strings.cacheCleared) },
                        modifier = Modifier.weight(1f),
                    ) {
                        Text(strings.clearCache, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }

        // Lyrics Sources
        item(key = "set_lyrics_sources") {
            val enabledSources = prefs.lyricsSources
            SettingsCard(strings.lyrics, Icons.Rounded.MusicNote) {
                Text(strings.lyricsSourcesEnabled, style = MaterialTheme.typography.labelLarge)
                Spacer(Modifier.height(6.dp))
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    val allOnline = listOf(
                        LyricsProvider.YTM to "YouTube Music",
                        LyricsProvider.LRCLIB to "LRCLIB",
                        LyricsProvider.NETEASE to "NetEase",
                        LyricsProvider.LYRICS_OVH to "Lyrics.ovh",
                    )
                    items(allOnline) { (prov, title) ->
                        val active = enabledSources.contains(prov)
                        FilterChip(
                            selected = active,
                            onClick = {
                                val next = if (active) {
                                    enabledSources.filterNot { it == prov }
                                } else {
                                    enabledSources + prov
                                }
                                vm.updatePreferences(prefs.copy(lyricsSources = next))
                            },
                            label = { Text(title) },
                            leadingIcon = if (active) {
                                { Icon(Icons.Rounded.Check, null, modifier = Modifier.size(15.dp)) }
                            } else null,
                        )
                    }
                }
            }
        }

        item(key = "set_lan_sync") {
            var manualAddr by remember { mutableStateOf("") }
            var pairCodeInput by remember { mutableStateOf("") }
            var scannerOpen by remember { mutableStateOf(false) }

            SettingsCard(strings.syncTitle, Icons.Rounded.Devices) {
                Text(
                    text = strings.syncDesc,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(Modifier.height(10.dp))

                ui.pairingInfo?.let { pairing ->
                    Surface(
                        shape = RoundedCornerShape(16.dp),
                        color = MaterialTheme.colorScheme.surfaceContainerHighest.copy(alpha = 0.65f),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Column(modifier = Modifier.padding(12.dp)) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(12.dp),
                            ) {
                                Surface(
                                    shape = RoundedCornerShape(14.dp),
                                    color = Color.White,
                                    modifier = Modifier.size(92.dp),
                                ) {
                                    QrCodeImage(
                                        content = pairing.deepLink,
                                        modifier = Modifier.fillMaxSize().padding(6.dp),
                                    )
                                }
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        text = strings.syncQrTitle,
                                        style = MaterialTheme.typography.titleSmall,
                                        fontWeight = FontWeight.Bold,
                                    )
                                    Spacer(Modifier.height(4.dp))
                                    Text(
                                        text = strings.syncQrDesc,
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                    Spacer(Modifier.height(8.dp))
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    ) {
                                        Surface(
                                            shape = RoundedCornerShape(10.dp),
                                            color = MaterialTheme.colorScheme.primaryContainer,
                                        ) {
                                            Text(
                                                text = if (pairing.code.length == 6) {
                                                    "${pairing.code.substring(0, 3)} ${pairing.code.substring(3)}"
                                                } else pairing.code,
                                                style = MaterialTheme.typography.titleMedium,
                                                fontWeight = FontWeight.ExtraBold,
                                                color = MaterialTheme.colorScheme.onPrimaryContainer,
                                                modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
                                            )
                                        }
                                        IconButton(
                                            onClick = { vm.refreshLanSync(refreshCode = true) },
                                            modifier = Modifier.size(32.dp),
                                        ) {
                                            Icon(Icons.Rounded.Refresh, contentDescription = strings.syncRefreshCode, modifier = Modifier.size(18.dp))
                                        }
                                    }
                                }
                            }
                            Spacer(Modifier.height(10.dp))
                            Button(
                                onClick = { scannerOpen = true },
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                Icon(Icons.Rounded.QrCodeScanner, null, modifier = Modifier.size(18.dp))
                                Spacer(Modifier.width(8.dp))
                                Text(strings.syncScanQr)
                            }
                        }
                    }
                    Spacer(Modifier.height(10.dp))
                }

                ui.syncSelf?.let { me ->
                    Surface(
                        shape = RoundedCornerShape(14.dp),
                        color = MaterialTheme.colorScheme.surfaceContainerHighest.copy(alpha = 0.6f),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = "${me.deviceName} (${strings.syncThisDevice})",
                                    style = MaterialTheme.typography.bodyMedium,
                                    fontWeight = FontWeight.SemiBold,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    text = "${me.ip}:${me.port}",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            IconButton(onClick = { vm.refreshLanSync(false) }) {
                                Icon(Icons.Rounded.Refresh, contentDescription = null)
                            }
                        }
                    }
                    Spacer(Modifier.height(8.dp))
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    OutlinedTextField(
                        value = pairCodeInput,
                        onValueChange = { pairCodeInput = it.filter(Char::isDigit).take(6) },
                        placeholder = { Text(strings.syncCodeHint, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(14.dp),
                    )
                    Button(
                        enabled = !ui.syncBusy && pairCodeInput.length >= 4,
                        onClick = {
                            vm.pairByCode(pairCodeInput)
                            pairCodeInput = ""
                        },
                    ) {
                        Text(strings.syncCodeBtn)
                    }
                }
                Spacer(Modifier.height(8.dp))

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    OutlinedTextField(
                        value = manualAddr,
                        onValueChange = { manualAddr = it },
                        placeholder = { Text(strings.syncManualHint, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(14.dp),
                    )
                    FilledTonalButton(
                        enabled = !ui.syncBusy && manualAddr.isNotBlank(),
                        onClick = {
                            vm.probeLanPeer(manualAddr)
                            manualAddr = ""
                        },
                    ) {
                        Text(strings.syncConnectBtn)
                    }
                }
                Spacer(Modifier.height(10.dp))
                if (ui.syncPeers.isEmpty()) {
                    Text(
                        text = strings.syncNoPeers,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                } else {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        ui.syncPeers.forEach { peer ->
                            Surface(
                                shape = RoundedCornerShape(14.dp),
                                color = MaterialTheme.colorScheme.surfaceContainerHighest.copy(alpha = 0.55f),
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                Column(modifier = Modifier.padding(12.dp)) {
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.SpaceBetween,
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        Column(modifier = Modifier.weight(1f)) {
                                            Text(
                                                text = peer.deviceName,
                                                style = MaterialTheme.typography.titleSmall,
                                                fontWeight = FontWeight.Bold,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                            val subtitle = buildString {
                                                append("${peer.ip}:${peer.port}")
                                                if (!peer.currentTrackTitle.isNullOrBlank()) {
                                                    append(" · ")
                                                    append(peer.currentTrackTitle)
                                                }
                                            }
                                            Text(
                                                text = subtitle,
                                                style = MaterialTheme.typography.bodySmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                        }
                                        Text(
                                            text = peer.platform.uppercase(),
                                            style = MaterialTheme.typography.labelSmall,
                                            color = MaterialTheme.colorScheme.primary,
                                            fontWeight = FontWeight.Bold,
                                        )
                                    }
                                    Spacer(Modifier.height(8.dp))
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    ) {
                                        FilledTonalButton(
                                            enabled = !ui.syncBusy,
                                            onClick = { vm.sendPlaybackHandoff(peer.deviceId) },
                                            modifier = Modifier.weight(1f),
                                        ) {
                                            Text(strings.syncSendHandoff, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                        }
                                        OutlinedButton(
                                            enabled = !ui.syncBusy,
                                            onClick = { vm.pullPlaybackHandoff(peer.deviceId) },
                                            modifier = Modifier.weight(1f),
                                        ) {
                                            Text(strings.syncPullHandoff, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                        }
                                    }
                                    Spacer(Modifier.height(6.dp))
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    ) {
                                        OutlinedButton(
                                            enabled = !ui.syncBusy,
                                            onClick = { vm.syncDataWithPeer(peer.deviceId, push = true) },
                                            modifier = Modifier.weight(1f),
                                        ) {
                                            Text(strings.syncPushBundle, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                        }
                                        OutlinedButton(
                                            enabled = !ui.syncBusy,
                                            onClick = { vm.syncDataWithPeer(peer.deviceId, push = false) },
                                            modifier = Modifier.weight(1f),
                                        ) {
                                            Text(strings.syncPullBundle, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                        }
                                    }
                                    if (ui.syncSelf?.hasAccount == true) {
                                        Spacer(Modifier.height(6.dp))
                                        FilledTonalButton(
                                            enabled = !ui.syncBusy,
                                            onClick = { vm.shareAccountToPeer(peer.deviceId) },
                                            modifier = Modifier.fillMaxWidth(),
                                        ) {
                                            Icon(Icons.Rounded.VerifiedUser, null, modifier = Modifier.size(16.dp))
                                            Spacer(Modifier.width(6.dp))
                                            Text(strings.syncShareAccount, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                if (scannerOpen) {
                    QrScannerDialog(
                        title = strings.syncScanQr,
                        hint = strings.syncQrCameraHint,
                        permissionText = strings.syncQrCameraPermission,
                        grantText = strings.syncGrantCamera,
                        cancelText = strings.cancel,
                        onScanned = { raw ->
                            scannerOpen = false
                            vm.handlePairingInput(raw)
                        },
                        onDismiss = { scannerOpen = false },
                    )
                }
            }
        }
    }

    if (colorPickerOpen) {
        HsvColorPickerDialog(
            initialHex = prefs.customSeedHex,
            title = strings.customColor,
            confirmText = strings.create,
            cancelText = strings.cancel,
            onDismiss = { colorPickerOpen = false },
            onSelect = { hex ->
                colorPickerOpen = false
                vm.updatePreferences(prefs.copy(customSeedHex = hex))
            },
        )
    }

    if (eqSheetOpen) {
        EqualizerBottomSheet(
            eq = prefs.eq,
            customPresets = prefs.customEqPresets,
            strings = strings,
            onDismiss = { eqSheetOpen = false },
            onUpdateEq = { nextEq -> vm.updatePreferences(prefs.copy(eq = nextEq)) },
            onSaveCustomPreset = { name -> vm.saveCustomEqPreset(name) },
            onDeleteCustomPreset = { id -> vm.deleteCustomEqPreset(id) },
        )
    }
}

@Composable
private fun HsvColorPickerDialog(
    initialHex: String,
    title: String,
    confirmText: String,
    cancelText: String,
    onDismiss: () -> Unit,
    onSelect: (String) -> Unit,
) {
    val initialColor = remember(initialHex) { parseHexColorOrFallback(initialHex, Color(0xFF7C5CFF)) }
    val initialHsv = remember(initialColor) {
        FloatArray(3).apply {
            AndroidColor.RGBToHSV(
                (initialColor.red * 255).roundToInt(),
                (initialColor.green * 255).roundToInt(),
                (initialColor.blue * 255).roundToInt(),
                this,
            )
        }
    }
    var hue by remember { mutableFloatStateOf(initialHsv[0]) }
    var sat by remember { mutableFloatStateOf(initialHsv[1]) }
    var value by remember { mutableFloatStateOf(initialHsv[2]) }
    val previewColor = remember(hue, sat, value) {
        Color(AndroidColor.HSVToColor(floatArrayOf(hue, sat, value)))
    }
    var hexText by remember(previewColor) { mutableStateOf(colorToHex(previewColor)) }

    AlertDialog(
        onDismissRequest = onDismiss,
        shape = RoundedCornerShape(26.dp),
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                var boxSize by remember { mutableStateOf(IntSize(1, 1)) }
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(160.dp)
                        .clip(RoundedCornerShape(16.dp))
                        .onSizeChanged { boxSize = it }
                        .pointerInput(Unit) {
                            detectTapGestures { offset ->
                                sat = (offset.x / boxSize.width.coerceAtLeast(1)).coerceIn(0f, 1f)
                                value = 1f - (offset.y / boxSize.height.coerceAtLeast(1)).coerceIn(0f, 1f)
                            }
                        }
                        .pointerInput(Unit) {
                            detectDragGestures { change, _ ->
                                change.consume()
                                sat = (change.position.x / boxSize.width.coerceAtLeast(1)).coerceIn(0f, 1f)
                                value = 1f - (change.position.y / boxSize.height.coerceAtLeast(1)).coerceIn(0f, 1f)
                            }
                        },
                ) {
                    Canvas(modifier = Modifier.fillMaxSize()) {
                        val pureHue = Color(AndroidColor.HSVToColor(floatArrayOf(hue, 1f, 1f)))
                        drawRect(brush = Brush.horizontalGradient(listOf(Color.White, pureHue)))
                        drawRect(brush = Brush.verticalGradient(listOf(Color.Transparent, Color.Black)))
                        val cx = sat * size.width
                        val cy = (1f - value) * size.height
                        drawCircle(
                            color = Color.White,
                            radius = 9.dp.toPx(),
                            center = Offset(cx, cy),
                            style = Stroke(width = 2.5.dp.toPx()),
                        )
                    }
                }

                Slider(
                    value = hue,
                    onValueChange = { hue = it },
                    valueRange = 0f..359f,
                )

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(36.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(previewColor),
                    )
                    OutlinedTextField(
                        value = hexText,
                        onValueChange = { raw ->
                            hexText = raw
                            if (Regex("^#[0-9A-Fa-f]{6}$").matches(raw.trim())) {
                                val c = parseHexColorOrFallback(raw.trim(), previewColor)
                                val hsv = FloatArray(3)
                                AndroidColor.RGBToHSV(
                                    (c.red * 255).roundToInt(),
                                    (c.green * 255).roundToInt(),
                                    (c.blue * 255).roundToInt(),
                                    hsv,
                                )
                                hue = hsv[0]
                                sat = hsv[1]
                                value = hsv[2]
                            }
                        },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        },
        confirmButton = {
            Button(onClick = { onSelect(colorToHex(previewColor)) }) { Text("OK") }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(cancelText) }
        },
    )
}

@Composable
private fun SettingsCard(
    title: String,
    icon: ImageVector? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    FlopySurfaceCard(modifier = Modifier.fillMaxWidth(), shape = RoundedCornerShape(26.dp)) {
        Column(modifier = Modifier.padding(18.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                if (icon != null) {
                    Box(
                        modifier = Modifier
                            .size(32.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.68f)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = icon,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.primary,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                )
            }
            Spacer(Modifier.height(12.dp))
            content()
        }
    }
}

@Composable
private fun SwitchRow(label: String, checked: Boolean, onCheckedChange: (Boolean) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, modifier = Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

@Composable
private fun <T> SegmentedRow(
    options: List<Pair<T, String>>,
    selected: T,
    onSelect: (T) -> Unit,
) {
    FlopySegmentedPill(
        options = options,
        selected = selected,
        onSelect = onSelect,
    )
}

@Composable
fun AuthDialog(
    ui: FlopyUiState,
    strings: AppStrings,
    vm: FlopyViewModel,
) {
    var tokenInput by remember { mutableStateOf("") }
    var statusMsg by remember { mutableStateOf<String?>(null) }
    var errMsg by remember { mutableStateOf<String?>(null) }

    AlertDialog(
        onDismissRequest = { vm.setAuthOpen(false) },
        shape = RoundedCornerShape(26.dp),
        title = { Text(strings.authTitle) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = if (ui.session.isAuthenticated) {
                        "${strings.authConnected}: ${ui.session.accountName ?: ui.session.accountHandle ?: "YouTube Music"}"
                    } else {
                        strings.authGuest
                    },
                    color = if (ui.session.isAuthenticated) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                )

                Button(
                    onClick = { vm.setWebLoginOpen(true) },
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Icon(Icons.AutoMirrored.Rounded.Login, null)
                    Spacer(Modifier.width(8.dp))
                    Text(strings.authSignInWeb)
                }

                HorizontalDivider()

                Text(strings.authImportExport, style = MaterialTheme.typography.labelMedium)
                OutlinedTextField(
                    value = tokenInput,
                    onValueChange = { tokenInput = it },
                    placeholder = { Text(strings.authTokenPlaceholder) },
                    maxLines = 3,
                    modifier = Modifier.fillMaxWidth(),
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilledTonalButton(
                        onClick = {
                            errMsg = null
                            statusMsg = null
                            vm.importAuthToken(tokenInput) { ok, err ->
                                if (ok) {
                                    tokenInput = ""
                                    statusMsg = strings.authConnected
                                } else {
                                    errMsg = err
                                }
                            }
                        },
                    ) { Text(strings.authImportBtn) }
                    if (ui.session.isAuthenticated) {
                        FilledTonalButton(onClick = { vm.exportAuthToken(strings.authCopiedToken) }) {
                            Text(strings.authExportBtn)
                        }
                    }
                }
                if (ui.session.isAuthenticated) {
                    TextButton(onClick = { vm.logoutAccount() }) {
                        Text(strings.authLogout, color = MaterialTheme.colorScheme.error)
                    }
                }
                statusMsg?.let { Text(it, color = MaterialTheme.colorScheme.primary) }
                errMsg?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = {
            TextButton(onClick = { vm.setAuthOpen(false) }) { Text(strings.back) }
        },
    )
}

@SuppressLint("SetJavaScriptEnabled")
@Composable
fun GoogleAuthWebViewDialog(
    onDismiss: () -> Unit,
    onCaptured: (String) -> Unit,
) {
    val loginUrl =
        "https://accounts.google.com/ServiceLogin?service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fmusic.youtube.com%2F"
    var capturedOnce by remember { mutableStateOf(false) }

    fun tryCaptureCookies() {
        if (capturedOnce) return
        val cm = CookieManager.getInstance()
        val yt = cm.getCookie("https://www.youtube.com/").orEmpty()
        val ytm = cm.getCookie("https://music.youtube.com/").orEmpty()
        val jar = linkedMapOf<String, String>()
        listOf(yt, ytm).forEach { raw ->
            raw.split(';').forEach { part ->
                val idx = part.indexOf('=')
                if (idx > 0) {
                    val k = part.substring(0, idx).trim()
                    val v = part.substring(idx + 1).trim()
                    if (k.isNotEmpty()) jar[k] = v
                }
            }
        }
        if (jar.containsKey("SAPISID") || jar.containsKey("__Secure-3PAPISID")) {
            capturedOnce = true
            val header = jar.entries.joinToString("; ") { "${it.key}=${it.value}" }
            onCaptured(header)
        }
    }

    LaunchedEffect(Unit) {
        while (!capturedOnce) {
            delay(1000L)
            tryCaptureCookies()
        }
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Surface(modifier = Modifier.fillMaxSize()) {
            Column(modifier = Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconButton(onClick = onDismiss) { Icon(Icons.Rounded.Close, null) }
                    Text("YouTube Music Sign In", style = MaterialTheme.typography.titleMedium)
                }
                AndroidView(
                    modifier = Modifier.fillMaxSize(),
                    factory = { ctx ->
                        WebView(ctx).apply {
                            val cm = CookieManager.getInstance()
                            cm.setAcceptCookie(true)
                            cm.setAcceptThirdPartyCookies(this, true)
                            settings.javaScriptEnabled = true
                            settings.domStorageEnabled = true
                            webViewClient = object : WebViewClient() {
                                override fun onPageFinished(view: WebView?, url: String?) {
                                    super.onPageFinished(view, url)
                                    if (url != null &&
                                        (url.contains("music.youtube.com") || url.contains("youtube.com"))
                                    ) {
                                        tryCaptureCookies()
                                    }
                                }
                            }
                            loadUrl(loginUrl)
                        }
                    },
                )
            }
        }
    }
}
