import auroraIcon from '../assets/icons/aurora.png';
import expressiveIcon from '../assets/icons/expressive.png';
import frostIcon from '../assets/icons/frost.png';
import vinylIcon from '../assets/icons/vinyl.png';
import type { AppIconStyle, UserPreferences } from './types';

export const APP_ICON_ASSETS: Record<Exclude<AppIconStyle, 'AUTO_THEME'>, string> = {
  AURORA_GLASS: auroraIcon,
  VINYL_STUDIO: vinylIcon,
  M3_EXPRESSIVE: expressiveIcon,
  ARCTIC_FROST: frostIcon,
};

export function resolveAppIconUrl(prefs: Pick<UserPreferences, 'appIcon' | 'winterTheme' | 'surfaceStyle'>): string {
  if (prefs.appIcon === 'AURORA_GLASS') return auroraIcon;
  if (prefs.appIcon === 'VINYL_STUDIO') return vinylIcon;
  if (prefs.appIcon === 'M3_EXPRESSIVE') return expressiveIcon;
  if (prefs.appIcon === 'ARCTIC_FROST') return frostIcon;
  if (prefs.winterTheme) return frostIcon;
  return prefs.surfaceStyle === 'LIQUID_GLASS' ? auroraIcon : expressiveIcon;
}
