import { flushSync } from 'svelte';
import type { Theme } from '$lib/types';

const THEMES: readonly string[] = ['light', 'dark', 'light-pink', 'system'];

function isTheme(value: string | null): value is Theme {
  return value !== null && THEMES.includes(value);
}

function createThemeStore() {
  let active: ViewTransition | undefined;
  const stored = localStorage.getItem('theme');
  let theme = $state<Theme>(isTheme(stored) ? stored : 'system');

  window.addEventListener('storage', (event) => {
    if (event.key === 'theme' && isTheme(event.newValue)) {
      theme = event.newValue;
    }
  });

  return {
    get current() {
      return theme;
    },
    setTheme(newTheme: Theme, x: number, y: number) {
      const apply = () => {
        flushSync(() => {
          theme = newTheme;
        });
        localStorage.setItem('theme', newTheme);
      };
      if (!document.startViewTransition || matchMedia('(prefers-reduced-motion: reduce)').matches) {
        apply();
        return;
      }
      const root = document.documentElement;
      const radius = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
      const transition = document.startViewTransition(() => {
        root.style.setProperty('--theme-origin', `${x}px ${y}px`);
        root.style.setProperty('--theme-radius', `${radius}px`);
        root.classList.add('switching-theme');
        apply();
      });
      active = transition;
      void transition.finished.finally(() => {
        if (active !== transition) return;
        active = undefined;
        root.classList.remove('switching-theme');
        root.style.removeProperty('--theme-origin');
        root.style.removeProperty('--theme-radius');
      });
    },
  };
}

export const themeStore = createThemeStore();
