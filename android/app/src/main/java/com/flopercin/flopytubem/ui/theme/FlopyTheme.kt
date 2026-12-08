package com.flopercin.flopytubem.ui.theme

import android.content.Context
import android.graphics.Bitmap
import android.util.LruCache
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import androidx.core.graphics.ColorUtils
import androidx.palette.graphics.Palette
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import com.flopercin.flopytubem.core.PaletteSource
import com.flopercin.flopytubem.core.SurfaceStyle
import com.flopercin.flopytubem.core.ThemeMode
import com.flopercin.flopytubem.core.UserPreferences
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

val DefaultSeedColor = Color(0xFF7C5CFF)
val WinterSeedColor = Color(0xFF69B7FF)

@Immutable
data class FlopyVisualStyle(
    val isDark: Boolean,
    val isAmoled: Boolean,
    val isGlass: Boolean,
    val isWinter: Boolean,
    val seedColor: Color,
    val primaryGlow: Color,
    val tertiaryGlow: Color,
    val cardBorder: Color,
    val glassHighlight: Color,
)

val LocalFlopyVisualStyle = compositionLocalOf {
    FlopyVisualStyle(
        isDark = true,
        isAmoled = false,
        isGlass = false,
        isWinter = false,
        seedColor = DefaultSeedColor,
        primaryGlow = DefaultSeedColor.copy(alpha = 0.22f),
        tertiaryGlow = Color(0xFFEFB8C8).copy(alpha = 0.14f),
        cardBorder = Color.White.copy(alpha = 0.10f),
        glassHighlight = Color.White.copy(alpha = 0.22f),
    )
}

object FlopyThemeExtras {
    val style: FlopyVisualStyle
        @Composable
        @ReadOnlyComposable
        get() = LocalFlopyVisualStyle.current
}

private val artworkSeedCache = LruCache<String, Color>(48)
private val blurredBackdropCache = LruCache<String, ImageBitmap>(12)

suspend fun extractBlurredBackdrop(context: Context, imageUrl: String?): ImageBitmap? {
    if (imageUrl.isNullOrBlank()) return null
    blurredBackdropCache.get(imageUrl)?.let { return it }
    return withContext(Dispatchers.IO) {
        try {
            val loader = SingletonImageLoader.get(context)
            val req = ImageRequest.Builder(context)
                .data(imageUrl)
                .size(64)
                .allowHardware(false)
                .build()
            val result = loader.execute(req) as? SuccessResult ?: return@withContext null
            val src = result.image.toBitmap()
            val w = 48
            val h = 48
            val scaled = Bitmap.createScaledBitmap(src, w, h, true)
            val blurred = fastBoxBlur(scaled, radius = 5)
            val img = blurred.asImageBitmap()
            blurredBackdropCache.put(imageUrl, img)
            img
        } catch (_: Throwable) {
            null
        }
    }
}

private fun fastBoxBlur(src: Bitmap, radius: Int): Bitmap {
    val w = src.width
    val h = src.height
    val pix = IntArray(w * h)
    src.getPixels(pix, 0, w, 0, 0, w, h)
    val tmp = IntArray(w * h)

    repeat(2) {
        for (y in 0 until h) {
            val row = y * w
            for (x in 0 until w) {
                var r = 0
                var g = 0
                var b = 0
                var count = 0
                val x0 = (x - radius).coerceAtLeast(0)
                val x1 = (x + radius).coerceAtMost(w - 1)
                for (nx in x0..x1) {
                    val c = pix[row + nx]
                    r += (c shr 16) and 0xFF
                    g += (c shr 8) and 0xFF
                    b += c and 0xFF
                    count++
                }
                tmp[row + x] = (0xFF shl 24) or ((r / count) shl 16) or ((g / count) shl 8) or (b / count)
            }
        }
        for (x in 0 until w) {
            for (y in 0 until h) {
                var r = 0
                var g = 0
                var b = 0
                var count = 0
                val y0 = (y - radius).coerceAtLeast(0)
                val y1 = (y + radius).coerceAtMost(h - 1)
                for (ny in y0..y1) {
                    val c = tmp[ny * w + x]
                    r += (c shr 16) and 0xFF
                    g += (c shr 8) and 0xFF
                    b += c and 0xFF
                    count++
                }
                pix[y * w + x] = (0xFF shl 24) or ((r / count) shl 16) or ((g / count) shl 8) or (b / count)
            }
        }
    }
    return Bitmap.createBitmap(pix, w, h, Bitmap.Config.ARGB_8888)
}

