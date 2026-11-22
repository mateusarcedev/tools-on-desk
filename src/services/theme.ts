import { isTauri } from './tauri';

/**
 * Applies the theme where the platform draws native UI: `color-scheme` on <html> (select popups,
 * scrollbars, date pickers) and the window theme (GTK `prefer-dark` on Linux/WebKitGTK, which is
 * what paints the select popup there). Errors are non-fatal: the CSS theme still applies.
 */
export async function applyNativeTheme(mode: 'dark' | 'light'): Promise<void> {
  if (typeof document !== 'undefined') {
    document.documentElement.dataset.theme = mode;
    document.documentElement.style.colorScheme = mode;
  }
  if (!isTauri()) return;
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().setTheme(mode);
  } catch (error) {
    console.warn('Não foi possível sincronizar o tema nativo da janela:', error);
  }
}
