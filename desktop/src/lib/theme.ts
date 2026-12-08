import {
  argbFromHex,
  Hct,
  hexFromArgb,
  MaterialDynamicColors,
  QuantizerCelebi,
  SchemeFidelity,
  Score,
} from '@material/material-color-utilities';
import type { UserPreferences } from './types';

const DEFAULT_SEED_HEX = '#7C5CFF';
const WINTER_SEED_HEX = '#69B7FF';
const seedCache = new Map<string, number>();

async function loadBitmapPixels(url: string): Promise<number[] | null> {
  const size = 48;
  const drawToPixels = (source: CanvasImageSource): number[] | null => {
    const canvas = document.createElement('canvas');
    canvas.width = size;
    canvas.height = size;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return null;
    ctx.drawImage(source, 0, 0, size, size);
    const { data } = ctx.getImageData(0, 0, size, size);
    const pixels: number[] = [];
    for (let i = 0; i < data.length; i += 4) {
      if (data[i + 3] < 200) continue;
      pixels.push((255 << 24) | (data[i] << 16) | (data[i + 1] << 8) | data[i + 2]);
    }
    return pixels.length > 0 ? pixels : null;
  };

  try {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    await new Promise<void>((resolve, reject) => {
      img.onload = () => resolve();
      img.onerror = () => reject(new Error('Image load failed'));
      img.src = url;
    });
    const px = drawToPixels(img);
    if (px) return px;
  } catch {
    // Fallback to fetch+createImageBitmap if cached non-CORS response blocked canvas read.
  }

  try {
    const resp = await fetch(url, { mode: 'cors', cache: 'reload' });
    if (!resp.ok) return null;
    const blob = await resp.blob();
    const bmp = await createImageBitmap(blob);
    try {
      return drawToPixels(bmp);
    } finally {
      bmp.close();
    }
  } catch {
    return null;
  }
}

export async function extractSeedFromArtwork(url?: string | null): Promise<number | null> {
  if (!url) return null;
  const cached = seedCache.get(url);
  if (cached !== undefined) return cached;

  try {
    const pixels = await loadBitmapPixels(url);
    if (!pixels) return null;

    const quantized = QuantizerCelebi.quantize(pixels, 64);
    const ranked = Score.score(quantized, {
      desired: 1,
      filter: true,
      fallbackColorARGB: argbFromHex(DEFAULT_SEED_HEX),
    });
    const seed = ranked[0] ?? argbFromHex(DEFAULT_SEED_HEX);
    seedCache.set(url, seed);
    return seed;
  } catch {
    return null;
  }
}

export function resolveEffectiveDark(mode: UserPreferences['themeMode']): boolean {
  if (mode === 'LIGHT') return false;
  if (mode === 'SYSTEM') {
    return window.matchMedia?.('(prefers-color-scheme: dark)').matches ?? true;
  }
  return true;
}