fun parseHexColorOrFallback(hex: String?, fallback: Color): Color {
    if (hex.isNullOrBlank()) return fallback
    return try {
        val clean = hex.trim().removePrefix("#")
        val value = clean.toLong(16)
        when (clean.length) {
            6 -> Color((0xFF000000L or value).toInt())
            8 -> Color(value.toInt())
            else -> fallback
        }
    } catch (_: Throwable) {
        fallback
    }
}

fun colorToHex(color: Color): String {
    val argb = color.toArgb() and 0x00FFFFFF
    return "#%06X".format(argb)
}

suspend fun extractSeedColorFromArtwork(context: Context, imageUrl: String?): Color? {
    if (imageUrl.isNullOrBlank()) return null
    artworkSeedCache.get(imageUrl)?.let { return it }
    return withContext(Dispatchers.IO) {
        try {
            val loader = SingletonImageLoader.get(context)
            val req = ImageRequest.Builder(context)
                .data(imageUrl)
                .size(96)
                .allowHardware(false)
                .build()
            val result = loader.execute(req) as? SuccessResult ?: return@withContext null
            val bitmap: Bitmap = result.image.toBitmap()
            val palette = Palette.from(bitmap).maximumColorCount(24).generate()
            val swatches = palette.swatches.filter { swatch ->
                val hsl = swatch.hsl
                hsl[1] >= 0.16f && hsl[2] in 0.12f..0.88f
            }
            val bestSwatch = swatches.maxByOrNull { swatch ->
                val hsl = swatch.hsl
                val chromaWeight = 0.55f + hsl[1] * 1.45f
                val lumPenalty = 1f - kotlin.math.abs(hsl[2] - 0.52f)
                swatch.population.toFloat() * chromaWeight * lumPenalty.coerceAtLeast(0.25f)
            } ?: palette.dominantSwatch
                ?: palette.vibrantSwatch
                ?: palette.mutedSwatch
            val extracted = bestSwatch?.rgb?.let { Color(it) }
            if (extracted != null) {
                artworkSeedCache.put(imageUrl, extracted)
            }
            extracted
        } catch (_: Throwable) {
            null
        }
    }
}

private fun shiftHueAndChroma(
    base: Color,
    hueOffset: Float,
    satTarget: Float,
    lightTarget: Float,
): Color {
    val hsl = FloatArray(3)
    ColorUtils.colorToHSL(base.toArgb(), hsl)
    hsl[0] = (hsl[0] + hueOffset + 360f) % 360f
    hsl[1] = satTarget.coerceIn(0.02f, 0.94f)
    hsl[2] = lightTarget.coerceIn(0.03f, 0.97f)
    return Color(ColorUtils.HSLToColor(hsl))
}

