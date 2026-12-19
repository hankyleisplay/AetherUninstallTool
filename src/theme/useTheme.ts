import { useCallback, useEffect, useState } from 'react';
import type { ThemeMode } from '../types';

const STORAGE_KEY = 'aether-color-scheme';

function getSystemScheme(): 'light' | 'dark' {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return 'light';
  }
  return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

function readStoredMode(): ThemeMode {
  try {
    const val = localStorage.getItem(STORAGE_KEY);
    if (val === 'light' || val === 'dark') {
      return val;
    }
  } catch {
    // Ignore storage access errors.
  }
  return 'system';
}

function syncMetaTag(mode: ThemeMode): void {
  const meta = document.querySelector('meta[name="color-scheme"]');
  if (meta) {
    meta.setAttribute('content', mode === 'system' ? 'light dark' : mode);
  }
}

/**
 * Manages the 3-state color scheme override (`system` | `light` | `dark`) synced
 * with `<meta name="color-scheme">`, `localStorage`, OS preference changes, and
 * cross-window `storage` events.
 */
export function useTheme() {
  const [mode, setModeState] = useState<ThemeMode>(readStoredMode);
  const [systemScheme, setSystemScheme] = useState<'light' | 'dark'>(getSystemScheme);

  const effectiveScheme: 'light' | 'dark' = mode === 'system' ? systemScheme : mode;

  const setTheme = useCallback((next: ThemeMode) => {
    setModeState(next);
    syncMetaTag(next);
    try {
      if (next === 'system') {
        localStorage.removeItem(STORAGE_KEY);
      } else {
        localStorage.setItem(STORAGE_KEY, next);
      }
    } catch {
      // Keep UI updated even if storage is unavailable.
    }
  }, []);

  // Two-state comfort toggle: switches to the opposite of currently rendered scheme,
  // and reverts to `system` (removing storage pin) when target matches the OS default.
  const toggleQuickTheme = useCallback(() => {
    const currentRendered = mode === 'system' ? getSystemScheme() : mode;
    const target: 'light' | 'dark' = currentRendered === 'dark' ? 'light' : 'dark';
    const osNow = getSystemScheme();
    setTheme(target === osNow ? 'system' : target);
  }, [mode, setTheme]);

  useEffect(() => {
    syncMetaTag(mode);
  }, [mode]);

  useEffect(() => {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
      return;
    }
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const onMediaChange = (event: MediaQueryListEvent) => {
      setSystemScheme(event.matches ? 'dark' : 'light');
    };
    mq.addEventListener('change', onMediaChange);
    return () => mq.removeEventListener('change', onMediaChange);
  }, []);

  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key !== STORAGE_KEY) {
        return;
      }
      const next: ThemeMode =
        event.newValue === 'light' || event.newValue === 'dark' ? event.newValue : 'system';
      setModeState(next);
      syncMetaTag(next);
    };
    window.addEventListener('storage', onStorage);
    return () => window.removeEventListener('storage', onStorage);
  }, []);

  return {
    mode,
    systemScheme,
    effectiveScheme,
    setTheme,
    toggleQuickTheme,
  };
}
