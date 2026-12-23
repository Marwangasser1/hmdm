export type ThemePreference = 'auto' | 'daylight' | 'graphite';
export type DensityPreference = 'comfortable' | 'compact';

const THEME_STORAGE_KEY = 'hmdm.theme';
const DENSITY_STORAGE_KEY = 'hmdm.density';

export function isThemePreference(val: unknown): val is ThemePreference {
  return val === 'auto' || val === 'daylight' || val === 'graphite';
}

export function loadInitialTheme(): ThemePreference {
  try {
    const saved = localStorage.getItem(THEME_STORAGE_KEY);
    if (isThemePreference(saved)) return saved;
  } catch {
    // Ignore storage access errors in restricted environments.
  }
  return 'auto';
}

export function applyThemePreference(theme: ThemePreference): void {
  document.documentElement.setAttribute('data-theme', theme);
  try {
    localStorage.setItem(THEME_STORAGE_KEY, theme);
  } catch {
    // Ignore storage write errors.
  }
}

export function isDensityPreference(val: unknown): val is DensityPreference {
  return val === 'comfortable' || val === 'compact';
}

export function loadInitialDensity(): DensityPreference {
  try {
    const saved = localStorage.getItem(DENSITY_STORAGE_KEY);
    if (isDensityPreference(saved)) return saved;
  } catch {
    // Ignore storage access errors in restricted environments.
  }
  return 'comfortable';
}

export function applyDensityPreference(density: DensityPreference): void {
  document.documentElement.setAttribute('data-density', density);
  try {
    localStorage.setItem(DENSITY_STORAGE_KEY, density);
  } catch {
    // Ignore storage write errors.
  }
}