export function applyThemeTokens(
  prefs: UserPreferences,
  dynamicArtworkSeed: number | null,
): void {
  const isDark = resolveEffectiveDark(prefs.themeMode);
  const isAmoled = prefs.themeMode === 'AMOLED';
  const isGlass = prefs.surfaceStyle === 'LIQUID_GLASS';

  const fallbackHex = prefs.winterTheme ? WINTER_SEED_HEX : DEFAULT_SEED_HEX;
  let seedArgb = argbFromHex(fallbackHex);
  if (prefs.paletteSource === 'CUSTOM_SEED') {
    try {
      seedArgb = argbFromHex(prefs.customSeedHex || fallbackHex);
    } catch {
      seedArgb = argbFromHex(fallbackHex);
    }
  } else if (prefs.paletteSource === 'DYNAMIC_ALBUM_ART' && dynamicArtworkSeed !== null) {
    seedArgb = dynamicArtworkSeed;
  }

  const hct = Hct.fromInt(seedArgb);
  const scheme = new SchemeFidelity(hct, isDark, 0.0);

  const tokens: Record<string, number> = {
    '--md-primary': MaterialDynamicColors.primary.getArgb(scheme),
    '--md-on-primary': MaterialDynamicColors.onPrimary.getArgb(scheme),
    '--md-primary-container': MaterialDynamicColors.primaryContainer.getArgb(scheme),
    '--md-on-primary-container': MaterialDynamicColors.onPrimaryContainer.getArgb(scheme),
    '--md-secondary': MaterialDynamicColors.secondary.getArgb(scheme),
    '--md-on-secondary': MaterialDynamicColors.onSecondary.getArgb(scheme),
    '--md-secondary-container': MaterialDynamicColors.secondaryContainer.getArgb(scheme),
    '--md-on-secondary-container': MaterialDynamicColors.onSecondaryContainer.getArgb(scheme),
    '--md-tertiary': MaterialDynamicColors.tertiary.getArgb(scheme),
    '--md-tertiary-container': MaterialDynamicColors.tertiaryContainer.getArgb(scheme),
    '--md-on-tertiary-container': MaterialDynamicColors.onTertiaryContainer.getArgb(scheme),
    '--md-surface': MaterialDynamicColors.surface.getArgb(scheme),
    '--md-surface-dim': MaterialDynamicColors.surfaceDim.getArgb(scheme),
    '--md-surface-bright': MaterialDynamicColors.surfaceBright.getArgb(scheme),
    '--md-surface-lowest': MaterialDynamicColors.surfaceContainerLowest.getArgb(scheme),
    '--md-surface-low': MaterialDynamicColors.surfaceContainerLow.getArgb(scheme),
    '--md-surface-container': MaterialDynamicColors.surfaceContainer.getArgb(scheme),
    '--md-surface-high': MaterialDynamicColors.surfaceContainerHigh.getArgb(scheme),
    '--md-surface-highest': MaterialDynamicColors.surfaceContainerHighest.getArgb(scheme),
    '--md-on-surface': MaterialDynamicColors.onSurface.getArgb(scheme),
    '--md-on-surface-variant': MaterialDynamicColors.onSurfaceVariant.getArgb(scheme),
    '--md-outline': MaterialDynamicColors.outline.getArgb(scheme),
    '--md-outline-variant': MaterialDynamicColors.outlineVariant.getArgb(scheme),
    '--md-error': MaterialDynamicColors.error.getArgb(scheme),
    '--md-error-container': MaterialDynamicColors.errorContainer.getArgb(scheme),
    '--md-on-error-container': MaterialDynamicColors.onErrorContainer.getArgb(scheme),
  };

  const root = document.documentElement;
  for (const [cssVar, argb] of Object.entries(tokens)) {
    root.style.setProperty(cssVar, hexFromArgb(argb));
  }

  root.style.setProperty('--md-surface-rgb', argbToRgbTriplet(tokens['--md-surface']));
  root.style.setProperty('--md-container-rgb', argbToRgbTriplet(tokens['--md-surface-container']));
  root.style.setProperty('--md-primary-rgb', argbToRgbTriplet(tokens['--md-primary']));
  root.style.setProperty('--md-tertiary-rgb', argbToRgbTriplet(tokens['--md-tertiary']));

  if (isAmoled && isDark) {
    root.style.setProperty('--md-surface', '#000000');
    root.style.setProperty('--md-surface-dim', '#000000');
    root.style.setProperty('--md-surface-lowest', '#000000');
    root.style.setProperty('--md-surface-low', '#000000');
    root.style.setProperty('--md-surface-container', '#000000');
    root.style.setProperty('--md-surface-high', '#070709');
    root.style.setProperty('--md-surface-highest', '#101014');
    root.style.setProperty('--md-surface-rgb', '0, 0, 0');
    root.style.setProperty('--md-container-rgb', '0, 0, 0');
  }

  root.dataset.theme = isDark ? (isAmoled ? 'amoled' : 'dark') : 'light';
  root.dataset.surface = isGlass ? 'glass' : 'expressive';
  root.dataset.mica = isGlass && prefs.windowMica ? 'true' : 'false';
  root.dataset.winter = prefs.winterTheme ? 'true' : 'false';
}

function argbToRgbTriplet(argb: number): string {
  const r = (argb >> 16) & 0xff;
  const g = (argb >> 8) & 0xff;
  const b = argb & 0xff;
  return `${r}, ${g}, ${b}`;
}