private fun buildExpressiveScheme(
    seed: Color,
    isDark: Boolean,
    isAmoled: Boolean,
    isGlass: Boolean,
): ColorScheme {
    val hsl = FloatArray(3)
    ColorUtils.colorToHSL(seed.toArgb(), hsl)
    val baseSat = hsl[1].coerceIn(0.42f, 0.88f)

    // M3 Expressive shifts secondary (+34 deg) & tertiary (+64 deg) for vibrant contrast
    return if (isDark) {
        val primary = shiftHueAndChroma(seed, 0f, baseSat, 0.79f)
        val onPrimary = shiftHueAndChroma(seed, 0f, baseSat * 0.75f, 0.14f)
        val primaryContainer = shiftHueAndChroma(seed, -6f, baseSat * 0.80f, 0.27f)
        val onPrimaryContainer = shiftHueAndChroma(seed, 0f, baseSat * 0.82f, 0.93f)

        val secondary = shiftHueAndChroma(seed, 34f, (baseSat * 0.45f).coerceAtLeast(0.24f), 0.76f)
        val onSecondary = shiftHueAndChroma(seed, 34f, 0.42f, 0.15f)
        val secondaryContainer = shiftHueAndChroma(seed, 34f, baseSat * 0.46f, 0.24f)
        val onSecondaryContainer = shiftHueAndChroma(seed, 34f, 0.50f, 0.91f)

        val tertiary = shiftHueAndChroma(seed, 66f, (baseSat * 0.72f).coerceAtLeast(0.38f), 0.78f)
        val onTertiary = shiftHueAndChroma(seed, 66f, 0.55f, 0.15f)
        val tertiaryContainer = shiftHueAndChroma(seed, 66f, baseSat * 0.65f, 0.27f)
        val onTertiaryContainer = shiftHueAndChroma(seed, 66f, 0.65f, 0.92f)

        val neutralTint = shiftHueAndChroma(seed, 8f, 0.16f, 0.10f)
        val surfaceBase = when {
            isAmoled -> Color.Black
            isGlass -> lerp(Color(0xFF0E0D14), neutralTint, 0.42f)
            else -> lerp(Color(0xFF131118), neutralTint, 0.46f)
        }
        val surfaceContainer = when {
            isAmoled -> Color(0xFF060608)
            isGlass -> lerp(Color(0xFF1B1926), neutralTint, 0.42f)
            else -> lerp(Color(0xFF1E1B27), neutralTint, 0.46f)
        }
        val surfaceHigh = when {
            isAmoled -> Color(0xFF0E0E13)
            isGlass -> lerp(Color(0xFF262336), neutralTint, 0.40f)
            else -> lerp(Color(0xFF292535), neutralTint, 0.44f)
        }
        val surfaceHighest = when {
            isAmoled -> Color(0xFF17171E)
            else -> lerp(Color(0xFF342F42), neutralTint, 0.38f)
        }

        val onSurf = shiftHueAndChroma(seed, 10f, 0.18f, 0.92f)
        val onSurfVariant = shiftHueAndChroma(seed, 12f, 0.16f, 0.77f)
        val outline = shiftHueAndChroma(seed, 12f, 0.14f, 0.56f)
        val outlineVariant = shiftHueAndChroma(seed, 12f, 0.16f, 0.29f)

        darkColorScheme(
            primary = primary,
            onPrimary = onPrimary,
            primaryContainer = primaryContainer,
            onPrimaryContainer = onPrimaryContainer,
            secondary = secondary,
            onSecondary = onSecondary,
            secondaryContainer = secondaryContainer,
            onSecondaryContainer = onSecondaryContainer,
            tertiary = tertiary,
            onTertiary = onTertiary,
            tertiaryContainer = tertiaryContainer,
            onTertiaryContainer = onTertiaryContainer,
            background = surfaceBase,
            onBackground = onSurf,
            surface = surfaceBase,
            onSurface = onSurf,
            surfaceVariant = surfaceHigh,
            onSurfaceVariant = onSurfVariant,
            surfaceContainerLowest = if (isAmoled) Color.Black else lerp(surfaceBase, Color.Black, 0.28f),
            surfaceContainerLow = if (isAmoled) Color(0xFF040406) else lerp(surfaceBase, surfaceContainer, 0.55f),
            surfaceContainer = surfaceContainer,
            surfaceContainerHigh = surfaceHigh,
            surfaceContainerHighest = surfaceHighest,
            outline = outline,
            outlineVariant = outlineVariant,
            error = Color(0xFFFFB4AB),
            onError = Color(0xFF690005),
            errorContainer = Color(0xFF93000A),
            onErrorContainer = Color(0xFFFFDAD6),
        )
    } else {
        val primary = shiftHueAndChroma(seed, 0f, baseSat, 0.43f)
        val primaryContainer = shiftHueAndChroma(seed, -6f, baseSat * 0.78f, 0.89f)
        val onPrimaryContainer = shiftHueAndChroma(seed, 0f, baseSat * 0.85f, 0.13f)

        val secondary = shiftHueAndChroma(seed, 34f, (baseSat * 0.46f).coerceAtLeast(0.24f), 0.42f)
        val secondaryContainer = shiftHueAndChroma(seed, 34f, baseSat * 0.46f, 0.89f)
        val onSecondaryContainer = shiftHueAndChroma(seed, 34f, 0.52f, 0.14f)

        val tertiary = shiftHueAndChroma(seed, 66f, (baseSat * 0.68f).coerceAtLeast(0.35f), 0.44f)
        val tertiaryContainer = shiftHueAndChroma(seed, 66f, baseSat * 0.65f, 0.89f)
        val onTertiaryContainer = shiftHueAndChroma(seed, 66f, 0.65f, 0.15f)

        val neutralLight = shiftHueAndChroma(seed, 8f, 0.28f, 0.97f)
        val surfaceBase = lerp(Color(0xFFFAF8FF), neutralLight, 0.58f)
        val surfaceContainer = lerp(Color(0xFFF1ECF8), neutralLight, 0.38f)
        val surfaceHigh = lerp(Color(0xFFE8E0F2), neutralLight, 0.28f)

        val onSurf = shiftHueAndChroma(seed, 10f, 0.18f, 0.12f)
        val onSurfVariant = shiftHueAndChroma(seed, 12f, 0.15f, 0.32f)
        val outline = shiftHueAndChroma(seed, 12f, 0.12f, 0.48f)
        val outlineVariant = shiftHueAndChroma(seed, 12f, 0.16f, 0.78f)

        lightColorScheme(
            primary = primary,
            onPrimary = Color.White,
            primaryContainer = primaryContainer,
            onPrimaryContainer = onPrimaryContainer,
            secondary = secondary,
            onSecondary = Color.White,
            secondaryContainer = secondaryContainer,
            onSecondaryContainer = onSecondaryContainer,
            tertiary = tertiary,
            onTertiary = Color.White,
            tertiaryContainer = tertiaryContainer,
            onTertiaryContainer = onTertiaryContainer,
            background = surfaceBase,
            onBackground = onSurf,
            surface = surfaceBase,
            onSurface = onSurf,
            surfaceVariant = surfaceHigh,
            onSurfaceVariant = onSurfVariant,
            surfaceContainerLowest = Color.White,
            surfaceContainerLow = lerp(surfaceBase, surfaceContainer, 0.5f),
            surfaceContainer = surfaceContainer,
            surfaceContainerHigh = surfaceHigh,
            surfaceContainerHighest = lerp(surfaceHigh, Color(0xFFDCD3EB), 0.45f),
            outline = outline,
            outlineVariant = outlineVariant,
        )
    }
}

