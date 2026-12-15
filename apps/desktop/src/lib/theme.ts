export type ThemePreference = 'auto' | 'daylight' | 'graphite';

const THEME_STORAGE_KEY = 'hmdm.theme';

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
