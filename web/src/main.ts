import { mount } from 'svelte'
import '@fontsource-variable/host-grotesk/wght.css'
import '@fontsource/atkinson-hyperlegible-mono/latin-400.css'
import '@fontsource/atkinson-hyperlegible-mono/latin-600.css'
import './app.css'
import App from './App.svelte'
import { isDesktopApp } from './lib/desktop-api'
import { applyTheme, getInitialTheme } from './lib/state/theme'

applyTheme(getInitialTheme())

const app = mount(App, {
  target: document.getElementById('app')!,
})

// Never register a service worker inside Tauri (risks stale cached UI after desktop upgrades).
if (typeof window !== 'undefined' && !isDesktopApp() && 'serviceWorker' in navigator) {
  window.addEventListener('load', () => {
    navigator.serviceWorker.register('/sw.js').catch(() => {
      // Ignore SW registration failures in unsupported dev contexts
    });
  });
}

export default app