private val FlopyTypography = Typography(
    headlineMedium = TextStyle(fontSize = 26.sp, fontWeight = FontWeight.ExtraBold, letterSpacing = (-0.5).sp),
    headlineSmall = TextStyle(fontSize = 22.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.3).sp),
    titleLarge = TextStyle(fontSize = 19.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.2).sp),
    titleMedium = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.SemiBold),
    bodyLarge = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Normal),
    bodyMedium = TextStyle(fontSize = 13.5.sp, fontWeight = FontWeight.Normal),
    labelLarge = TextStyle(fontSize = 13.sp, fontWeight = FontWeight.SemiBold),
    labelMedium = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Medium),
)

@Composable
fun FlopyTheme(
    prefs: UserPreferences,
    dynamicArtworkSeed: Color?,
    content: @Composable () -> Unit,
) {
    val sysDark = isSystemInDarkTheme()
    val isDark = when (prefs.themeMode) {
        ThemeMode.LIGHT -> false
        ThemeMode.SYSTEM -> sysDark
        ThemeMode.DARK, ThemeMode.AMOLED -> true
    }
    val isAmoled = prefs.themeMode == ThemeMode.AMOLED && isDark
    val isGlass = prefs.surfaceStyle == SurfaceStyle.LIQUID_GLASS
    val fallbackSeed = if (prefs.winterTheme) WinterSeedColor else DefaultSeedColor
    val targetSeed = remember(prefs.paletteSource, prefs.customSeedHex, dynamicArtworkSeed, fallbackSeed) {
        when (prefs.paletteSource) {
            PaletteSource.CUSTOM_SEED -> parseHexColorOrFallback(prefs.customSeedHex, fallbackSeed)
            PaletteSource.DYNAMIC_ALBUM_ART -> dynamicArtworkSeed ?: fallbackSeed
            PaletteSource.DEFAULT_SEED -> fallbackSeed
        }
    }

    // Memoized strictly on discrete seed & mode, then smoothly crossfaded so palette swaps never snap abruptly.
    val targetScheme = remember(targetSeed, isDark, isAmoled, isGlass) {
        buildExpressiveScheme(
            seed = targetSeed,
            isDark = isDark,
            isAmoled = isAmoled,
            isGlass = isGlass,
        )
    }
    val animSpec = remember { tween<Color>(durationMillis = 380, easing = FastOutSlowInEasing) }
    val pAnim by animateColorAsState(targetScheme.primary, animSpec, label = "sch_p")
    val pContAnim by animateColorAsState(targetScheme.primaryContainer, animSpec, label = "sch_pc")
    val onPContAnim by animateColorAsState(targetScheme.onPrimaryContainer, animSpec, label = "sch_opc")
    val sAnim by animateColorAsState(targetScheme.secondary, animSpec, label = "sch_s")
    val sContAnim by animateColorAsState(targetScheme.secondaryContainer, animSpec, label = "sch_sc")
    val tAnim by animateColorAsState(targetScheme.tertiary, animSpec, label = "sch_t")
    val tContAnim by animateColorAsState(targetScheme.tertiaryContainer, animSpec, label = "sch_tc")
    val bgAnim by animateColorAsState(targetScheme.background, animSpec, label = "sch_bg")
    val surfContAnim by animateColorAsState(targetScheme.surfaceContainer, animSpec, label = "sch_surf_c")
    val surfHighAnim by animateColorAsState(targetScheme.surfaceContainerHigh, animSpec, label = "sch_surf_h")

    val scheme = remember(
        targetScheme,
        pAnim,
        pContAnim,
        onPContAnim,
        sAnim,
        sContAnim,
        tAnim,
        tContAnim,
        bgAnim,
        surfContAnim,
        surfHighAnim,
    ) {
        targetScheme.copy(
            primary = pAnim,
            primaryContainer = pContAnim,
            onPrimaryContainer = onPContAnim,
            secondary = sAnim,
            secondaryContainer = sContAnim,
            tertiary = tAnim,
            tertiaryContainer = tContAnim,
            background = bgAnim,
            surface = bgAnim,
            surfaceContainer = surfContAnim,
            surfaceContainerHigh = surfHighAnim,
        )
    }

    val visualStyle = remember(targetSeed, isDark, isAmoled, isGlass, prefs.winterTheme, scheme) {
        FlopyVisualStyle(
            isDark = isDark,
            isAmoled = isAmoled,
            isGlass = isGlass,
            isWinter = prefs.winterTheme,
            seedColor = targetSeed,
            primaryGlow = scheme.primary.copy(
                alpha = when {
                    isAmoled -> 0f
                    isGlass -> if (isDark) 0.28f else 0.18f
                    else -> if (isDark) 0.16f else 0.10f
                },
            ),
            tertiaryGlow = scheme.tertiary.copy(
                alpha = when {
                    isAmoled -> 0f
                    isGlass -> if (isDark) 0.22f else 0.14f
                    else -> if (isDark) 0.11f else 0.08f
                },
            ),
            cardBorder = if (isGlass) {
                Color.White.copy(alpha = if (isDark) 0.11f else 0.36f)
            } else {
                scheme.outlineVariant.copy(alpha = if (isAmoled) 0.30f else 0.12f)
            },
            glassHighlight = if (isDark) Color.White.copy(alpha = 0.20f) else Color.White.copy(alpha = 0.72f),
        )
    }

    CompositionLocalProvider(
        LocalFlopyVisualStyle provides visualStyle,
        LocalContentColor provides scheme.onBackground,
    ) {
        MaterialTheme(
            colorScheme = scheme,
            typography = FlopyTypography,
            content = content,
        )
    }
}
